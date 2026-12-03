use std::{fmt, marker::PhantomData};

use laravel::{
    db::{self, Builder, Condition, Expr, Order},
    model::Column,
};
use serde_json::Value;

use crate::{Error, Filter, FilterMeta, Input, SearchField, SearchMode, SearchText, Validation};

/// The default filter group, matching the PHP package.
pub const DEFAULT_GROUP: &str = "__default";

/// Combine populated filters within a group. Search (if present) is ANDed separately.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Logic {
    /// Require every populated filter to match (the PHP default).
    #[default]
    All,
    /// Require one populated filter to match, still within the outer query's AND boundary.
    Any,
}

/// Whether over-limit search input yields no rows or an error.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SearchLimitBehavior {
    /// Add a constant-false predicate.
    #[default]
    NoResults,
    /// Return `Error::SearchLimit`.
    Reject,
}

/// Request keys and search defaults. Settings are explicit and local to a definition.
#[derive(Clone, Debug)]
pub struct Config {
    /// Search text key.
    pub search: String,
    /// Restricted searchable field selection key.
    pub search_for: String,
    /// Sort key.
    pub sort: String,
    /// Treat wildcard characters literally.
    pub literal_search: bool,
    /// Retain the PHP legacy `search=0` no-op.
    pub skip_zero_search: bool,
    /// Optional maximum character count after trimming.
    pub max_search_characters: Option<usize>,
    /// Optional maximum term count.
    pub max_search_terms: Option<usize>,
    /// What to do when a search exceeds its limits.
    pub on_search_limit: SearchLimitBehavior,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            search: "search".into(),
            search_for: "search_for".into(),
            sort: "sort".into(),
            literal_search: false,
            skip_zero_search: true,
            max_search_characters: None,
            max_search_terms: None,
            on_search_limit: SearchLimitBehavior::NoResults,
        }
    }
}

/// Database ordering direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// Ascending.
    Asc,
    /// Descending.
    Desc,
}

/// An allowlisted sort. Qualified expressions and relation aggregates are native.
pub struct Sort<M> {
    name: String,
    default: Option<Direction>,
    order: Box<dyn Fn(Direction) -> Order + Send + Sync>,
    model: PhantomData<fn() -> M>,
}

impl<M> fmt::Debug for Sort<M> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Sort")
            .field("name", &self.name)
            .field("default", &self.default)
            .finish_non_exhaustive()
    }
}

impl<M> Sort<M> {
    /// Register a named model column order.
    pub fn new<T>(name: impl Into<String>, column: Column<M, T>) -> Self {
        Self::expression(name, column.expr())
    }

    /// Register a trusted order expression, such as a joined column or subquery.
    pub fn expression(name: impl Into<String>, expr: Expr) -> Self {
        Self::custom(name, move |direction| match direction {
            Direction::Asc => expr.clone().asc(),
            Direction::Desc => expr.clone().desc(),
        })
    }

    /// Register a custom order factory. It only receives an enum, not raw request values.
    pub fn custom(
        name: impl Into<String>,
        order: impl Fn(Direction) -> Order + Send + Sync + 'static,
    ) -> Self {
        Self {
            name: name.into(),
            default: None,
            order: Box::new(order),
            model: PhantomData,
        }
    }

    /// Apply this order when no explicit sort is requested.
    pub fn default_direction(mut self, direction: Direction) -> Self {
        self.default = Some(direction);
        self
    }
}

#[derive(Debug)]
struct Group<M> {
    name: String,
    logic: Logic,
    filters: Vec<Filter<M>>,
}

/// A declarative filter catalog bound to a native query's model type.
#[derive(Debug)]
pub struct FilterSet<M = ()> {
    groups: Vec<Group<M>>,
    searches: Vec<SearchField<M>>,
    sorts: Vec<Sort<M>>,
    config: Config,
    strict_groups: bool,
}

impl<M> Default for FilterSet<M> {
    fn default() -> Self {
        Self::new()
    }
}

impl<M> FilterSet<M> {
    /// Define an empty catalog.
    pub fn new() -> Self {
        Self {
            groups: vec![Group {
                name: DEFAULT_GROUP.into(),
                logic: Logic::All,
                filters: vec![],
            }],
            searches: vec![],
            sorts: vec![],
            config: Config::default(),
            strict_groups: false,
        }
    }

    /// Set explicit request/search configuration.
    pub fn config(mut self, config: Config) -> Self {
        self.config = config;
        self
    }

    /// Append to the default group.
    pub fn filter(mut self, filter: Filter<M>) -> Self {
        self.groups[0].filters.push(filter);
        self
    }

    /// Define or replace a named group with AND semantics.
    pub fn group(
        self,
        name: impl Into<String>,
        filters: impl IntoIterator<Item = Filter<M>>,
    ) -> Self {
        self.group_with(name, Logic::All, filters)
    }

    /// Define or replace a named group with explicit logic.
    pub fn group_with(
        mut self,
        name: impl Into<String>,
        logic: Logic,
        filters: impl IntoIterator<Item = Filter<M>>,
    ) -> Self {
        let group = Group {
            name: name.into(),
            logic,
            filters: filters.into_iter().collect(),
        };
        if let Some(existing) = self.groups.iter_mut().find(|item| item.name == group.name) {
            *existing = group;
        } else {
            self.groups.push(group);
        }
        self
    }

    /// Reject unknown group names instead of falling back to the default group.
    pub fn strict_groups(mut self, strict: bool) -> Self {
        self.strict_groups = strict;
        self
    }

    /// Append a named search field in declaration order.
    pub fn searchable(mut self, field: SearchField<M>) -> Self {
        self.searches.push(field);
        self
    }

    /// Append a named sort in priority order.
    pub fn sortable(mut self, sort: Sort<M>) -> Self {
        self.sorts.push(sort);
        self
    }

    /// The declared searchable names.
    pub fn searchable_names(&self) -> impl Iterator<Item = &str> {
        self.searches.iter().map(|field| field.name.as_str())
    }

    /// The declared sortable names and their optional defaults.
    pub fn sortable_fields(&self) -> impl Iterator<Item = (&str, Option<Direction>)> {
        self.sorts
            .iter()
            .map(|sort| (sort.name.as_str(), sort.default))
    }

    /// Inspect visible catalog metadata without evaluating input or querying the database.
    pub fn metadata(&self, group: &str) -> Result<impl Iterator<Item = &FilterMeta>, Error> {
        Ok(self
            .resolve(group)?
            .filters
            .iter()
            .filter(|filter| filter.visible)
            .map(Filter::metadata))
    }

    /// Prepare and apply the request in one call, without executing the query.
    pub fn apply(
        &self,
        query: Builder<M>,
        input: &Input,
        group: &str,
    ) -> Result<Builder<M>, Error> {
        Ok(self.prepare(input, group)?.apply(query))
    }

    /// Validate and resolve the allowlisted request into a reusable, independent plan.
    pub fn prepare(&self, input: &Input, group: &str) -> Result<Prepared<M>, Error> {
        let group = self.resolve(group)?;
        let values = input.fields();
        let mut names = vec![];
        let mut filters = vec![];
        for filter in &group.filters {
            if !filter.visible || !filter.applicable {
                continue;
            }
            let name = &filter.meta.name;
            let Some(value) = values
                .get(name)
                .filter(|v| !v.is_null() && v.as_str() != Some(""))
            else {
                continue;
            };
            match (filter.prepare)(value) {
                Ok(Some(condition)) => {
                    names.push(name.clone());
                    filters.push(condition);
                }
                Ok(None) => {}
                Err(_) if matches!(filter.validation, Validation::Ignore) => {}
                Err(_) => {
                    return Err(Error::InvalidFilter {
                        filter: name.clone(),
                    });
                }
            }
        }
        let filters = (!filters.is_empty()).then(|| match group.logic {
            Logic::All => db::all(filters),
            Logic::Any => db::any(filters),
        });
        let search = self.prepare_search(
            values.get(&self.config.search),
            values.get(&self.config.search_for),
        )?;
        let orders = self.prepare_sort(values.get(&self.config.sort))?;
        Ok(Prepared {
            names,
            filters,
            search,
            orders,
            model: PhantomData,
        })
    }

    fn resolve(&self, name: &str) -> Result<&Group<M>, Error> {
        self.groups
            .iter()
            .find(|group| group.name == name)
            .or_else(|| (!self.strict_groups).then(|| &self.groups[0]))
            .ok_or(Error::UnknownGroup)
    }

    fn prepare_search(
        &self,
        input: Option<&Value>,
        fields: Option<&Value>,
    ) -> Result<Option<Condition>, Error> {
        if self.searches.is_empty() {
            return Ok(None);
        }
        let Some(input) = input.filter(|v| !v.is_null()) else {
            return Ok(None);
        };
        let text = input.as_str().ok_or(Error::InvalidQueryOption)?.trim();
        if text.is_empty() || (text == "0" && self.config.skip_zero_search) {
            return Ok(None);
        }
        let exceeded = || match self.config.on_search_limit {
            SearchLimitBehavior::NoResults => Ok(Some(db::any(Vec::<Condition>::new()))),
            SearchLimitBehavior::Reject => Err(Error::SearchLimit),
        };
        if self
            .config
            .max_search_characters
            .is_some_and(|max| text.chars().nth(max).is_some())
        {
            return exceeded();
        }
        let mut terms = Vec::new();
        for term in text.split_whitespace() {
            if self.config.max_search_terms == Some(terms.len()) {
                return exceeded();
            }
            terms.push(term);
        }
        let text = SearchText {
            text,
            terms: &terms,
            literal: self.config.literal_search,
        };
        let selection = fields
            .filter(|value| !value.is_null())
            .map(search_selection)
            .transpose()?;
        let mut conditions = vec![];
        for field in &self.searches {
            let mode = match &selection {
                None => crate::search::SearchOverride::Default,
                Some(selection) => {
                    let Some(mode) = selection
                        .iter()
                        .rev()
                        .find(|(name, _)| *name == field.name)
                        .map(|(_, mode)| *mode)
                    else {
                        continue;
                    };
                    mode
                }
            };
            if let Some(condition) = field.with_override(&text, mode)? {
                conditions.push(condition);
            }
        }
        Ok((!conditions.is_empty()).then(|| db::any(conditions)))
    }

    fn prepare_sort(&self, input: Option<&Value>) -> Result<Vec<Order>, Error> {
        if self.sorts.is_empty() {
            return Ok(vec![]);
        }
        let fields = input
            .filter(|value| !value.is_null())
            .map(sort_selection)
            .transpose()?
            .unwrap_or_default();
        Ok(self
            .sorts
            .iter()
            .filter_map(|sort| {
                let direction = if fields.is_empty() {
                    sort.default
                } else {
                    fields
                        .iter()
                        .rev()
                        .find(|(name, _)| *name == sort.name)
                        .filter(|(_, value)| !matches!(value, Some("" | "0")))
                        .map(|(_, value)| {
                            if value.is_some_and(|s| s.eq_ignore_ascii_case("desc")) {
                                Direction::Desc
                            } else {
                                Direction::Asc
                            }
                        })
                };
                direction.map(|dir| (sort.order)(dir))
            })
            .collect())
    }
}

/// Prepared query constraints; values and native conditions are owned by this plan.
#[derive(Debug)]
pub struct Prepared<M> {
    names: Vec<String>,
    filters: Option<Condition>,
    search: Option<Condition>,
    orders: Vec<Order>,
    model: PhantomData<fn() -> M>,
}

impl<M> Prepared<M> {
    /// Whether the plan adds no constraints or ordering.
    pub fn is_empty(&self) -> bool {
        self.filters.is_none() && self.search.is_none() && self.orders.is_empty()
    }

    /// Count of active filters, excluding search and sort.
    pub fn len(&self) -> usize {
        self.names.len()
    }

    /// Names of active filters in declaration order, excluding search and sort.
    pub fn query_names(&self) -> impl Iterator<Item = &str> {
        self.names.iter().map(String::as_str)
    }

    /// Augment the subject query without cloning it. Async execution remains the caller's choice.
    pub fn apply(self, query: Builder<M>) -> Builder<M> {
        let query = query.filter(self.filters).filter(self.search);
        self.orders
            .into_iter()
            .fold(query, |query, order| query.order_by(order))
    }

    /// Add this plan to a query while retaining it for reuse.
    pub fn apply_ref(&self, query: Builder<M>) -> Builder<M> {
        let query = query
            .filter(self.filters.clone())
            .filter(self.search.clone());
        self.orders
            .iter()
            .cloned()
            .fold(query, |query, order| query.order_by(order))
    }
}

// PHP dispatches selection entries with `is_numeric`, not with its bracket index encoding.
fn selection_list_key(key: &str) -> bool {
    let key = key.trim_matches([' ', '\t', '\n', '\r', '\u{b}', '\u{c}']);
    key.bytes().any(|byte| byte.is_ascii_digit()) && key.parse::<f64>().is_ok()
}

fn search_selection(value: &Value) -> Result<Vec<(&str, crate::search::SearchOverride)>, Error> {
    use crate::search::SearchOverride as Override;
    fn list_entry(v: &Value) -> Result<(&str, Override), Error> {
        v.as_str()
            .map(|name| (name, Override::Mode(SearchMode::Like)))
            .ok_or(Error::InvalidQueryOption)
    }
    match value {
        Value::String(name) => Ok(vec![(name, Override::Mode(SearchMode::Like))]),
        Value::Array(values) => values
            .iter()
            .filter(|v| !v.is_null())
            .map(list_entry)
            .collect(),
        Value::Object(map) => map
            .iter()
            .filter_map(|(name, value)| {
                if selection_list_key(name) {
                    (!value.is_null()).then(|| list_entry(value))
                } else {
                    Some(Ok((
                        name.as_str(),
                        value.as_str().map_or(Override::Invalid, |mode| {
                            Override::Mode(SearchMode::from_legacy(mode))
                        }),
                    )))
                }
            })
            .collect(),
        _ => Err(Error::InvalidQueryOption),
    }
}

fn sort_selection(value: &Value) -> Result<Vec<(&str, Option<&str>)>, Error> {
    match value {
        Value::Array(values) => values
            .iter()
            .filter(|v| !v.is_null())
            .map(|v| Ok((v.as_str().ok_or(Error::InvalidQueryOption)?, None)))
            .collect(),
        Value::Object(map) => map
            .iter()
            .filter(|(k, v)| !v.is_null() || !selection_list_key(k))
            .map(|(key, value)| {
                if selection_list_key(key) {
                    Ok((value.as_str().ok_or(Error::InvalidQueryOption)?, None))
                } else if value.is_null() {
                    Ok((key.as_str(), Some("")))
                } else {
                    Ok((
                        key.as_str(),
                        Some(value.as_str().ok_or(Error::InvalidQueryOption)?),
                    ))
                }
            })
            .collect(),
        _ => Err(Error::InvalidQueryOption),
    }
}
