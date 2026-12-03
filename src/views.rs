//! Optional MiniJinja controls. Rendering never grants permission to use a filter.

use laravel::{
    container::Registrar,
    foundation::ServiceProvider,
    view::{self, View},
};
use serde::Serialize;
use serde_json::Value;

use crate::{
    FilterMeta, Input,
    filter::{numeric_scalar, scalar, truth, values},
};

/// Registers the overridable `lacodix-filter::controls` view.
#[derive(Clone, Copy, Debug, Default)]
pub struct FilterViews;

impl ServiceProvider for FilterViews {
    fn register(&self, app: &mut Registrar) {
        app.views()
            .namespace("lacodix-filter", laravel::embed!("resources/views"));
    }
}

/// Render controls inside a caller-owned GET form. With `form`, controls can also
/// be rendered elsewhere in the page and associated with that form's ID.
/// `filters` must describe the same request-local catalog used for execution.
pub fn controls<'a>(
    filters: impl IntoIterator<Item = &'a FilterMeta>,
    input: &Input,
    form: Option<&str>,
) -> View {
    #[derive(Serialize)]
    struct Context<'a> {
        form: Option<&'a str>,
        filters: Vec<Control<'a>>,
    }
    let filters = filters
        .into_iter()
        .map(|meta| {
            let value = input.fields().get(&meta.name).unwrap_or(&Value::Null);
            let value = match meta.component.as_str() {
                "option" => named_flags(meta, value).unwrap_or(Value::Null),
                "boolean" if value.as_str() != Some("") => flag_wire(value).unwrap_or(Value::Null),
                "numeric" => numeric_wire(meta.multiple, value).unwrap_or(Value::Null),
                _ => wire_value(value),
            };
            Control { meta, value }
        })
        .collect();
    view::view("lacodix-filter::controls", Context { form, filters })
}

#[derive(Serialize)]
struct Control<'a> {
    meta: &'a FilterMeta,
    value: Value,
}

fn named_flags(meta: &FilterMeta, value: &Value) -> Option<Value> {
    let map = value.as_object()?;
    let mut flags = serde_json::Map::new();
    for option in &meta.options {
        if let Some(value) = map.get(&option.value).filter(|v| !v.is_null()) {
            flags.insert(option.value.clone(), flag_wire(value)?);
        }
    }
    Some(Value::Object(flags))
}

fn flag_wire(value: &Value) -> Option<Value> {
    truth(value)
        .ok()
        .map(|value| Value::from(if value { "1" } else { "0" }))
}

fn numeric_wire(multiple: bool, value: &Value) -> Option<Value> {
    let number = |value: &Value| numeric_scalar(value).map(|value| Value::from(value.into_owned()));
    if !multiple {
        return number(value);
    }
    if !value.is_array() && !value.is_object() {
        return None;
    }
    let items = values(value);
    let [low, high] = items.as_slice() else {
        return None;
    };
    let bound = |value: &Value| {
        if value.is_null() {
            Some(Value::Null)
        } else {
            number(value)
        }
    };
    Some(Value::Array(vec![bound(low)?, bound(high)?]))
}

fn wire_value(value: &Value) -> Value {
    match value {
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(name, value)| (name.clone(), wire_value(value)))
                .collect(),
        ),
        Value::Array(_) => Value::Array(values(value).into_iter().map(wire_value).collect()),
        _ => scalar(value).map_or(Value::Null, |v| Value::String(v.into_owned())),
    }
}
