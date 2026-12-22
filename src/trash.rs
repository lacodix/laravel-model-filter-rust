use laravel::{
    db::{Builder, Condition},
    model::Column,
};

use crate::{Error, Input};

/// Archive visibility chosen before applying the ordinary filter plan.
/// Apply it explicitly to an authorized base query; it does not remove existing scopes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TrashMode {
    /// Only records with a NULL deletion marker.
    #[default]
    Active,
    /// Active and archived records, still subject to all caller constraints.
    WithTrashed,
    /// Only records with a non-NULL deletion marker.
    OnlyTrashed,
}

impl TrashMode {
    /// Read the legacy tokens, but only if the caller separately authorized archive access.
    /// Unavailable or unknown tokens keep the active-only default. When allowed, non-scalar
    /// input is rejected with a structured error.
    pub fn from_input(input: &Input, name: &str, allow_archived: bool) -> Result<Self, Error> {
        if !allow_archived {
            return Ok(Self::Active);
        }
        let Some(value) = input.fields().get(name).filter(|v| !v.is_null()) else {
            return Ok(Self::Active);
        };
        let text = value.as_str().ok_or_else(|| Error::InvalidFilter {
            filter: name.into(),
        })?;
        Ok(match text {
            "with_trashed" => Self::WithTrashed,
            "only_trashed" => Self::OnlyTrashed,
            _ => Self::Active,
        })
    }

    /// Build a visibility constraint without removing an existing predicate.
    pub fn condition<M, T>(self, deleted_at: Column<M, Option<T>>) -> Option<Condition> {
        match self {
            Self::Active => Some(deleted_at.expr().is_null()),
            Self::WithTrashed => None,
            Self::OnlyTrashed => Some(deleted_at.expr().is_not_null()),
        }
    }

    /// Apply to an already authorized base query before normal filtering and search.
    pub fn apply<M, T>(self, query: Builder<M>, deleted_at: Column<M, Option<T>>) -> Builder<M> {
        query.filter(self.condition(deleted_at))
    }
}
