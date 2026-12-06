//! PHP's value semantics for untyped directive arguments.
//!
//! The PHP package passes template expressions to PHP constructs without a type: `(bool)`,
//! `is_null()`, `gettype()`, string interpolation and a loose `==`. These helpers give Blade
//! values in Rust the same treatment.

use oxblade::{
    error::{Error, ErrorKind, Result},
    value::{Arg, Value},
};

/// A render error without a source location.
pub(crate) fn fault(message: impl Into<String>) -> Error {
    Error::new(ErrorKind::Render, message, None)
}

/// PHP 8's `(bool)` cast: `null`, `false`, zero, `""`, `"0"` and an empty array are false.
pub(crate) fn boolval(value: &Value<'_>) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(value) => *value,
        Value::Int(value) => *value != 0,
        Value::Float(value) => *value != 0.0,
        Value::Str(text) | Value::Html(text) => nonempty_string(text),
        Value::List(items) => !items.is_empty(),
        Value::Map(fields) => !fields.is_empty(),
        Value::Json(serde_json::Value::Null) => false,
        Value::Json(serde_json::Value::Bool(value)) => *value,
        Value::Json(serde_json::Value::Number(number)) => number.as_i64().map_or_else(
            || number.as_f64().is_some_and(|value| value != 0.0),
            |value| value != 0,
        ),
        Value::Json(serde_json::Value::String(text)) => nonempty_string(text),
        Value::Json(serde_json::Value::Array(items)) => !items.is_empty(),
        Value::Json(serde_json::Value::Object(fields)) => !fields.is_empty(),
        Value::Object(object) => match object.underlying() {
            Some(value) => boolval(value),
            None => true,
        },
    }
}

fn nonempty_string(text: &str) -> bool {
    !text.is_empty() && text != "0"
}

/// PHP's `gettype()`.
pub(crate) fn gettype(value: &Value<'_>) -> &'static str {
    match value {
        Value::Null | Value::Json(serde_json::Value::Null) => "NULL",
        Value::Bool(_) | Value::Json(serde_json::Value::Bool(_)) => "boolean",
        Value::Int(_) => "integer",
        Value::Float(_) => "double",
        Value::Str(_) | Value::Html(_) | Value::Json(serde_json::Value::String(_)) => "string",
        Value::List(_) | Value::Map(_) => "array",
        Value::Json(serde_json::Value::Array(_)) | Value::Json(serde_json::Value::Object(_)) => "array",
        Value::Json(serde_json::Value::Number(number)) if number.is_i64() => "integer",
        Value::Json(serde_json::Value::Number(_)) => "double",
        Value::Object(object) => match object.underlying() {
            Some(value) => gettype(value),
            None => "object",
        },
    }
}

/// PHP 8's `==` between a string on the left and any value on the right.
pub(crate) fn string_loose_eq(left: &str, right: &Value<'_>) -> bool {
    match right {
        Value::Str(text) | Value::Html(text) => text == left,
        Value::Json(serde_json::Value::String(text)) => text == left,
        Value::Bool(value) => *value && !left.is_empty(),
        Value::Json(serde_json::Value::Bool(value)) => *value && !left.is_empty(),
        Value::Object(object) => match object.underlying() {
            Some(value) => string_loose_eq(left, value),
            None => false,
        },
        _ => false,
    }
}

/// PHP's string conversion of a scalar, as `(string)` and `strval()` perform it.
pub(crate) fn strval(value: &Value<'_>) -> Result<String> {
    match value {
        Value::Null | Value::Json(serde_json::Value::Null) => Ok(String::new()),
        Value::Bool(true) | Value::Json(serde_json::Value::Bool(true)) => Ok("1".to_owned()),
        Value::Bool(false) | Value::Json(serde_json::Value::Bool(false)) => Ok(String::new()),
        Value::Int(value) => Ok(value.to_string()),
        Value::Str(text) | Value::Html(text) => Ok(text.to_string()),
        Value::Json(serde_json::Value::String(text)) => Ok(text.clone()),
        // PHP prints floats through its own precision rules; the engine's `php::strval` has them.
        Value::Float(_) | Value::Json(serde_json::Value::Number(_)) => {
            oxblade::library::function("php::strval", vec![Arg::Value(value.clone())])
                .ok_or_else(|| fault("php::strval is unavailable"))?
                .and_then(|value| value.display())
        }
        Value::Object(object) => match object.underlying() {
            Some(value) => strval(value),
            None => object.display(),
        },
        Value::List(_)
        | Value::Map(_)
        | Value::Json(serde_json::Value::Array(_))
        | Value::Json(serde_json::Value::Object(_)) => Err(fault(format!(
            "{} cannot be converted to a string",
            value.type_name()
        ))),
    }
}

/// Reads the argument at `index` as a string, failing like PHP's "expects a string" errors.
pub(crate) fn string_arg<'r, 'a>(name: &str, args: &'r [Value<'a>], index: usize) -> Result<&'r str> {
    args.get(index)
        .and_then(|value| match value {
            Value::Str(text) | Value::Html(text) => Some(text.as_ref()),
            Value::Json(serde_json::Value::String(text)) => Some(text.as_str()),
            _ => None,
        })
        .ok_or_else(|| fault(format!("{name} expects a string argument {}", index + 1)))
}
