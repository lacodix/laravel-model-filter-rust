use serde_json::{Map, Value};

use crate::Error;

/// An owned request input, separate from the query and filter definitions.
#[derive(Clone, Debug, Default)]
pub struct Input(Map<String, Value>);

impl Input {
    /// Use a programmatic input map. Values are validated when preparing a filter.
    pub fn new(fields: Map<String, Value>) -> Self {
        Self(fields)
    }

    /// Parse only the query string of a Laravel request, never its body.
    pub fn from_request(request: &laravel::http::Request) -> Result<Self, Error> {
        Self::from_query(request.uri().query().unwrap_or_default())
    }

    /// Parse URL-encoded PHP bracket notation. Reject duplicates, malformed UTF-8,
    /// conflicting shapes, and inputs exceeding 64 KiB, 1024 pairs or eight brackets.
    pub fn from_query(query: &str) -> Result<Self, Error> {
        if query.len() > 65_536 {
            return Err(Error::QueryLimit);
        }
        let mut fields = Map::new();
        for (i, pair) in query.split('&').filter(|pair| !pair.is_empty()).enumerate() {
            if i >= 1024 {
                return Err(Error::QueryLimit);
            }
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            let key = decode(key)?;
            let value = Value::String(decode(value)?);
            let (head, brackets) = path(&key)?;
            insert(&mut fields, head, &brackets, value)?;
        }
        for value in fields.values_mut() {
            normalize_arrays(value);
        }
        Ok(Self(fields))
    }

    /// Read the decoded fields in request order.
    pub fn fields(&self) -> &Map<String, Value> {
        &self.0
    }
}

fn path(key: &str) -> Result<(&str, Vec<&str>), Error> {
    let (head, mut rest) = key.find('[').map_or((key, ""), |i| key.split_at(i));
    if head.is_empty() || head.contains(']') || key.chars().any(char::is_control) {
        return Err(Error::MalformedQuery);
    }
    let mut brackets = Vec::new();
    while !rest.is_empty() {
        let (part, next) = rest
            .strip_prefix('[')
            .and_then(|s| s.split_once(']'))
            .ok_or(Error::MalformedQuery)?;
        if part.contains('[') {
            return Err(Error::MalformedQuery);
        }
        if brackets.len() == 8 {
            return Err(Error::QueryLimit);
        }
        brackets.push(part);
        rest = next;
    }
    Ok((head, brackets))
}

fn insert(
    map: &mut Map<String, Value>,
    key: &str,
    rest: &[&str],
    value: Value,
) -> Result<(), Error> {
    if let Some((next, tail)) = rest.split_first() {
        let node = map
            .entry(key.to_owned())
            .or_insert_with(|| Value::Object(Map::new()));
        let children = node.as_object_mut().ok_or(Error::ConflictingQuery)?;
        if next.is_empty() {
            let last = children.keys().filter_map(|s| numeric_key(s)).max();
            let index = last
                .map_or(Some(0), |i| i.checked_add(1))
                .ok_or(Error::QueryLimit)?;
            insert(children, &index.to_string(), tail, value)
        } else {
            insert(children, next, tail, value)
        }
    } else if map.contains_key(key) {
        Err(Error::ConflictingQuery)
    } else {
        map.insert(key.to_owned(), value);
        Ok(())
    }
}

pub(crate) fn numeric_key(key: &str) -> Option<usize> {
    if key.is_empty()
        || (key.len() > 1 && key.starts_with('0'))
        || !key.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    key.parse().ok()
}

fn normalize_arrays(value: &mut Value) {
    if let Value::Object(map) = value {
        for child in map.values_mut() {
            normalize_arrays(child);
        }
        if map
            .keys()
            .enumerate()
            .all(|(i, key)| numeric_key(key) == Some(i))
        {
            *value = Value::Array(std::mem::take(map).into_values().collect());
        }
    }
}

fn decode(text: &str) -> Result<String, Error> {
    let mut out = Vec::with_capacity(text.len());
    let mut bytes = text.bytes();
    while let Some(byte) = bytes.next() {
        out.push(match byte {
            b'+' => b' ',
            b'%' => {
                let a = bytes.next().and_then(hex).ok_or(Error::MalformedQuery)?;
                let b = bytes.next().and_then(hex).ok_or(Error::MalformedQuery)?;
                (a << 4) | b
            }
            other => other,
        });
    }
    String::from_utf8(out).map_err(|_| Error::MalformedQuery)
}

fn hex(byte: u8) -> Option<u8> {
    char::from(byte).to_digit(16).map(|digit| digit as u8)
}
