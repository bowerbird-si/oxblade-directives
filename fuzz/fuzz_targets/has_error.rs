#![no_main]

use libfuzzer_sys::fuzz_target;
use serde_json::Value;

/// Three JSON documents, each on its own line: the view's `errors`, its `form_errors` and the keys.
fn documents(input: &[u8]) -> Option<(Value, Value, Value)> {
    let mut lines = input.split(|&byte| byte == b'\n');
    let errors = serde_json::from_slice(lines.next()?).ok()?;
    let bags = serde_json::from_slice(lines.next()?).ok()?;
    let keys = serde_json::from_slice(lines.next()?).ok()?;
    Some((errors, bags, keys))
}

/// Whether a bag, or bags, hold no message at all.
fn empty(value: &Value) -> bool {
    let list = |field: &Value| field.as_array().is_some_and(Vec::is_empty);
    match value {
        Value::Null => true,
        Value::Array(items) => items.iter().all(list),
        Value::Object(fields) => fields.values().all(|field| list(field) || empty(field)),
        _ => false,
    }
}

fuzz_target!(|input: &[u8]| {
    let Some((errors, bags, keys)) = documents(input) else {
        return;
    };
    let Ok(has) = oxblade_directives::__private::has_error(&errors, &bags, &keys) else {
        return;
    };
    // A bag without messages has nothing, whatever the keys.
    if empty(&errors) && empty(&bags) {
        assert!(!has, "{errors} with {bags} and {keys} gave {has}");
    }
});
