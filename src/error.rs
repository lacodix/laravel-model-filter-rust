/// A query input or filter preparation error. Raw user values are not included.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// A percent escape, UTF-8 sequence or bracket path was invalid.
    #[error("malformed query string")]
    MalformedQuery,
    /// A key was repeated or used as both a scalar and a container.
    #[error("conflicting query parameters")]
    ConflictingQuery,
    /// A structural query limit was exceeded.
    #[error("query string limit exceeded")]
    QueryLimit,
    /// A required named group does not exist.
    #[error("unknown filter group")]
    UnknownGroup,
    /// An allowlisted filter received invalid input.
    #[error("invalid value for filter {filter}")]
    InvalidFilter {
        /// The declared public name of the filter.
        filter: String,
    },
    /// The search value, field selection or sort has an invalid shape.
    #[error("invalid search or sort input")]
    InvalidQueryOption,
    /// The configured search length or term count was exceeded.
    #[error("search limit exceeded")]
    SearchLimit,
    /// The pinned ORM cannot portably escape this case-sensitive pattern.
    #[error("case-sensitive literal search is unsupported for this pattern")]
    UnsupportedLiteralSearch,
}
