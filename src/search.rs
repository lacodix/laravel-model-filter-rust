use std::{fmt, marker::PhantomData, sync::Arc};

use laravel::{
    db::{self, Condition, Expr},
    model::Column,
};

use crate::{Error, RelationLink, TextMode, filter::text_condition};

/// How to combine terms within one search field.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SearchMode {
    /// Database equality against the entire input.
    Equal,
    /// Match the entire input anywhere.
    #[default]
    Like,
    /// Match the entire input anywhere, case sensitively.
    LikeCaseSensitive,
    /// Match at the start.
    StartsWith,
    /// Match at the start, case sensitively.
    StartsWithCaseSensitive,
    /// Match at the end.
    EndsWith,
    /// Match at the end, case sensitively.
    EndsWithCaseSensitive,
    /// Match any whitespace-delimited term.
    ContainsAny,
    /// Match any term, case sensitively.
    ContainsAnyCaseSensitive,
    /// Match all terms in this field.
    ContainsAll,
    /// Match all terms in this field, case sensitively.
    ContainsAllCaseSensitive,
}

impl SearchMode {
    /// Parse legacy mode names. Unknown names fall back to `Like`, as in PHP.
    pub fn from_legacy(name: &str) -> Self {
        match name.to_ascii_lowercase().as_str() {
            "equal" => Self::Equal,
            "like_case" => Self::LikeCaseSensitive,
            "starts_with" => Self::StartsWith,
            "starts_with_case" => Self::StartsWithCaseSensitive,
            "ends_with" => Self::EndsWith,
            "ends_with_case" => Self::EndsWithCaseSensitive,
            "contains_any" => Self::ContainsAny,
            "contains_any_case" => Self::ContainsAnyCaseSensitive,
            "contains_all" => Self::ContainsAll,
            "contains_all_case" => Self::ContainsAllCaseSensitive,
            _ => Self::Like,
        }
    }

    fn condition(self, expr: &Expr, input: &SearchText<'_>) -> Result<Condition, Error> {
        use SearchMode::*;
        let position = match self {
            Equal => TextMode::Equal,
            StartsWith | StartsWithCaseSensitive => TextMode::StartsWith,
            EndsWith | EndsWithCaseSensitive => TextMode::EndsWith,
            _ => TextMode::Contains,
        };
        let sensitive = matches!(
            self,
            LikeCaseSensitive
                | StartsWithCaseSensitive
                | EndsWithCaseSensitive
                | ContainsAnyCaseSensitive
                | ContainsAllCaseSensitive
        );
        if input.literal && sensitive && input.text.contains(['%', '_', '\\']) {
            return Err(Error::UnsupportedLiteralSearch);
        }
        let condition =
            |term: &str| text_condition(expr.clone(), position, term, sensitive, input.literal);
        Ok(match self {
            ContainsAny | ContainsAnyCaseSensitive if input.terms.len() > 1 => {
                db::any(input.terms.iter().map(|term| condition(term)))
            }
            ContainsAll | ContainsAllCaseSensitive if input.terms.len() > 1 => {
                db::all(input.terms.iter().map(|term| condition(term)))
            }
            _ => condition(input.text),
        })
    }
}

/// A validated search term passed to a model-owned extension.
#[derive(Debug)]
pub struct SearchText<'a> {
    /// Trimmed original text.
    pub text: &'a str,
    /// Nonempty whitespace-delimited terms.
    pub terms: &'a [&'a str],
    /// Whether SQL wildcard characters must be matched literally.
    pub literal: bool,
}

type Strategy = dyn Fn(&SearchText<'_>) -> Result<Option<Condition>, Error> + Send + Sync;

/// An allowlisted searchable field or trusted model-owned strategy.
pub struct SearchField<M> {
    pub(crate) name: String,
    kind: SearchKind,
    model: PhantomData<fn() -> M>,
}

enum SearchKind {
    Builtin(Expr, SearchMode),
    Custom(Arc<Strategy>),
    Related(Box<RelatedStrategy>),
}

#[derive(Clone, Copy)]
pub(crate) enum SearchOverride {
    Default,
    Mode(SearchMode),
    Invalid,
}

type RelatedStrategy =
    dyn Fn(&SearchText<'_>, SearchOverride) -> Result<Option<Condition>, Error> + Send + Sync;

impl<M> fmt::Debug for SearchField<M> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SearchField")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

impl<M> SearchField<M> {
    /// Lift this field through a native relation. Built-in field overrides are preserved;
    /// custom child strategies still cannot be replaced by input.
    pub fn related<R: RelationLink<M>>(self, relation: R) -> SearchField<R::Parent> {
        let Self { name, kind, .. } = self;
        SearchField {
            name,
            kind: SearchKind::Related(Box::new(move |text, mode| {
                Ok(kind
                    .condition(text, mode)?
                    .map(|condition| relation.exists(condition)))
            })),
            model: PhantomData,
        }
    }

    /// Register a named text column.
    pub fn new(name: impl Into<String>, column: Column<M, String>, mode: SearchMode) -> Self {
        Self::expression(name, column.expr(), mode)
    }

    /// Register a trusted expression including a joined column or a JSON leaf.
    pub fn expression(name: impl Into<String>, expr: Expr, mode: SearchMode) -> Self {
        Self {
            name: name.into(),
            kind: SearchKind::Builtin(expr, mode),
            model: PhantomData,
        }
    }

    /// Register a strategy that cannot be replaced by a request field override. It can return a
    /// native nested relation condition and cannot rewrite the subject query.
    pub fn custom(
        name: impl Into<String>,
        strategy: impl Fn(&SearchText<'_>) -> Result<Option<Condition>, Error> + Send + Sync + 'static,
    ) -> Self {
        Self {
            name: name.into(),
            kind: SearchKind::Custom(Arc::new(strategy)),
            model: PhantomData,
        }
    }

    /// Build this field's predicate. Useful when adapting a field inside relation searches.
    pub fn condition(&self, text: &SearchText<'_>) -> Result<Option<Condition>, Error> {
        self.with_override(text, SearchOverride::Default)
    }

    pub(crate) fn with_override(
        &self,
        text: &SearchText<'_>,
        mode: SearchOverride,
    ) -> Result<Option<Condition>, Error> {
        self.kind.condition(text, mode)
    }
}

impl SearchKind {
    fn condition(
        &self,
        text: &SearchText<'_>,
        mode: SearchOverride,
    ) -> Result<Option<Condition>, Error> {
        match self {
            Self::Builtin(expr, default) => match mode {
                SearchOverride::Default => default.condition(expr, text).map(Some),
                SearchOverride::Mode(mode) => mode.condition(expr, text).map(Some),
                SearchOverride::Invalid => Err(Error::InvalidQueryOption),
            },
            Self::Custom(strategy) => strategy(text),
            Self::Related(build) => build(text, mode),
        }
    }
}
