use laravel::{
    db::{self, Condition, Expr, IntoExpr},
    model::{Column, ComparableTo, Model, Relation},
    time::{
        Timestamp,
        civil::{Date, DateTime, Time},
        tz::TimeZone,
    },
};
use serde_json::Value;

use crate::{
    Filter, InvalidValue, SelectMode,
    filter::{catalog, scalar, select_values, selection},
};

/// The calendar window used by a pivot timeframe filter (UTC).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TimeframePrecision {
    /// A calendar day (`YYYY-MM-DD`).
    Day,
    /// A calendar month (`YYYY-MM`).
    #[default]
    Month,
    /// A calendar year (`YYYY`, 1900 or later).
    Year,
}

/// Trusted SQL expressions for the two nullable pivot timestamps.
#[derive(Clone, Debug)]
pub struct PivotWindow {
    start: Expr,
    end: Expr,
    precision: TimeframePrecision,
    timestamps: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Ever,
    Current,
    Overlap,
    Start,
    End,
    Never,
    NotCurrent,
}

impl Mode {
    fn parse(value: Option<&Value>) -> Result<Self, InvalidValue> {
        let Some(value) = value.filter(|v| !v.is_null()) else {
            return Ok(Self::Ever);
        };
        let value = scalar(value).ok_or(InvalidValue)?;
        Ok(match value.as_ref() {
            "current" => Self::Current,
            "timeframe" => Self::Overlap,
            "start_in_timeframe" => Self::Start,
            "end_in_timeframe" => Self::End,
            "never" => Self::Never,
            "not_current" => Self::NotCurrent,
            _ => Self::Ever,
        })
    }

    fn inverse(self) -> bool {
        matches!(self, Self::Never | Self::NotCurrent)
    }
}

impl<M: Model> Filter<M> {
    /// Filter a native many-to-many relation by selected IDs and a pivot date window.
    /// The query-string shape is `name[mode]`, `name[values]` (or `name[values][]`),
    /// `name[from]`, `name[to]`. Periods are UTC calendar windows. Current time
    /// comes from the Laravel application clock when present, otherwise the system clock.
    pub fn timeframe<R, T>(
        name: impl Into<String>,
        relation: R,
        id: Column<R::Related, T>,
        mode: SelectMode,
        choices: impl IntoIterator<Item = (String, String, impl ComparableTo<T>)>,
        window: PivotWindow,
    ) -> Self
    where
        R: Relation<M>,
    {
        let (choices, metadata) = catalog(choices, None, mode);
        let id = id.expr();
        let precision = window.precision;
        let mut filter = Self::custom(name, move |value| {
            let map = value.as_object().ok_or(InvalidValue)?;
            // A submitted HTML control with every member blank is absent, not `ever`.
            if ["mode", "from", "to", "values"].iter().all(|key| {
                map.get(*key)
                    .is_none_or(|value| value.is_null() || value.as_str() == Some(""))
            }) && map.get("mode").and_then(Value::as_str) == Some("")
            {
                return Ok(None);
            }
            let requested = Mode::parse(map.get("mode"))?;
            let from = date_input(map.get("from"), precision)?;
            let to = date_input(map.get("to"), precision)?;
            let invert = requested.inverse() || mode == SelectMode::NotContains;
            let mut predicates = Vec::with_capacity(2);
            let value = map.get("values").filter(|v| !v.is_null());
            if value.and_then(Value::as_str) == Some("") {
                return Err(InvalidValue);
            }
            if let Some(value) = value {
                // Inverted timeframe modes accept omitted selections; when IDs are provided,
                // keep requiring the application-owned catalog rather than broadening the query.
                let selection_mode = if mode == SelectMode::Equal
                    && !(requested.inverse() && (value.is_array() || value.is_object()))
                {
                    SelectMode::Equal
                } else {
                    SelectMode::Contains
                };
                let (selected, _) = select_values(value, selection_mode, &choices, false)?;
                if !(selected.is_empty() && requested.inverse()) {
                    predicates.push(selection(id.clone(), selection_mode, selected, false));
                }
            } else if !requested.inverse() && mode != SelectMode::Equal {
                predicates.push(id.clone().is_in(Vec::<Expr>::new()));
            }
            if let Some(predicate) = window.condition(requested, from, to)? {
                predicates.push(predicate);
            }
            let condition = if predicates.is_empty() {
                relation.exists()
            } else {
                relation.exists_where(db::all(predicates))
            };
            Ok(Some(if invert { !condition } else { condition }))
        })
        .component(match precision {
            TimeframePrecision::Day => "timeframe-day",
            TimeframePrecision::Month => "timeframe-month",
            TimeframePrecision::Year => "timeframe-year",
        });
        filter.meta.multiple = mode != SelectMode::Equal;
        filter.meta.options = metadata;
        filter
    }
}

impl PivotWindow {
    /// Bind UTC bounds in the same representation as native `Timestamp` columns.
    /// On SQLite, use this only with consistently encoded Laravel `Timestamp` values.
    /// SQLite's `CURRENT_TIMESTAMP` default writes civil text, not the native timestamp encoding.
    /// Use [`Self::civil`] for uniformly civil storage, or normalize mixed legacy data first.
    pub fn timestamp<J>(
        start: Column<J, Option<Timestamp>>,
        end: Column<J, Option<Timestamp>>,
        precision: TimeframePrecision,
    ) -> Self {
        Self {
            start: start.expr(),
            end: end.expr(),
            precision,
            timestamps: true,
        }
    }

    /// Use nullable database columns storing UTC civil datetimes without an offset.
    pub fn civil<J>(
        start: Column<J, Option<DateTime>>,
        end: Column<J, Option<DateTime>>,
        precision: TimeframePrecision,
    ) -> Self {
        Self::civil_expressions(start.expr(), end.expr(), precision)
    }

    /// Use trusted expressions in the database's native civil datetime format.
    pub fn civil_expressions(start: Expr, end: Expr, precision: TimeframePrecision) -> Self {
        Self {
            start,
            end,
            precision,
            timestamps: false,
        }
    }

    fn bound(&self, datetime: DateTime) -> Result<Expr, InvalidValue> {
        if self.timestamps {
            Ok(TimeZone::UTC
                .to_timestamp(datetime)
                .map_err(|_| InvalidValue)?
                .into_expr())
        } else {
            Ok(datetime.into_expr())
        }
    }

    fn condition(
        &self,
        mode: Mode,
        from: Option<Date>,
        to: Option<Date>,
    ) -> Result<Option<Condition>, InvalidValue> {
        if matches!(mode, Mode::Never | Mode::Ever) {
            return Ok(None);
        }
        if mode == Mode::NotCurrent {
            let now = self.bound(utc_now())?;
            return Ok(Some(
                (self.start.clone().is_null() | self.start.clone().le(now.clone()))
                    & (self.end.clone().is_null() | self.end.clone().ge(now)),
            ));
        }
        let (from, to) = match (mode, from, to) {
            (Mode::Current, _, _) => {
                let today = utc_now().date();
                (today, today)
            }
            (_, Some(from), Some(to)) => (from, to),
            (_, from, to) => {
                let today = utc_now().date();
                (from.unwrap_or(today), to.unwrap_or(today))
            }
        };
        let lo = self.bound(self.precision.first(from).to_datetime(Time::MIN))?;
        let last = self.precision.last(to);
        let (hi, inclusive) = if !self.timestamps && last == Date::MAX {
            // Civil time has no representable next day at its ceiling.
            (self.bound(DateTime::MAX)?, true)
        } else {
            let tomorrow = last.tomorrow().map_err(|_| InvalidValue)?;
            (self.bound(tomorrow.to_datetime(Time::MIN))?, false)
        };
        let before_end = |expr: Expr| {
            if inclusive {
                expr.le(hi.clone())
            } else {
                expr.lt(hi.clone())
            }
        };
        Ok(Some(match mode {
            Mode::Start => self.start.clone().ge(lo) & before_end(self.start.clone()),
            Mode::End => self.end.clone().ge(lo) & before_end(self.end.clone()),
            _ => {
                (self.start.clone().is_null() | before_end(self.start.clone()))
                    & (self.end.clone().is_null() | self.end.clone().ge(lo))
            }
        }))
    }
}

impl TimeframePrecision {
    fn first(self, date: Date) -> Date {
        match self {
            Self::Day => date,
            Self::Month => date.first_of_month(),
            Self::Year => date.first_of_year(),
        }
    }
    fn last(self, date: Date) -> Date {
        match self {
            Self::Day => date,
            Self::Month => date.last_of_month(),
            Self::Year => date.last_of_year(),
        }
    }
}

fn utc_now() -> DateTime {
    if laravel::context::Context::current().is_some() {
        laravel::now().datetime()
    } else {
        Timestamp::now().to_zoned_datetime(TimeZone::UTC).datetime()
    }
}

fn date_input(
    value: Option<&Value>,
    precision: TimeframePrecision,
) -> Result<Option<Date>, InvalidValue> {
    let Some(value) = value.filter(|v| !v.is_null() && v.as_str() != Some("")) else {
        return Ok(None);
    };
    let value = scalar(value).ok_or(InvalidValue)?;
    let (year, month, day) = match precision {
        TimeframePrecision::Day if value.len() == 10 => {
            let date: Date = value.parse().map_err(|_| InvalidValue)?;
            if date.to_string() != value {
                return Err(InvalidValue);
            }
            return Ok(Some(date));
        }
        TimeframePrecision::Month if value.len() == 7 => {
            let (year, month) = value.split_once('-').ok_or(InvalidValue)?;
            if year.len() != 4
                || month.len() != 2
                || !year.bytes().all(|b| b.is_ascii_digit())
                || !month.bytes().all(|b| b.is_ascii_digit())
            {
                return Err(InvalidValue);
            }
            (
                year.parse().map_err(|_| InvalidValue)?,
                month.parse().map_err(|_| InvalidValue)?,
                1,
            )
        }
        TimeframePrecision::Year
            if value.len() == 4 && value.bytes().all(|b| b.is_ascii_digit()) =>
        {
            let year = value.parse().map_err(|_| InvalidValue)?;
            if year < 1900 {
                return Err(InvalidValue);
            }
            (year, 1, 1)
        }
        _ => return Err(InvalidValue),
    };
    Date::new(year, month, day)
        .map(Some)
        .map_err(|_| InvalidValue)
}
