//! The two pattern matchers behind `@routeis` and `@haserror`.
//!
//! [`fnmatch`] is PHP's `fnmatch()` without flags, which `appstract/laravel-blade-directives`
//! 1.14.0 (MIT) uses to match a route's name. Translated from the C library's rules as PHP
//! exposes them: `*` matches any text, including `/`; `?` one character; `[…]` one character of a
//! set, with ranges, `[:class:]` classes and a `!` or `^` that negates the set; and `\` makes the
//! next character literal. A `[` that opens no complete set is a literal `[`, a trailing `\`
//! matches nothing, and an unknown character class makes the whole match fail.
//!
//! [`str_is`] is Laravel's `Str::is()`, which `MessageBag::get()` uses for a field name with a
//! `*`: every other character is literal.
//!
//! Text is matched by Unicode character, which is what the C library does in a UTF-8 locale.

/// Whether `text` matches `pattern`.
pub(crate) fn fnmatch(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let text: Vec<char> = text.chars().collect();
    matches(&pattern, &text)
}

/// What a pattern item says about the text's next character.
enum Item {
    /// The item is a `*`.
    Star,
    /// The item matches and is `chars` pattern characters long.
    Consumed(usize),
    /// The item doesn't match.
    Failed,
}

/// Matches with one pass over the text: a `*` takes one more character of text each time the
/// rest of the pattern fails after it.
fn matches(p: &[char], t: &[char]) -> bool {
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
            Item::Consumed(chars) => {
                at += chars;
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
    while matches!(p.get(at), Some('*')) {
        at += 1;
    }
    at == p.len()
}

fn item(p: &[char], at: usize, c: Option<char>) -> Item {
    match p.get(at) {
        Some('*') => Item::Star,
        Some('?') => c.map_or(Item::Failed, |_| Item::Consumed(1)),
        Some('[') => match bracket(p, at, c) {
            Bracket::Invalid => Item::Failed,
            Bracket::Literal => matched('[', 1, c),
            Bracket::Set { chars, matched } => {
                if matched {
                    Item::Consumed(chars)
                } else {
                    Item::Failed
                }
            }
        },
        // A trailing backslash matches nothing; otherwise the next character is literal.
        Some('\\') => match p.get(at + 1) {
            Some(next) => matched(*next, 2, c),
            None => Item::Failed,
        },
        Some(&item) => matched(item, 1, c),
        None => Item::Failed,
    }
}

fn matched(item: char, width: usize, c: Option<char>) -> Item {
    if Some(item) == c {
        Item::Consumed(width)
    } else {
        Item::Failed
    }
}

/// What follows a `[` in a pattern.
enum Bracket {
    /// The set is invalid, as an unknown character class makes it: nothing matches.
    Invalid,
    /// No complete set follows: the `[` is a literal character.
    Literal,
    /// A set of `chars` pattern characters that matches the text's character or not.
    Set { chars: usize, matched: bool },
}

/// Reads the bracket expression that starts at `start` and says whether it matches `c`.
fn bracket(p: &[char], start: usize, c: Option<char>) -> Bracket {
    let mut at = start + 1;
    let negated = matches!(p.get(at), Some('!') | Some('^'));
    if negated {
        at += 1;
    }
    let mut matched = false;
    let mut first = true;
    while let Some(&item) = p.get(at) {
        let end = match item {
            // `]` closes the set, unless it is the set's first item.
            ']' if !first => {
                return Bracket::Set {
                    chars: at + 1 - start,
                    matched: matched != negated,
                };
            }
            '[' if p.get(at + 1) == Some(&':') => {
                let Some((name, after)) = character_class(p, at) else {
                    return Bracket::Invalid;
                };
                matched |= c.is_some_and(|c| in_class(name, c));
                after
            }
            '\\' => {
                let Some(&escaped) = p.get(at + 1) else {
                    return Bracket::Literal;
                };
                matched |= Some(escaped) == c;
                at + 2
            }
            low => {
                // A range `low-high`, unless the `-` is the set's last item.
                if p.get(at + 1) == Some(&'-') && !matches!(p.get(at + 2), None | Some(']')) {
                    let (high, after) = match p[at + 2] {
                        '\\' => match p.get(at + 3) {
                            Some(&high) => (high, at + 4),
                            None => return Bracket::Literal,
                        },
                        high => (high, at + 3),
                    };
                    matched |= c.is_some_and(|c| low <= c && c <= high);
                    after
                } else {
                    matched |= Some(low) == c;
                    at + 1
                }
            }
        };
        at = end;
        first = false;
    }
    Bracket::Literal
}

/// Reads `[:name:]` at `at` into a known class's name and the position after it.
fn character_class(p: &[char], at: usize) -> Option<(&'static str, usize)> {
    let rest: String = p[at + 2..].iter().take(12).collect();
    let end = rest.find(":]")?;
    let name = match &rest[..end] {
        "alpha" => "alpha",
        "alnum" => "alnum",
        "blank" => "blank",
        "cntrl" => "cntrl",
        "digit" => "digit",
        "graph" => "graph",
        "lower" => "lower",
        "print" => "print",
        "punct" => "punct",
        "space" => "space",
        "upper" => "upper",
        "xdigit" => "xdigit",
        _ => return None,
    };
    Some((name, at + 2 + end + 2))
}

fn in_class(name: &str, c: char) -> bool {
    match name {
        "alpha" => c.is_alphabetic(),
        "alnum" => c.is_alphanumeric(),
        "blank" => c == ' ' || c == '\t',
        "cntrl" => c.is_control(),
        "digit" => c.is_numeric(),
        "graph" => !c.is_control() && !c.is_whitespace(),
        "lower" => c.is_lowercase(),
        "print" => !c.is_control(),
        "punct" => c.is_ascii_punctuation(),
        "space" => c.is_whitespace(),
        "upper" => c.is_uppercase(),
        _ => c.is_ascii_hexdigit(),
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
            ("?", "é", true),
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
            ("[a-]", "-", true),
            ("[a-]", "a", true),
            ("[a\\-z]", "-", true),
            ("[a\\-z]", "b", false),
            ("[a\\-z]", "z", true),
            ("[[:alpha:]]at", "cat", true),
            ("[[:digit:]]at", "cat", false),
            ("[[:upper:][:digit:]]x", "9x", true),
            ("[[:alpha:]]", "é", true),
            ("[*]", "*", true),
            ("[?]", "?", true),
            ("[é]", "é", true),
            ("*[cx]heckout", "webshop.checkout", true),
        ] {
            assert_eq!(fnmatch(pattern, text), expected, "{pattern:?} ~ {text:?}");
        }
        // An unknown class makes the whole match fail.
        assert!(!fnmatch("[[:x]]", "["));
        assert!(!fnmatch("a[[:x]]", "a["));
        assert!(!fnmatch("*[[:x]]", "a["));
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
            ("[", "[", true),
            ("[a", "[a", true),
            ("[a", "a", false),
            ("a[b", "a[b", true),
            ("webshop.[cx]heckout", "webshop.checkout", true),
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
