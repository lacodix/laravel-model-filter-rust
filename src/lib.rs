#![doc = include_str!("../README.md")]

mod error;
mod filter;
mod input;
#[cfg(feature = "scaffold")]
pub mod scaffold;
mod search;
mod set;
mod timeframe;
mod trash;
#[cfg(feature = "views")]
pub mod views;

pub use error::Error;
pub use filter::{
    Filter, FilterMeta, FilterResult, InvalidValue, Link, NumericMode, NumericValue, OptionMeta,
    Preset, PresetState, RelationLink, SelectMode, TextMode, Validation,
};
pub use input::Input;
pub use search::{SearchField, SearchMode, SearchText};
pub use set::{
    Config, DEFAULT_GROUP, Direction, FilterSet, Logic, Prepared, SearchLimitBehavior, Sort,
};
pub use timeframe::{PivotWindow, TimeframePrecision};
pub use trash::TrashMode;
