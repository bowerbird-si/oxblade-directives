//! The two pattern matchers behind `@routeis` and `@haserror`.
//!
//! [`fnmatch`] is PHP's `fnmatch()` without flags, which `appstract/laravel-blade-directives`
//! 1.14.0 (MIT) uses to match a route's name. Translated from the C library's rules as PHP
//! exposes them in the `C` locale, where it works byte by byte: `*` matches any text, including
//! `/`; `?` one byte; `[…]` one byte of a set, with ranges, `[:class:]` classes over ASCII, and a
//! `!` or `^` that negates the set; and `\` makes the next byte literal. A `[` that opens no
//! complete set is a literal `[`, a trailing `\` matches nothing, and an unknown class makes the
//! whole match fail.
//!
//! The conformance oracle runs PHP in the `C` locale, and so does PHP wherever no locale is set.
//! In a UTF-8 locale the C library matches characters instead of bytes and its classes know
//! letters outside ASCII. Route names are ASCII, where the two agree.
//!
//! [`str_is`] is Laravel's `Str::is()`, which `MessageBag::get()` uses for a field name with a
//! `*`: every other character is literal.

/// Whether `text` matches `pattern`.
pub(crate) fn fnmatch(pattern: &str, text: &str) -> bool {
    matches(pattern.as_bytes(), text.as_bytes())
}

/// What a pattern item says about the text's next byte.
enum Item {
    /// The item is a `*`.
    Star,
    /// The item matches and is `bytes` pattern bytes long.
    Consumed(usize),
    /// The item doesn't match.
    Failed,
}

/// Matches with one pass over the text: a `*` takes one more byte of text each time the rest of
/// the pattern fails after it.
fn matches(p: &[u8], t: &[u8]) -> bool {
    let mut at = 0;
    let mut ti = 0;
    // The pattern position after the last `*`, and the text it has taken so far.
    let mut star: Option<(usize, usize)> = None;
    while ti < t.len() {
        match item(p, at, Some(t[ti])) {
            Item::Star => {
                star = Some((at + 1, ti));
                at += 1;
            }
            Item::Consumed(bytes) => {
                at += bytes;
                ti += 1;
            }
            Item::Failed => match star {
                Some((after, taken)) => {
                    at = after;
                    ti = taken + 1;
                    star = Some((after, taken + 1));
                }
                None => return false,
            },
        }
    }
    while matches!(p.get(at), Some(b'*')) {
        at += 1;
    }
    at == p.len()
}

fn item(p: &[u8], at: usize, c: Option<u8>) -> Item {
    match p.get(at) {
        None => Item::Failed,
        Some(b'*') => Item::Star,
        Some(b'?') => c.map_or(Item::Failed, |_| Item::Consumed(1)),
        Some(b'[') => match bracket(p, at, c) {
            Bracket::Invalid => Item::Failed,
            Bracket::Literal => matched(b'[', 1, c),
            Bracket::Set { bytes, matched } => {
                if matched {
                    Item::Consumed(bytes)
                } else {
                    Item::Failed
                }
            }
        },
        // A trailing backslash matches nothing; otherwise the next byte is literal.
        Some(b'\\') => match p.get(at + 1) {
            Some(next) => matched(*next, 2, c),
            None => Item::Failed,
        },
        Some(&byte) => matched(byte, 1, c),
    }
}

fn matched(byte: u8, width: usize, c: Option<u8>) -> Item {
    if Some(byte) == c {
        Item::Consumed(width)
    } else {
        Item::Failed
    }
}

/// What follows a `[` in a pattern.
enum Bracket {
    /// The set is invalid, as an unknown character class makes it: nothing matches.
    Invalid,
    /// No complete set follows: the `[` is a literal byte.
    Literal,
    /// A set of `bytes` pattern bytes that matches the text's byte or not.
    Set { bytes: usize, matched: bool },
}

/// Reads the bracket expression that starts at `start` and says whether it matches `c`.
fn bracket(p: &[u8], start: usize, c: Option<u8>) -> Bracket {
    let mut at = start + 1;
    let negated = matches!(p.get(at), Some(b'!' | b'^'));
    if negated {
        at += 1;
    }
    let mut matched = false;
    let mut first = true;
    while let Some(&byte) = p.get(at) {
        // `]` closes the set, unless it is the set's first item.
        if byte == b']' && !first {
            return Bracket::Set {
                bytes: at + 1 - start,
                matched: matched != negated,
            };
        }
        if byte == b'[' {
            match class(p, at) {
                Err(()) => return Bracket::Invalid,
                Ok(Some((class, after))) => {
                    match class {
                        Class::Named(name) => matched |= c.is_some_and(|c| in_class(name, c)),
                        // A collating symbol or an equivalence class names one byte.
                        Class::One(byte) => matched |= Some(byte) == c,
                    }
                    at = after;
                    first = false;
                    continue;
                }
                // A `[` that starts no class is an item of the set.
                Ok(None) => {}
            }
        }
        let Some((low, after)) = item_start(p, at) else {
            return Bracket::Literal;
        };
        // A range `low-high`, unless the `-` is the set's last item.
        if p.get(after) == Some(&b'-') && !matches!(p.get(after + 1), None | Some(b']')) {
            let Some((high, end)) = item_start(p, after + 1) else {
                return Bracket::Literal;
            };
            matched |= c.is_some_and(|c| low <= c && c <= high);
            at = end;
        } else {
            matched |= Some(low) == c;
            at = after;
        }
        first = false;
    }
    Bracket::Literal
}

/// The byte that an item of a set starts with, and the position after it: a backslash makes the
/// next byte literal. `None` when a backslash ends the pattern.
fn item_start(p: &[u8], at: usize) -> Option<(u8, usize)> {
    match p.get(at) {
        Some(b'\\') => p.get(at + 1).map(|byte| (*byte, at + 2)),
        Some(&byte) => Some((byte, at + 1)),
        None => None,
    }
}

/// What a `[` names inside a set.
enum Class {
    /// A character class by name.
    Named(&'static str),
    /// A collating symbol or an equivalence class, which name one byte.
    One(u8),
}

/// Reads `[:name:]`, `[.byte.]` or `[=byte=]` at `at` into what it names and the position after
/// it. `Ok(None)` when the `[` starts none of them; `Err` when it starts one that is unknown or
/// never closed, which makes the whole match fail.
fn class(p: &[u8], at: usize) -> Result<Option<(Class, usize)>, ()> {
    let marker = match p.get(at + 1) {
        Some(marker @ (b':' | b'.' | b'=')) => *marker,
        _ => return Ok(None),
    };
    let inner_start = at + 2;
    let end = (inner_start..p.len())
        .find(|&at| p[at] == marker && p.get(at + 1) == Some(&b']'))
        .ok_or(())?;
    let inner = &p[inner_start..end];
    let class = match (marker, inner) {
        (b':', name) => Class::Named(match name {
            b"alpha" => "alpha",
            b"digit" => "digit",
            b"alnum" => "alnum",
            b"space" => "space",
            b"upper" => "upper",
            b"lower" => "lower",
            b"punct" => "punct",
            b"print" => "print",
            b"graph" => "graph",
            b"cntrl" => "cntrl",
            b"xdigit" => "xdigit",
            b"blank" => "blank",
            _ => return Err(()),
        }),
        (_, [byte]) => Class::One(*byte),
        _ => return Err(()),
    };
    Ok(Some((class, end + 2)))
}

fn in_class(name: &str, c: u8) -> bool {
    match name {
        "alpha" => c.is_ascii_alphabetic(),
        "digit" => c.is_ascii_digit(),
        "alnum" => c.is_ascii_alphanumeric(),
        "space" => b" \t\n\x0b\x0c\r".contains(&c),
        "upper" => c.is_ascii_uppercase(),
        "lower" => c.is_ascii_lowercase(),
        "punct" => c.is_ascii_punctuation(),
        "print" => (0x20..=0x7e).contains(&c),
        "graph" => (0x21..=0x7e).contains(&c),
        "cntrl" => c < 0x20 || c == 0x7f,
        "xdigit" => c.is_ascii_hexdigit(),
        _ => c == b' ' || c == b'\t',
    }
}

/// Laravel's `Str::is()`: `*` matches any text, and every other character is literal.
pub(crate) fn str_is(pattern: &str, text: &str) -> bool {
    let mut segments = pattern.split('*');
    let Some(first) = segments.next() else {
        return false;
    };
    let Some(mut rest) = text.strip_prefix(first) else {
        return false;
    };
    let closes_with_star = pattern.ends_with('*');
    // Without a closing star the last segment ends the text, and no other segment takes it.
    let last = (!closes_with_star).then(|| segments.next_back()).flatten();
    if let Some(last) = last {
        let Some(tail) = rest.strip_suffix(last) else {
            return false;
        };
        rest = tail;
    } else if !closes_with_star {
        // The pattern is one literal.
        return rest.is_empty();
    }
    for segment in segments {
        match rest.find(segment) {
            Some(at) => rest = &rest[at + segment.len()..],
            None => return false,
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::{fnmatch, str_is};

    #[test]
    fn stars_questions_and_literals() {
        for (pattern, text, expected) in [
            ("*", "", true),
            ("x*", "", false),
            ("", "", true),
            ("", "a", false),
            ("?", "", false),
            ("?", "a", true),
            ("a?c", "abc", true),
            ("a*c", "ac", true),
            ("a*c", "ab/c", true),
            ("a*b*c", "aXbYc", true),
            ("a*b*c", "acb", false),
            ("**", "anything", true),
            ("webshop.*", "webshop.checkout", true),
            ("webshop.*", "admin.checkout", false),
            ("*.checkout", "webshop.checkout", true),
            ("*c*o*t", "webshop.checkout", true),
            ("*t*u", "webshop.checkout", false),
            ("shop.*", "shop.checkout/items", true),
        ] {
            assert_eq!(fnmatch(pattern, text), expected, "{pattern:?} ~ {text:?}");
        }
    }

    #[test]
    fn a_question_mark_matches_one_byte_as_in_the_c_locale() {
        for (pattern, text, expected) in [
            ("?", "é", false),
            ("??", "é", true),
            ("???", "é", false),
            ("a?c", "aéc", false),
            ("?*", "é", true),
            ("\\é", "é", true),
            ("[é]", "é", false),
            ("[[:alpha:]]", "é", false),
            ("[a-z]", "é", false),
            ("[[:digit:]]", "²", false),
            ("[[:alpha:]]", "²", false),
        ] {
            assert_eq!(fnmatch(pattern, text), expected, "{pattern:?} ~ {text:?}");
        }
    }

    #[test]
    fn sets() {
        for (pattern, text, expected) in [
            ("[cx]heck", "check", true),
            ("[cx]heck", "aheck", false),
            ("[!x]eck", "ceck", true),
            ("[!x]eck", "xeck", false),
            ("[^x]eck", "xeck", false),
            ("[a-z]at", "cat", true),
            ("[a-z]at", "Cat", false),
            ("[]x]", "]", true),
            ("[]x]", "a", false),
            ("[[]", "[", true),
            ("[]-a]", "-", false),
            ("[a-]", "-", true),
            ("[a-]", "a", true),
            ("[--0]", "/", true),
            ("[-]", "-", true),
            ("[a-]]", "]", false),
            ("[^]a]", "]", false),
            ("[a\\-z]", "-", true),
            ("[a\\-z]", "b", false),
            ("[a\\-z]", "z", true),
            // A backslash makes the next byte literal; a range can start there.
            ("[\\a-z]", "b", true),
            ("[\\a-z]", "a", true),
            ("[\\a-z]", "-", false),
            ("[\\a-z]", "z", true),
            ("[\\a-z]", "\\", false),
            ("[\\]]", "]", true),
            ("[\\]]", "\\", false),
            ("[\\\\]", "\\", true),
            ("[\\\\]", "]", false),
            ("[\\*]", "*", true),
            ("[?]", "?", true),
            ("[z-a]", "m", false),
            ("[[:alpha:]]at", "cat", true),
            ("[[:digit:]]at", "cat", false),
            ("[[:upper:][:digit:]]x", "9x", true),
            ("[*]", "*", true),
            ("*[cx]heckout", "webshop.checkout", true),
            ("webshop.[cx]heckout", "webshop.checkout", true),
        ] {
            assert_eq!(fnmatch(pattern, text), expected, "{pattern:?} ~ {text:?}");
        }
    }

    #[test]
    fn classes_know_ascii_only_and_unknown_ones_fail_the_match() {
        for (name, byte, expected) in [
            ("alpha", b'a', true),
            ("alpha", b'5', false),
            ("digit", b'5', true),
            ("alnum", b'_', false),
            ("space", b' ', true),
            ("upper", b'A', true),
            ("lower", b'a', true),
            ("punct", b'_', true),
            ("print", b' ', true),
            ("graph", b' ', false),
            ("cntrl", 0x7f, true),
            ("xdigit", b'f', true),
            ("blank", b'\t', true),
            // The C library knows no class of these names.
            ("word", b'a', false),
            ("ascii", b'a', false),
            ("x", b'a', false),
        ] {
            let pattern = format!("[[:{name}:]]");
            assert_eq!(
                fnmatch(&pattern, &(byte as char).to_string()),
                expected,
                "{name:?} ~ {byte:?}"
            );
        }
        // An unknown class makes the whole match fail, whatever follows.
        assert!(!fnmatch("[[:x]]a", "a"));
        assert!(!fnmatch("*[[:x]]", "a["));
        assert!(!fnmatch("[[:alpha]", "a"));
        // A collating symbol or an equivalence class names one byte.
        assert!(fnmatch("[[.a.]]", "a"));
        assert!(fnmatch("[[=a=]]", "a"));
        assert!(!fnmatch("[[.a.]]", "b"));
        assert!(!fnmatch("[[.ab.]]", "a"));
    }

    #[test]
    fn escapes_and_unclosed_sets_are_literal() {
        for (pattern, text, expected) in [
            ("\\*", "*", true),
            ("\\*", "x", false),
            ("\\?", "?", true),
            ("\\[x", "[x", true),
            ("a\\bc", "abc", true),
            ("a\\bc", "ac", false),
            ("\\", "\\", false),
            ("\\", "a", false),
            ("*\\", "a\\", false),
            ("[", "[", true),
            ("[a", "[a", true),
            ("[a", "a", false),
            ("a[b", "a[b", true),
            ("[]", "[]", true),
            ("[!", "[!", true),
            // A set that a backslash ends matches nothing.
            ("[a\\", "[a\\", false),
            ("[a-z", "[a-z", true),
            ("webshop.checkout\\*", "webshop.checkout", false),
        ] {
            assert_eq!(fnmatch(pattern, text), expected, "{pattern:?} ~ {text:?}");
        }
    }

    #[test]
    fn many_stars_stay_linear() {
        let long = "a".repeat(2_000);
        let pattern = "*a*".repeat(200);
        assert!(fnmatch(&pattern, &long));
        assert!(!fnmatch(&format!("{pattern}b"), &long));
        assert!(!fnmatch(&"*ab*".repeat(200), &long));
    }

    #[test]
    fn str_is_treats_everything_but_a_star_as_literal() {
        for (pattern, text, expected) in [
            ("webshop.*", "webshop.checkout", true),
            ("webshop.*", "admin.checkout", false),
            ("*.checkout", "webshop.checkout", true),
            ("*", "anything", true),
            ("", "", true),
            ("", "a", false),
            ("a*", "a", true),
            ("a*b*c", "aXbYc", true),
            ("a*b*c", "acb", false),
            // A literal after several stars ends the text; the stars take what comes before.
            ("a*b", "aXbb", true),
            ("*****x", "xxxxx", true),
            ("**a", "xa", true),
            ("a*b*c", "aXbYcZc", true),
            ("a*b*c", "aXbYcZ", false),
            ("*a*b", "xaXb", true),
            ("*a*b", "xaXbxx", false),
            ("a*b", "ab", true),
            ("a*b", "a", false),
            ("a.b", "axb", false),
            ("a?b", "axb", false),
            ("a[bc]d", "a[bc]d", true),
            ("a[bc]d", "abd", false),
            ("user.*", "user.email", true),
            ("users.*", "user.email", false),
        ] {
            assert_eq!(str_is(pattern, text), expected, "{pattern:?} ~ {text:?}");
        }
    }
}
