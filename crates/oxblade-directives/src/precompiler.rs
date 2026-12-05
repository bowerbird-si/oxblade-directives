//! Compile-time rewrites for the directive forms one oxblade registration can't express.
//!
//! The PHP package compiles a directive to PHP code, so one name can be a block, an inline echo
//! or a tag depending on its arguments. A precompiler gives the templates the same forms:
//!
//! | Template | Rewritten to | Because |
//! | --- | --- | --- |
//! | `@istrue($v, 'x')` | `@istrue($v){{ 'x' }}@endistrue` | the two-argument form echoes its second argument |
//! | `@mix('/css/app.css')` | `{{ mix_tag('/css/app.css') }}` | the tag keeps the newline after it, a URL doesn't |
//! | `@pushonce('js:foobar')` | `@pushonce('js', 'foobar')` | oxblade's `@pushonce` takes the stack and the key apart |
//! | `@routeis('admin.*')` | `@if (route_is('admin.*'))` | a condition that reads the current route |
//! | `@routeisnot('p')` | `@unless (route_is('p'))` | same |
//! | `@haserror('email')` | `@if (is_some(error('email')))` | a condition that reads the error bag |
//!
//! Every rewrite stays on its line, so diagnostics keep their line numbers. The scanner follows
//! Blade's rules for finding a directive: an `@` after a letter, digit or underscore is text,
//! `@@name` is an escaped literal, the name is case-sensitive, and its arguments end at the
//! parenthesis that closes the one after the name.

/// Rewrites every directive form that needs it. Sources without them are returned unchanged.
pub(crate) fn rewrite(source: &str) -> String {
    let mut out = String::new();
    let mut copied = 0;
    let mut at = 0;
    while let Some((start, directive)) = find(source, at) {
        let end = match directive.args {
            Some(args) => args.end,
            None => start + 1 + directive.name.len(),
        };
        if let Some(replacement) = rewrite_directive(&directive) {
            out.push_str(&source[copied..start]);
            out.push_str(&replacement);
            copied = end;
        }
        at = end;
    }
    if copied == 0 {
        return source.to_owned();
    }
    out.push_str(&source[copied..]);
    out
}

/// The inline-echo directives, each with the name that closes the block they become.
const INLINE_ECHO: [(&str, &str); 4] = [
    ("istrue", "endistrue"),
    ("isfalse", "endisfalse"),
    ("isnull", "endisnull"),
    ("isnotnull", "endisnotnull"),
];

/// Every directive name this precompiler decides about.
const NAMES: [&str; 12] = [
    "istrue",
    "isfalse",
    "isnull",
    "isnotnull",
    "mix",
    "pushonce",
    "routeis",
    "endrouteis",
    "routeisnot",
    "endrouteisnot",
    "haserror",
    "endhaserror",
];

struct Directive<'s> {
    name: &'s str,
    args: Option<Arguments<'s>>,
}

struct Arguments<'s> {
    text: &'s str,
    end: usize,
}

fn rewrite_directive(directive: &Directive<'_>) -> Option<String> {
    let name = directive.name;
    let trimmed = directive.args.map(|args| php_trim(args.text));
    if let Some((_, end)) = INLINE_ECHO.iter().find(|(inline, _)| *inline == name) {
        let mut parts = split_args(trimmed?).into_iter().map(php_trim);
        let value = parts.next()?;
        let echo = parts.next()?;
        return Some(format!("@{name}({value}){{{{ {echo} }}}}@{end}"));
    }
    match name {
        "mix" => {
            let expression = trimmed?;
            (expression.ends_with(".css'") || expression.ends_with(".js'"))
                .then(|| format!("{{{{ mix_tag({expression}) }}}}"))
        }
        "pushonce" => trimmed.and_then(pushonce),
        "routeis" => Some(format!("@if (route_is({}))}", trimmed.unwrap_or_default())),
        "endrouteis" => Some("@endif".to_owned()),
        "routeisnot" => Some(format!("@unless (route_is({}))}", trimmed.unwrap_or_default())),
        "endrouteisnot" => Some("@endunless".to_owned()),
        "haserror" => Some(format!(
            "@if (is_some(error({})))",
            trimmed.unwrap_or_default()
        )),
        "endhaserror" => Some("@endif".to_owned()),
        _ => None,
    }
}

/// Splits `'stack:group'` into oxblade's `@pushonce('stack', 'group')`.
fn pushonce(expression: &str) -> Option<String> {
    let mut parts = split_args(expression);
    if parts.len() != 1 {
        return None;
    }
    let literal = php_trim(parts.pop()?);
    let quote @ (b'\'' | b'"') = *literal.as_bytes().first()? else {
        return None;
    };
    if !literal.as_bytes().ends_with(&[quote]) || literal.len() < 2 {
        return None;
    }
    let inner = &literal[1..literal.len() - 1];
    let (stack, rest) = inner.split_once(':')?;
    // PHP's `list()` keeps the first two segments.
    let group = rest.split(':').next()?;
    let plain = |part: &str| !part.bytes().any(|byte| byte == quote || byte == b'\\');
    (plain(stack) && plain(group)).then(|| format!("@pushonce('{stack}', '{group}')"))
}

/// Finds the next directive this precompiler decides about, at or after `from`.
fn find(source: &str, from: usize) -> Option<(usize, Directive<'_>)> {
    let bytes = source.as_bytes();
    let mut at = from;
    while at < bytes.len() {
        // Blade's `\B@`: an `@` after a letter, digit or underscore is text.
        if bytes[at] != b'@' || (at > 0 && word(bytes[at - 1])) {
            at += 1;
            continue;
        }
        // `@@name` prints `@name`.
        if bytes.get(at + 1) == Some(&b'@') {
            at += 2;
            continue;
        }
        let name_at = at + 1;
        let mut name_end = word_end(bytes, name_at);
        if name_end == name_at {
            at += 1;
            continue;
        }
        if bytes[name_end..].starts_with(b"::") && bytes.get(name_end + 2).is_some_and(|byte| word(*byte)) {
            name_end = word_end(bytes, name_end + 2);
        }
        let name = &source[name_at..name_end];
        if !NAMES.contains(&name) {
            at = name_end;
            continue;
        }
        let args_at = skip_horizontal(bytes, name_end);
        let args = if bytes.get(args_at) == Some(&b'(') {
            match close_paren(bytes, args_at) {
                Some(close) => Some(Arguments {
                    text: &source[args_at + 1..close],
                    end: close + 1,
                }),
                None => {
                    at = args_at + 1;
                    continue;
                }
            }
        } else {
            None
        };
        return Some((at, Directive { name, args }));
    }
    None
}

fn word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

fn word_end(bytes: &[u8], mut at: usize) -> usize {
    while bytes.get(at).is_some_and(|byte| word(*byte)) {
        at += 1;
    }
    at
}

fn skip_horizontal(bytes: &[u8], mut at: usize) -> usize {
    while matches!(bytes.get(at), Some(b' ' | b'\t')) {
        at += 1;
    }
    at
}

/// Returns the index of the `)` that closes the `(` at `open`, skipping nested brackets, quoted
/// text and comments, or `None` when the parenthesis is never closed.
fn close_paren(bytes: &[u8], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    let mut at = open;
    while at < bytes.len() {
        match bytes[at] {
            b'\'' | b'"' => at = quoted_end(bytes, at)?,
            b'/' if bytes.get(at + 1) == Some(&b'/') => at = line_comment_end(bytes, at + 2),
            b'/' if bytes.get(at + 1) == Some(&b'*') => at = block_comment_end(bytes, at + 2)?,
            b'(' | b'[' | b'{' => {
                depth += 1;
                at += 1;
            }
            b')' | b']' | b'}' => {
                depth = depth.checked_sub(1)?;
                at += 1;
                if depth == 0 {
                    return (bytes[at - 1] == b')').then_some(at - 1);
                }
            }
            _ => at += 1,
        }
    }
    None
}

/// Splits arguments at the commas outside brackets, quoted text and comments.
fn split_args(text: &str) -> Vec<&str> {
    let bytes = text.as_bytes();
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut start = 0;
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'\'' | b'"' => match quoted_end(bytes, at) {
                Some(end) => at = end,
                None => break,
            },
            b'/' if bytes.get(at + 1) == Some(&b'/') => at = line_comment_end(bytes, at + 2),
            b'/' if bytes.get(at + 1) == Some(&b'*') => match block_comment_end(bytes, at + 2) {
                Some(end) => at = end,
                None => break,
            },
            b'(' | b'[' | b'{' => {
                depth += 1;
                at += 1;
            }
            b')' | b']' | b'}' => {
                depth = depth.saturating_sub(1);
                at += 1;
            }
            b',' if depth == 0 => {
                parts.push(&text[start..at]);
                at += 1;
                start = at;
            }
            _ => at += 1,
        }
    }
    parts.push(&text[start..]);
    parts
}

/// Returns the position after the quoted text that starts with the quote at `at`.
fn quoted_end(bytes: &[u8], at: usize) -> Option<usize> {
    let quote = bytes[at];
    let mut at = at + 1;
    while at < bytes.len() {
        match bytes[at] {
            b'\\' => at += 2,
            byte if byte == quote => return Some(at + 1),
            _ => at += 1,
        }
    }
    None
}

fn line_comment_end(bytes: &[u8], mut at: usize) -> usize {
    while at < bytes.len() && bytes[at] != b'\n' {
        at += 1;
    }
    at
}

/// Returns the position after the block comment whose `/*` ends at `at`.
fn block_comment_end(bytes: &[u8], mut at: usize) -> Option<usize> {
    while at < bytes.len() {
        if bytes[at..].starts_with(b"*/") {
            return Some(at + 2);
        }
        at += 1;
    }
    None
}

/// PHP's `trim()`: space, tab, newline, carriage return, NUL and vertical tab.
fn php_trim(text: &str) -> &str {
    text.trim_matches([' ', '\t', '\n', '\r', '\0', '\x0b'])
}

#[cfg(test)]
mod tests {
    use super::rewrite;

    fn same(source: &str) {
        assert_eq!(rewrite(source), source);
    }

    #[test]
    fn inline_echo_forms_become_a_block() {
        assert_eq!(
            rewrite("A @istrue($v, 'x')\nB"),
            "A @istrue(v){{ 'x' }}@endistrue\nB"
        );
        assert_eq!(
            rewrite("@isnull( v , name )"),
            "@isnull(v){{ name }}@endisnull"
        );
        assert_eq!(
            rewrite("@isnotnull($v, items.len(), 'ignored')"),
            "@isnotnull(v){{ items.len() }}@endisnotnull"
        );
        assert_eq!(
            rewrite("@isfalse($v, f(1, [2, 3]))"),
            "@isfalse(v){{ f(1, [2, 3]) }}@endisfalse"
        );
        assert_eq!(
            rewrite("@istrue($v, \"a, b\")"),
            "@istrue(v){{ \"a, b\" }}@endistrue"
        );
    }

    #[test]
    fn block_forms_are_left_alone() {
        same("@istrue($v)\n body\n@endistrue");
        same("@isnull($v)");
        same("@isnull()");
        same("@istrue");
    }

    #[test]
    fn mix_tags_become_an_echo_that_keeps_the_newline() {
        assert_eq!(
            rewrite("@mix('/css/app.css')"),
            "{{ mix_tag('/css/app.css') }}"
        );
        assert_eq!(
            rewrite("@mix( '/js/app.js' )\n"),
            "{{ mix_tag('/js/app.js') }}\n"
        );
        same("@mix(\"/css/app.css\")\n");
        same("@mix($path)\n");
    }

    #[test]
    fn pushonce_splits_the_literal() {
        assert_eq!(
            rewrite("@pushonce('js:foobar')"),
            "@pushonce('js', 'foobar')"
        );
        assert_eq!(rewrite("@pushonce(\"a:b:c\")"), "@pushonce('a', 'b')");
        same("@pushonce('a', 'b')");
        same("@pushonce('js')");
        same("@pushonce($name)");
        same("@pushonce('a:b\", 'c')");
    }

    #[test]
    fn request_conditions_become_if_blocks() {
        assert_eq!(rewrite("@routeis('a.*')"), "@if (route_is('a.*'))");
        assert_eq!(rewrite("@endrouteis"), "@endif");
        assert_eq!(rewrite("@routeisnot('a')"), "@unless (route_is('a'))");
        assert_eq!(rewrite("@endrouteisnot"), "@endunless");
        assert_eq!(
            rewrite("@haserror('email')"),
            "@if (is_some(error('email')))"
        );
        assert_eq!(rewrite("@endhaserror"), "@endif");
        assert_eq!(rewrite("@routeis ('a')"), "@if (route_is('a'))");
        assert_eq!(rewrite("@routeis"), "@if (route_is()))");
    }

    #[test]
    fn quoted_and_nested_parentheses_stay_inside_the_arguments() {
        assert_eq!(rewrite("@routeis('a)')"), "@if (route_is('a)))");
        assert_eq!(rewrite("@routeis ('a') "), "@if (route_is('a')) ");
        assert_eq!(
            rewrite("@haserror(f(\"x)\"))"),
            "@if (is_some(error(f(\"x)\"))))"
        );
    }

    #[test]
    fn text_that_blade_leaves_alone_is_left_alone() {
        same("x@istrue($v, 'x')");
        same("user@@routeis('a')");
        same("@ISTRUE($v, 'x')");
        same("@routeis('a"); // unclosed
        same("@routeis ( ('a') ");
        same("mail@example.com @click");
        same("@routeisx('a')");
        same("@unknown @routeis");
    }

    #[test]
    fn a_rewrite_stays_on_its_line() {
        let source = "a\n@routeis('a') b\n@istrue($v, 'x')\nc";
        let rewritten = rewrite(source);
        assert_eq!(
            rewritten.matches('\n').count(),
            source.matches('\n').count()
        );
    }

    #[test]
    fn markers_of_masked_regions_are_untouched() {
        let source = "\0oxblade:0\0@routeis('a')\0oxblade:1\0";
        assert_eq!(
            rewrite(source),
            "\0oxblade:0\0@if (route_is('a'))\0oxblade:1\0"
        );
    }
}
