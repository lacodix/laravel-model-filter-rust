use std::{
    borrow::Cow,
    collections::{HashMap, hash_map::Entry},
    fmt,
    marker::PhantomData,
    str::FromStr,
    sync::Arc,
};

use laravel::{
    db::{self, Condition, Expr, IntoExpr},
    model::{Column, ComparableTo, Model, Relation},
    time::civil::Date,
};
use serde::Serialize;
use serde_json::Value;

/// How to handle invalid input for an allowlisted filter.
#[derive(Clone, Copy, Debug, Default)]
pub enum Validation {
    /// Ignore invalid input for this filter, matching PHP's FILTER mode.
    #[default]
    Ignore,
    /// Return a structured error, matching PHP's THROW mode.
    Reject,
}

/// Invalid input for a custom filter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("invalid filter value")]
pub struct InvalidValue;

/// Result of preparing one filter; `None` means it adds no constraint.
pub type FilterResult = Result<Option<Condition>, InvalidValue>;

/// A parsed numeric value that can be bound to a native query. Implement for numeric newtypes.
pub trait NumericValue: FromStr + IntoExpr + PartialOrd + Send + Sync + 'static {
    /// Validate the parsed value itself; reject non-finite floating point values.
    fn is_finite(&self) -> bool {
        true
    }
}

macro_rules! numbers {
    ($($type:ty),* $(,)?) => { $(impl NumericValue for $type {})* };
}
numbers!(
    i8,
    i16,
    i32,
    i64,
    u8,
    u16,
    u32,
    u64,
    laravel::numeric::Decimal
);

impl NumericValue for f32 {
    fn is_finite(&self) -> bool {
        f32::is_finite(*self)
    }
}
impl NumericValue for f64 {
    fn is_finite(&self) -> bool {
        f64::is_finite(*self)
    }
}

/// Text match shape. Pattern characters are passed to the database's LIKE implementation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextMode {
    /// Exact database equality.
    Equal,
    /// Match anywhere.
    Contains,
    /// Match at the start.
    StartsWith,
    /// Match at the end.
    EndsWith,
}

/// Comparison mode for numeric and date values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NumericMode {
    /// Equal.
    Equal,
    /// Not equal.
    NotEqual,
    /// Greater than.
    Greater,
    /// Greater than or equal to.
    AtLeast,
    /// Less than.
    Less,
    /// Less than or equal to.
    AtMost,
    /// Within two inclusive bounds.
    Between,
    /// Within two exclusive bounds.
    BetweenExclusive,
    /// Strictly outside the bounds.
    Outside,
    /// Outside or equal to either bound.
    OutsideInclusive,
}

/// Selection mode for option catalogs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectMode {
    /// Compare to one value.
    Equal,
    /// Match one or more listed values.
    Contains,
    /// Exclude listed values.
    NotContains,
}

/// An option's wire value, label and arbitrary presentation metadata.
#[derive(Clone, Debug, Serialize)]
pub struct OptionMeta {
    /// Exact string accepted in the input.
    pub value: String,
    /// Display label.
    pub label: String,
    /// Application-owned display metadata.
    pub meta: Value,
}

/// Presentation data for a filter. It is not execution authority.
#[derive(Clone, Debug, Serialize)]
pub struct FilterMeta {
    /// Public input key.
    pub name: String,
    /// Display label.
    pub label: String,
    /// Control type for a presenter.
    pub component: String,
    /// Arbitrary display metadata.
    pub meta: Value,
    /// Allowed display choices.
    pub options: Vec<OptionMeta>,
    /// Values for optional shortcuts; the URL still stores the values, not the preset.
    pub presets: Vec<Preset>,
    /// Whether this control accepts a list.
    pub multiple: bool,
}

/// A labeled shortcut for regular input values.
#[derive(Clone, Debug, Serialize)]
pub struct Preset {
    /// Display label.
    pub label: String,
    /// Normal filter input written by the shortcut.
    pub values: Value,
}

/// State of a preset-aware control.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PresetState {
    /// No actual values.
    None,
    /// First matching preset index.
    Preset(usize),
    /// Input is not a preset.
    Custom,
}

impl FilterMeta {
    /// Determine the state using the same scalar normalization for form and programmatic values.
    pub fn preset_state(&self, value: &Value) -> PresetState {
        let normalize = |value: &Value| {
            values(value)
                .into_iter()
                .map(|value| scalar(value).unwrap_or_default().into_owned())
                .collect::<Vec<_>>()
        };
        let current = normalize(value);
        if current.iter().all(String::is_empty) {
            return PresetState::None;
        }
        self.presets
            .iter()
            .position(|preset| normalize(&preset.values) == current)
            .map_or(PresetState::Custom, PresetState::Preset)
    }
}

/// A pure, reusable, model-typed input definition.
pub struct Filter<M> {
    pub(crate) meta: FilterMeta,
    pub(crate) visible: bool,
    pub(crate) applicable: bool,
    pub(crate) validation: Validation,
    pub(crate) prepare: Arc<dyn Fn(&Value) -> FilterResult + Send + Sync>,
    model: PhantomData<fn() -> M>,
}

impl<M> fmt::Debug for Filter<M> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Filter")
            .field("metadata", &self.meta)
            .finish_non_exhaustive()
    }
}

impl<M> Filter<M> {
    /// Register a custom parser/validator and predicate. It receives input, not a root query.
    pub fn custom(
        name: impl Into<String>,
        prepare: impl Fn(&Value) -> FilterResult + Send + Sync + 'static,
    ) -> Self {
        let name = name.into();
        Self {
            meta: FilterMeta {
                label: name.clone(),
                name,
                component: "text".into(),
                meta: Value::Null,
                options: vec![],
                presets: vec![],
                multiple: false,
            },
            visible: true,
            applicable: true,
            validation: Validation::Ignore,
            prepare: Arc::new(prepare),
            model: PhantomData,
        }
    }

    /// Set how invalid input is handled.
    pub fn validation(mut self, validation: Validation) -> Self {
        self.validation = validation;
        self
    }
    /// Replace the external name; for example, to keep a legacy query key.
    pub fn name(mut self, name: impl Into<String>) -> Self {
        self.meta.name = name.into();
        self
    }
    /// Set the presentation title.
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.meta.label = label.into();
        self
    }
    /// Choose a presentation component name.
    pub fn component(mut self, component: impl Into<String>) -> Self {
        self.meta.component = component.into();
        self
    }
    /// Attach arbitrary presentation metadata.
    pub fn meta(mut self, meta: Value) -> Self {
        self.meta.meta = meta;
        self
    }
    /// Set ordered, application-owned shortcut values.
    pub fn presets(mut self, presets: impl IntoIterator<Item = Preset>) -> Self {
        self.meta.presets = presets.into_iter().collect();
        self
    }
    /// Modify presentation metadata for an exact catalog value, without changing validation.
    pub fn option_meta(mut self, value: &str, meta: Value) -> Self {
        if let Some(option) = self
            .meta
            .options
            .iter_mut()
            .find(|option| option.value == value)
        {
            option.meta = meta;
        }
        self
    }
    /// Hide the filter from the catalog and disable it for input.
    pub fn visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }
    /// Disable/query-gate this filter for the current context without hiding it.
    pub fn applicable(mut self, applicable: bool) -> Self {
        self.applicable = applicable;
        self
    }
    /// Inspect its presentation definition.
    pub fn metadata(&self) -> &FilterMeta {
        &self.meta
    }

    /// Filter a typed text model column.
    pub fn text(name: impl Into<String>, column: Column<M, String>, mode: TextMode) -> Self {
        Self::text_expr(name, column.expr(), mode)
    }

    /// Filter a trusted text expression, such as a JSON leaf or joined column.
    pub fn text_expr(name: impl Into<String>, expression: Expr, mode: TextMode) -> Self {
        Self::custom(name, move |value| {
            let value = scalar(value).ok_or(InvalidValue)?;
            Ok(Some(text_condition(
                expression.clone(),
                mode,
                &value,
                false,
                false,
            )))
        })
    }

    /// Filter a typed boolean column using PHP scalar truthiness (`"0"` is false).
    pub fn boolean(name: impl Into<String>, column: Column<M, bool>) -> Self {
        let expr = column.expr();
        Self::custom(name, move |value| Ok(Some(expr.clone().eq(truth(value)?))))
            .component("boolean")
    }

    /// Filter allowlisted boolean flags submitted as a named object; combines them with AND.
    pub fn options(
        name: impl Into<String>,
        fields: impl IntoIterator<Item = (String, Column<M, bool>)>,
    ) -> Self {
        let fields: Vec<_> = fields
            .into_iter()
            .map(|(name, column)| (name, column.expr()))
            .collect();
        let metadata = fields
            .iter()
            .map(|(name, _)| option(name.clone(), name.clone()))
            .collect();
        let mut filter = Self::custom(name, move |value| {
            let map = value.as_object().ok_or(InvalidValue)?;
            let conditions = fields
                .iter()
                .filter_map(|(name, column)| {
                    map.get(name)
                        .filter(|v| !v.is_null())
                        .map(|value| truth(value).map(|v| column.clone().eq(v)))
                })
                .collect::<Result<Vec<_>, _>>()?;
            Ok((!conditions.is_empty()).then(|| db::all(conditions)))
        })
        .component("option");
        filter.meta.options = metadata;
        filter
    }

    /// Filter a numeric column, binding its declared scalar type rather than a string.
    pub fn numeric<T>(
        name: impl Into<String>,
        column: Column<M, T>,
        mode: NumericMode,
        min: Option<T>,
        max: Option<T>,
    ) -> Self
    where
        T: NumericValue,
    {
        Self::numeric_expr(name, column.expr(), mode, min, max)
    }

    /// Filter a trusted numeric scalar expression or scalar subquery usable in `WHERE`.
    /// A grouped aggregate that needs `HAVING` must be applied on the caller's query instead.
    pub fn numeric_expr<T>(
        name: impl Into<String>,
        expression: Expr,
        mode: NumericMode,
        min: Option<T>,
        max: Option<T>,
    ) -> Self
    where
        T: NumericValue,
    {
        let mut filter = Self::custom(name, move |value| {
            compare(expression.clone(), mode, value, |input| {
                let text = numeric_scalar(input).ok_or(InvalidValue)?;
                let typed: T = text.trim().parse().map_err(|_| InvalidValue)?;
                if !typed.is_finite()
                    || min.as_ref().is_some_and(|min| &typed < min)
                    || max.as_ref().is_some_and(|max| &typed > max)
                {
                    return Err(InvalidValue);
                }
                Ok(typed.into_expr())
            })
        })
        .component("numeric");
        filter.meta.multiple = mode.range();
        filter
    }

    /// Compare the date part of a trusted expression. Accepts ISO `YYYY-MM-DD` dates.
    pub fn date(name: impl Into<String>, expression: Expr, mode: NumericMode) -> Self {
        Self::date_with(name, expression, mode, |text| {
            if text.len() != 10 {
                return Err(InvalidValue);
            }
            let date: Date = text.parse().map_err(|_| InvalidValue)?;
            if date.to_string() != text {
                return Err(InvalidValue);
            }
            Ok(date)
        })
    }

    /// Customize the wire format for dates without changing database date comparisons.
    pub fn date_with(
        name: impl Into<String>,
        expression: Expr,
        mode: NumericMode,
        parse: impl Fn(&str) -> Result<Date, InvalidValue> + Send + Sync + 'static,
    ) -> Self {
        let date = expression.date();
        let mut filter = Self::custom(name, move |value| {
            compare(date.clone(), mode, value, |input| {
                let text = scalar(input).ok_or(InvalidValue)?;
                Ok(parse(&text)?.into_expr())
            })
        })
        .component("date");
        filter.meta.multiple = mode.range();
        filter
    }

    /// Resolve a typed selection against `(wire value, label, database value)` choices.
    /// The PHP sentinel `__null__` is reserved when `null_label` is given.
    /// Equal-mode choices with an empty wire key are ignored; use a nonempty key to bind an empty string.
    pub fn select<T>(
        name: impl Into<String>,
        column: Column<M, T>,
        mode: SelectMode,
        choices: impl IntoIterator<Item = (String, String, impl ComparableTo<T>)>,
        null_label: Option<&str>,
    ) -> Self {
        Self::select_expr(name, column.expr(), mode, choices, null_label)
    }

    /// Resolve a selection against an explicitly trusted expression.
    pub fn select_expr(
        name: impl Into<String>,
        expr: Expr,
        mode: SelectMode,
        choices: impl IntoIterator<Item = (String, String, impl IntoExpr)>,
        null_label: Option<&str>,
    ) -> Self {
        let (choices, metadata) = catalog(choices, null_label, mode);
        let nullable = null_label.is_some();
        let mut filter = Self::custom(name, move |value| {
            let (selected, null) = select_values(value, mode, &choices, nullable)?;
            Ok(Some(selection(expr.clone(), mode, selected, null)))
        })
        .component("select");
        filter.meta.options = metadata;
        filter.meta.multiple = mode != SelectMode::Equal;
        filter
    }

    /// Filter parents by a related model's selected ID. `NotContains` means NOT EXISTS.
    pub fn belongs_to_many<R, T>(
        name: impl Into<String>,
        relation: R,
        id: Column<R::Related, T>,
        mode: SelectMode,
        choices: impl IntoIterator<Item = (String, String, impl ComparableTo<T>)>,
    ) -> Self
    where
        M: Model,
        R: Relation<M>,
    {
        let (choices, metadata) = catalog(choices, None, mode);
        let id = id.expr();
        let mut filter = Self::custom(name, move |value| {
            let (selected, _) = select_values(value, mode, &choices, false)?;
            let positive = if mode == SelectMode::Equal {
                SelectMode::Equal
            } else {
                SelectMode::Contains
            };
            let predicate = relation.exists_where(selection(id.clone(), positive, selected, false));
            Ok(Some(if mode == SelectMode::NotContains {
                !predicate
            } else {
                predicate
            }))
        })
        .component("select");
        filter.meta.options = metadata;
        filter.meta.multiple = mode != SelectMode::Equal;
        filter
    }

    /// Wrap a related filter in a native correlated existence condition. Chain for nested paths.
    pub fn related<R>(self, relation: R) -> Filter<R::Parent>
    where
        R: RelationLink<M>,
    {
        let Self {
            meta,
            visible,
            applicable,
            validation,
            prepare,
            ..
        } = self;
        Filter {
            meta,
            visible,
            applicable,
            validation,
            prepare: Arc::new(move |value| {
                Ok(prepare(value)?.map(|condition| relation.exists(condition)))
            }),
            model: PhantomData,
        }
    }
}

/// Explicit parent/child relation adapter for composing filter definitions.
pub struct Link<P, R>(R, PhantomData<fn() -> P>);

impl<P, R> fmt::Debug for Link<P, R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Link")
    }
}

impl<P: Model, R: Relation<P>> Link<P, R> {
    /// Construct a link from a relation generated by Laravel's model macro.
    pub fn new(relation: R) -> Self {
        Self(relation, PhantomData)
    }
}

/// Maps a predicate over a child model to a predicate over its parent.
pub trait RelationLink<M>: Send + Sync + 'static {
    /// The outer model.
    type Parent;
    /// Build a correlation for the inner condition.
    fn exists(&self, condition: Condition) -> Condition;
}

impl<P: Model, R: Relation<P>> RelationLink<R::Related> for Link<P, R> {
    type Parent = P;
    fn exists(&self, condition: Condition) -> Condition {
        self.0.exists_where(condition)
    }
}

pub(crate) fn scalar(value: &Value) -> Option<Cow<'_, str>> {
    match value {
        Value::String(s) => Some(Cow::Borrowed(s)),
        Value::Number(n) => Some(Cow::Owned(n.to_string())),
        Value::Bool(v) => Some(Cow::Borrowed(if *v { "1" } else { "" })),
        _ => None,
    }
}

pub(crate) fn numeric_scalar(value: &Value) -> Option<Cow<'_, str>> {
    match value {
        Value::Number(_) | Value::String(_) => scalar(value),
        _ => None,
    }
}

pub(crate) fn truth(value: &Value) -> Result<bool, InvalidValue> {
    Ok(match value {
        Value::Bool(v) => *v,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty() && s != "0",
        _ => return Err(InvalidValue),
    })
}

pub(crate) fn text_condition(
    expr: Expr,
    mode: TextMode,
    text: &str,
    case_sensitive: bool,
    literal: bool,
) -> Condition {
    if mode == TextMode::Equal {
        return expr.eq(text);
    }
    if literal && !case_sensitive {
        return match mode {
            TextMode::Contains => expr.contains(text),
            TextMode::StartsWith => expr.starts_with(text),
            TextMode::EndsWith => expr.ends_with(text),
            TextMode::Equal => unreachable!(),
        };
    }
    let (prefix, suffix) = match mode {
        TextMode::StartsWith => ("", "%"),
        TextMode::EndsWith => ("%", ""),
        _ => ("%", "%"),
    };
    let pattern = format!("{prefix}{text}{suffix}");
    if case_sensitive {
        expr.like_case_sensitive(pattern)
    } else {
        expr.like(pattern)
    }
}

impl NumericMode {
    fn range(self) -> bool {
        matches!(
            self,
            Self::Between | Self::BetweenExclusive | Self::Outside | Self::OutsideInclusive
        )
    }
}

pub(crate) fn values(value: &Value) -> Vec<&Value> {
    match value {
        Value::Array(values) => values.iter().collect(),
        Value::Object(map) => map.values().collect(),
        _ => vec![value],
    }
}

fn compare(
    expr: Expr,
    mode: NumericMode,
    value: &Value,
    parse: impl Fn(&Value) -> Result<Expr, InvalidValue>,
) -> FilterResult {
    use NumericMode::*;
    if !mode.range() {
        let v = parse(value)?;
        return Ok(Some(match mode {
            Equal => expr.eq(v),
            NotEqual => expr.ne(v),
            Greater => expr.gt(v),
            AtLeast => expr.ge(v),
            Less => expr.lt(v),
            AtMost => expr.le(v),
            _ => unreachable!(),
        }));
    }
    if !value.is_array() && !value.is_object() {
        return Err(InvalidValue);
    }
    let items = values(value);
    if items.is_empty() {
        return Ok(None);
    }
    let [low, high] = items.as_slice() else {
        return Err(InvalidValue);
    };
    let parse_bound = |value: &Value| {
        if value.is_null() || value.as_str() == Some("") {
            Ok(None)
        } else {
            parse(value).map(Some)
        }
    };
    let low = parse_bound(low)?.map(|v| match mode {
        Between => expr.clone().ge(v),
        BetweenExclusive => expr.clone().gt(v),
        Outside => expr.clone().lt(v),
        OutsideInclusive => expr.clone().le(v),
        _ => unreachable!(),
    });
    let high = parse_bound(high)?.map(|v| match mode {
        Between => expr.le(v),
        BetweenExclusive => expr.lt(v),
        Outside => expr.gt(v),
        OutsideInclusive => expr.ge(v),
        _ => unreachable!(),
    });
    Ok(match (low, high) {
        (Some(lo), Some(hi)) if matches!(mode, Outside | OutsideInclusive) => Some(lo | hi),
        (Some(lo), Some(hi)) => Some(lo & hi),
        (one, other) => one.or(other),
    })
}

fn option(value: String, label: String) -> OptionMeta {
    OptionMeta {
        value,
        label,
        meta: Value::Null,
    }
}

pub(crate) type Catalog = HashMap<String, Expr>;

pub(crate) fn catalog(
    choices: impl IntoIterator<Item = (String, String, impl IntoExpr)>,
    null_label: Option<&str>,
    mode: SelectMode,
) -> (Catalog, Vec<OptionMeta>) {
    let mut metadata = vec![];
    if let Some(label) = null_label {
        metadata.push(option("__null__".into(), label.into()));
    }
    let mut indexed = HashMap::new();
    for (wire, label, value) in choices {
        if (null_label.is_some() && wire == "__null__")
            || (mode == SelectMode::Equal && wire.is_empty())
        {
            continue;
        }
        if let Entry::Vacant(entry) = indexed.entry(wire) {
            metadata.push(option(entry.key().clone(), label));
            entry.insert(value.into_expr());
        }
    }
    (indexed, metadata)
}

pub(crate) fn select_values(
    value: &Value,
    mode: SelectMode,
    choices: &Catalog,
    nullable: bool,
) -> Result<(Vec<Expr>, bool), InvalidValue> {
    if mode == SelectMode::Equal && (value.is_array() || value.is_object()) {
        return Err(InvalidValue);
    }
    let mut selected = vec![];
    let mut null = false;
    for value in values(value) {
        let wire = scalar(value).ok_or(InvalidValue)?;
        if nullable && wire == "__null__" {
            null = true;
        } else {
            let expr = choices.get(wire.as_ref()).ok_or(InvalidValue)?;
            selected.push(expr.clone());
        }
    }
    Ok((selected, null))
}

pub(crate) fn selection(
    col: Expr,
    mode: SelectMode,
    mut selected: Vec<Expr>,
    null: bool,
) -> Condition {
    if mode == SelectMode::Equal {
        return if null {
            col.is_null()
        } else if let Some(value) = selected.pop() {
            col.eq(value)
        } else {
            db::any(Vec::<Condition>::new())
        };
    }
    if mode == SelectMode::NotContains {
        let matched = col.clone().is_not_in(selected);
        if null {
            matched & col.is_not_null()
        } else {
            matched
        }
    } else {
        let matched = col.clone().is_in(selected);
        if null {
            matched | col.is_null()
        } else {
            matched
        }
    }
}
