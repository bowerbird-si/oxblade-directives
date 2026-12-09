#![no_main]

use libfuzzer_sys::fuzz_target;
use serde_json::json;

fuzz_target!(|input: (&str, &str)| {
    let (key, value) = input;
    let Ok(attribute) = oxblade_directives::__private::data_attribute(&json!(key), &json!(value))
    else {
        return;
    };
    let Some(inner) = attribute
        .strip_prefix("data-")
        .and_then(|attribute| attribute.strip_prefix(key))
        .and_then(|attribute| attribute.strip_prefix("=\""))
        .and_then(|attribute| attribute.strip_suffix('"'))
    else {
        panic!("{key:?} gave {attribute:?}")
    };
    // Inside the quotes there is no markup and no quote, only entities.
    assert!(!inner.contains(['"', '<', '>', '\'']), "{value:?} gave {attribute:?}");
    let mut rest = inner;
    while let Some(at) = rest.find('&') {
        let (before, after) = rest.split_at(at);
        assert!(!before.contains('&'), "{value:?} gave {attribute:?}");
        let entity = after
            .strip_prefix("&amp;")
            .or_else(|| after.strip_prefix("&lt;"))
            .or_else(|| after.strip_prefix("&gt;"))
            .or_else(|| after.strip_prefix("&quot;"))
            .or_else(|| after.strip_prefix("&#039;"))
            .unwrap_or_else(|| panic!("{value:?} gave {attribute:?}"));
        rest = entity;
    }
    // A key and a value without special characters are printed as they are.
    let plain = |text: &str| {
        text.bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"-._~".contains(&byte))
    };
    if plain(key) && plain(value) {
        assert_eq!(attribute, format!("data-{key}=\"{value}\""));
    }
});
