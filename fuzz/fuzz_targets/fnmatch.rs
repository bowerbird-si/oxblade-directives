#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|input: (&str, &str)| {
    let (pattern, text) = input;
    // Short inputs are compared with a matcher written the obvious way, which backtracks.
    if pattern.len() <= 12 && text.len() <= 12 {
        let characters = |text: &str| text.chars().collect::<Vec<_>>();
        if !pattern.contains(['[', '\\']) {
            assert_eq!(
                oxblade_directives::__private::fnmatch(pattern, text),
                wildcard(&characters(pattern), &characters(text)),
                "{pattern:?} ~ {text:?}"
            );
        }
        assert_eq!(
            oxblade_directives::__private::str_is(pattern, text),
            stars_only(pattern.as_bytes(), text.as_bytes()),
            "{pattern:?} ~ {text:?}"
        );
    }
    // Longer inputs only have to finish.
    let _ = oxblade_directives::__private::fnmatch(pattern, text);
    let _ = oxblade_directives::__private::str_is(pattern, text);
});

/// `*` for any text, `?` for one character, everything else literal.
fn wildcard(pattern: &[char], text: &[char]) -> bool {
    match pattern.split_first() {
        None => text.is_empty(),
        Some(('*', rest)) => (0..=text.len()).any(|taken| wildcard(rest, &text[taken..])),
        Some(('?', rest)) => !text.is_empty() && wildcard(rest, &text[1..]),
        Some((item, rest)) => text.first() == Some(item) && wildcard(rest, &text[1..]),
    }
}

/// `*` for any text, everything else literal.
fn stars_only(pattern: &[u8], text: &[u8]) -> bool {
    match pattern.split_first() {
        None => text.is_empty(),
        Some((b'*', rest)) => (0..=text.len()).any(|taken| stars_only(rest, &text[taken..])),
        Some((item, rest)) => text.first() == Some(item) && stars_only(rest, &text[1..]),
    }
}
