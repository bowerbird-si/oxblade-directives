//! Compile-time rewrites for the directive forms one oxblade registration can't express.
//!
//! Translated from `appstract/laravel-blade-directives` 1.14.0 (MIT), `src/directives.php`.
//!
//! The PHP package compiles a directive to PHP source, so one name can be a block, an inline echo
//! or a tag depending on its arguments. A precompiler moves those forms to a name that can:
//!
//! | Template | Rewritten to | Because |
//! | --- | --- | --- |
//! | `@istrue($v, 'x')` | `@directives::istrue($v, 'x')` | a template directive expands to the block and the echo |
//! | `@mix('/css/app.css')` | `@directives::mixtag('/css/app.css')` | the tag keeps the newline after it, a URL doesn't |
//! | `@pushonce('js:foobar')` | `@pushonce('js', '__pushonce_js_foobar')` | oxblade's once key needs both the stack and the group |
//! | `@haserror('email')` | `@if (directives::has_error(errors ?? None, form_errors ?? None, ['email']))` | the condition reads the view's error bags |
//!
//! Names under `directives::` belong to this package. A rewrite keeps the arguments as they were
//! written, so a template keeps its lines and diagnostics keep their line numbers. `@endhaserror`
//! drops whatever follows its name, as PHP does: a line break inside its parentheses shifts the
//! lines after it.
//!
//! The scanner follows Blade's rules for finding a directive: an `@` after a letter, digit or
//! underscore is text, `@@name` is an escaped literal, the name is case-sensitive, and its
//! arguments end at the parenthesis that closes the one after the name. Blade then replaces the
//! first occurrence of each directive's spelling after the one it replaced before it, so a
//! spelling that follows a letter can stand in for the directive found later, which stays as
//! text. This scanner picks the same occurrence and escapes the one it found, as the engine does
//! for its own directives. What the engine never treats as a directive is left alone: the
//! expression of an echo, an escaped `@@name(…)`, and the arguments of another directive. An echo
//! or a directive whose parentheses never close doesn't stop the directives after it.

/// The namespace of the directive and helper names this package generates.
pub(crate) const INTERNAL: &str = "directives::";

/// Rewrites every directive form that needs it. Sources without them are returned unchanged.
pub(crate) fn rewrite(source: &str) -> String {
    let (statements, skipped) = scan(source);
    // A change to the source: `at..end` gives way to `text`, or `text` goes in before `at`.
    let mut edits: Vec<(usize, usize, bool, String)> = Vec::new();
    // The skipped range the search has reached: the ranges are in order, and so are the places.
    let mut skipped_at = 0;
    // Where the search for the next directive's spelling starts.
    let mut bound = 0;
    for (found, statement) in statements {
        let spelling = &source[found..statement.end];
        // The directive found is outside every skipped range, so the search ends there at the
        // latest.
        let start = first_occurrence(source, spelling, bound, &skipped, &mut skipped_at).unwrap_or(found);
        bound = start + spelling.len();
        if statement.escaped || statement.unclosed {
            continue;
        }
        let Some(replacement) = rewrite_statement(statement.name, statement.args) else {
            continue;
        };
        // Blade's search can land after a letter, where the engine sees no directive: an empty
        // echo ends the word.
        let moved = start != found;
        let after_letter = moved
            && source[..start]
                .ends_with(|character: char| character.is_ascii_alphanumeric() || character == '_');
        let opener = if after_letter { "{{ '' }}" } else { "" };
        edits.push((start, bound, false, format!("{opener}{replacement}")));
        if moved {
            // A second `@` makes the engine print the directive that was found.
            edits.push((found, found, true, "@".to_owned()));
        }
    }
    if edits.is_empty() {
        return source.to_owned();
    }
    // A replacement comes before what is inserted at the same place.
    edits.sort_by_key(|(at, _, insertion, _)| (*at, *insertion));
    let mut out = String::with_capacity(source.len());
    let mut copied = 0;
    for (at, end, text) in edits.iter().map(|(at, end, _, text)| (*at, *end, text)) {
        // A directive left as text that a later replacement took over is already rewritten.
        if at < copied {
            continue;
        }
        out.push_str(&source[copied..at]);
        out.push_str(text);
        copied = end;
    }
    out.push_str(&source[copied..]);
    out
}

/// The first occurrence of `spelling` at or after `from` that isn't inside an echo's expression
/// or a directive's arguments. `cursor` is the first skipped range that may still hold `from`.
fn first_occurrence(
    source: &str,
    spelling: &str,
    from: usize,
    skipped: &[(usize, usize)],
    cursor: &mut usize,
) -> Option<usize> {
    let mut at = from;
    while let Some(offset) = source[at..].find(spelling) {
        at += offset;
        while skipped.get(*cursor).is_some_and(|&(_, to)| to <= at) {
            *cursor += 1;
        }
        if !skipped.get(*cursor).is_some_and(|&(from, _)| from <= at) {
            return Some(at);
        }
        at += 1;
    }
    None
}

/// The directives whose two-argument form echoes the second argument.
const INLINE_ECHO: [&str; 4] = ["istrue", "isfalse", "isnull", "isnotnull"];

/// Rewrites one directive, when it has a form that needs it.
fn rewrite_statement(name: &str, args: Option<&str>) -> Option<String> {
    let trimmed = args.map(php_trim);
    if INLINE_ECHO.contains(&name) {
        // The template directive splits the arguments as expressions; a comma at the top level
        // is what tells the inline form from the block.
        let args = args?;
        return (top_level_commas(args) > 0).then(|| format!("@{INTERNAL}{name}({args})"));
    }
    match name {
        "mix" => {
            let expression = trimmed?;
            if expression.ends_with(".css'") || expression.ends_with(".js'") {
                Some(format!("@{INTERNAL}mixtag({})", args?))
            } else {
                None
            }
        }
        "pushonce" => trimmed.and_then(pushonce),
        "haserror" => has_error(args),
        // PHP drops whatever follows the name; a masked region's marker stays, though.
        "endhaserror" => args
            .is_none_or(|args| !args.contains('\0'))
            .then(|| "@endif".to_owned()),
        _ => None,
    }
}

/// The view's error bags as the rewritten condition reads them: Laravel for Rust shares the
/// default bag's fields under `errors` and every bag under `form_errors`; each is missing when
/// nothing was shared.
const ERRORS: &str = "errors ?? None";
const BAGS: &str = "form_errors ?? None";

/// The helper that is `@haserror`'s condition.
pub(crate) const HAS_ERROR: &str = "directives::has_error";

/// PHP's `@haserror`: `isset($errors) && $errors->has(…)` with the whole expression as the
/// arguments of `has()`. Without an expression PHP calls `has()` with no field, which fails.
fn has_error(args: Option<&str>) -> Option<String> {
    let Some(args) = args.filter(|args| !php_trim(args).is_empty()) else {
        return Some(format!("@if ({HAS_ERROR}({ERRORS}, {BAGS}, None))"));
    };
    // Joined again with their commas, the parts are the expression as it was written.
    let fields = split_top_level(args)?.join(",");
    Some(format!("@if ({HAS_ERROR}({ERRORS}, {BAGS}, [{fields}]))"))
}

/// Rewrites PHP's `@pushonce('stack:group')` as oxblade's `@pushonce('stack', 'key')`.
///
/// PHP keys the group on the stack and the group name together, reading `-` as `_`; oxblade keys
/// on its second argument alone. The key carries both parts, so `js:shared` and `css:shared` are
/// two groups, as in PHP.
fn pushonce(expression: &str) -> Option<String> {
    if top_level_commas(expression) != 0 {
        return None;
    }
    let quote @ (b'\'' | b'"') = *expression.as_bytes().first()? else {
        return None;
    };
    if !expression.as_bytes().ends_with(&[quote]) || expression.len() < 2 {
        return None;
    }
    let inner = &expression[1..expression.len() - 1];
    let (stack, rest) = inner.split_once(':')?;
    // PHP's `list()` keeps the first two segments.
    let group = rest.split(':').next()?;
    let key = format!(
        "__pushonce_{}_{}",
        stack.replace('-', "_"),
        group.replace('-', "_")
    );
    // A part with a quote, a backslash or a NUL byte, as a masked region's marker has, can't go
    // into the rewritten directive: it is left to the engine. Nor can a stack name with a line
    // break, which the key would repeat: the template must keep its lines.
    let plain = |part: &str| !part.bytes().any(|byte| b"'\"\\\0".contains(&byte));
    let unwrapped = !stack.contains(['\n', '\r']);
    (plain(stack) && plain(&key) && plain(rest) && unwrapped)
        .then(|| format!("@pushonce('{stack}', '{key}')"))
}

/// One `@name`, `@name (args)` or `@@name (args)` as Blade's statement pass finds it.
struct Statement<'s> {
    /// The name after its `@`.
    name: &'s str,
    /// Whether a second `@` escapes it: `@@name` prints `@name` and is never rewritten.
    escaped: bool,
    /// What stands between the parentheses, when there are any.
    args: Option<&'s str>,
    /// The position after the arguments, or after the name without any: the blanks that follow
    /// a directive stay in the template.
    end: usize,
    /// Whether the parenthesis after the name never closes: Blade gives the directive no
    /// arguments, and it is never rewritten.
    unclosed: bool,
}

/// Every directive of a template with the position of its `@`.
type Statements<'s> = Vec<(usize, Statement<'s>)>;

/// Where the engine looks for no directive: each echo's expression and each directive's
/// arguments.
type Skipped = Vec<(usize, usize)>;

/// Finds every directive in `source`, with the position of its `@`, and the places where the
/// engine looks for none: the expression of a closed echo and the closed arguments of a
/// directive.
fn scan(source: &str) -> (Statements<'_>, Skipped) {
    let bytes = source.as_bytes();
    let mut statements = Vec::new();
    let mut skipped = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'{' {
            if let Some((open, close)) = echo_delimiters(&bytes[at..]) {
                // An echo whose expression never closes is text, as Blade leaves it.
                if let Some(end) = scan_expression(bytes, at + open, close) {
                    let end = end + close.len();
                    skipped.push((at, end));
                    at = end;
                    continue;
                }
                at += open;
                continue;
            }
            at += 1;
            continue;
        }
        if bytes[at] != b'@' || (at > 0 && word(bytes[at - 1])) {
            at += 1;
            continue;
        }
        let escaped = bytes.get(at + 1) == Some(&b'@');
        let name_at = at + 1 + usize::from(escaped);
        let name_end = name_end(bytes, name_at);
        if name_end == name_at {
            at += 1;
            continue;
        }
        let args_at = skip_horizontal(bytes, name_end);
        let mut unclosed = false;
        let (args, end) = if bytes.get(args_at) == Some(&b'(') {
            match scan_expression(bytes, args_at + 1, b")") {
                Some(close) => {
                    skipped.push((args_at, close + 1));
                    (Some(&source[args_at + 1..close]), close + 1)
                }
                // The engine reports a directive whose arguments never close.
                None => {
                    unclosed = true;
                    (None, args_at)
                }
            }
        } else {
            (None, name_end)
        };
        statements.push((
            at,
            Statement {
                name: &source[name_at..name_end],
                escaped,
                args,
                end,
                unclosed,
            },
        ));
        at = end;
    }
    (statements, skipped)
}

/// The delimiter lengths of the echo that starts at `at`: `(opening, closing)`.
fn echo_delimiters(bytes: &[u8]) -> Option<(usize, &'static [u8])> {
    if bytes.starts_with(b"{{{") {
        Some((3, b"}}}"))
    } else if bytes.starts_with(b"{{") {
        Some((2, b"}}"))
    } else if bytes.starts_with(b"{!!") {
        Some((3, b"!!}"))
    } else {
        None
    }
}

/// The position of `close` that ends the expression starting at `at`, or `None` when a quote, a
/// comment or a bracket in the expression is never closed.
///
/// Mirrors the engine's own scan: quoted text and comments are skipped, and brackets and braces
/// inside the expression are balanced.
fn scan_expression(bytes: &[u8], mut at: usize, close: &[u8]) -> Option<usize> {
    let mut delimiters = Vec::new();
    while let Some(&next) = bytes.get(at) {
        if delimiters.is_empty() && bytes[at..].starts_with(close) {
            return Some(at);
        }
        match next {
            b'\'' | b'"' => at = quoted_end(bytes, at)?,
            b'/' if bytes.get(at + 1) == Some(&b'/') => at = line_comment_end(bytes, at + 2),
            b'/' if bytes.get(at + 1) == Some(&b'*') => at = block_comment_end(bytes, at + 2)?,
            b'(' => {
                delimiters.push(b')');
                at += 1;
            }
            b'[' => {
                delimiters.push(b']');
                at += 1;
            }
            b'{' => {
                delimiters.push(b'}');
                at += 1;
            }
            _ if delimiters.last() == Some(&next) => {
                delimiters.pop();
                at += 1;
            }
            _ => at += 1,
        }
    }
    None
}

/// Counts the commas outside brackets, quoted text and comments.
fn top_level_commas(text: &str) -> usize {
    split_top_level(text).map_or(0, |parts| parts.len() - 1)
}

/// Splits arguments at the commas outside brackets, quoted text and comments, or returns `None`
/// when a quote or a comment in them is never closed.
fn split_top_level(text: &str) -> Option<Vec<&str>> {
    let bytes = text.as_bytes();
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut start = 0;
    let mut at = 0;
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
    Some(parts)
}

fn word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// The position after the directive name that starts at `at`: an optional `@`, word characters,
/// then optionally `::` and more word characters.
fn name_end(bytes: &[u8], at: usize) -> usize {
    let mut end = word_end(bytes, at);
    if bytes[end..].starts_with(b"::") && bytes.get(end + 2).is_some_and(|byte| word(*byte)) {
        end = word_end(bytes, end + 2);
    }
    end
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

/// Returns the position after the quoted text that starts with the quote at `at`, or `None` when
/// the quote is never closed.
fn quoted_end(bytes: &[u8], at: usize) -> Option<usize> {
    let quote = bytes[at];
    let mut at = at + 1;
    while let Some(&next) = bytes.get(at) {
        match next {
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

/// Returns the position after the block comment whose `/*` ends at `at`, or `None` when the
/// comment is never closed.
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

    /// What `@haserror('email')` becomes.
    const IF_EMAIL: &str = "@if (directives::has_error(errors ?? None, form_errors ?? None, ['email']))";
    /// What `@haserror` without an expression becomes.
    const IF_ANY: &str = "@if (directives::has_error(errors ?? None, form_errors ?? None, None))";

    fn same(source: &str) {
        assert_eq!(rewrite(source), source);
    }

    #[test]
    fn the_inline_echo_form_takes_the_package_s_name() {
        assert_eq!(
            rewrite("A @istrue($v, 'x')\nB"),
            "A @directives::istrue($v, 'x')\nB"
        );
        assert_eq!(rewrite("@isnull( v , name )"), "@directives::isnull( v , name )");
        assert_eq!(
            rewrite("@isnotnull($v, items.len(), 'ignored')"),
            "@directives::isnotnull($v, items.len(), 'ignored')"
        );
        assert_eq!(
            rewrite("@isfalse($v, f(1, [2, 3]))"),
            "@directives::isfalse($v, f(1, [2, 3]))"
        );
        assert_eq!(
            rewrite("@istrue($v, \"a, b\")"),
            "@directives::istrue($v, \"a, b\")"
        );
        // Blanks before the parentheses aren't part of the rewritten directive.
        assert_eq!(rewrite("@istrue ($v, 'x')"), "@directives::istrue($v, 'x')");
    }

    #[test]
    fn block_forms_are_left_alone() {
        same("@istrue($v)\n body\n@endistrue");
        same("@isnull($v)");
        same("@isnull()");
        same("@istrue");
        same("@istrue(f(1, 2))");
        same("@istrue({'a': 1, 'b': 2})");
    }

    #[test]
    fn mix_tags_take_the_package_s_name() {
        assert_eq!(
            rewrite("@mix('/css/app.css')"),
            "@directives::mixtag('/css/app.css')"
        );
        // The arguments stay as written, so positions don't move.
        assert_eq!(
            rewrite("@mix( '/js/app.js' )\n"),
            "@directives::mixtag( '/js/app.js' )\n"
        );
        same("@mix(\"/css/app.css\")\n");
        same("@mix($path)\n");
        same("@mix('/js/app.js', 'admin')\n");
    }

    #[test]
    fn pushonce_gets_a_key_with_the_stack_and_the_group() {
        assert_eq!(
            rewrite("@pushonce('js:foobar')"),
            "@pushonce('js', '__pushonce_js_foobar')"
        );
        assert_eq!(
            rewrite("@pushonce(\"a:b:c\")"),
            "@pushonce('a', '__pushonce_a_b')"
        );
        assert_eq!(
            rewrite("@pushonce( 'a-b:c' )"),
            "@pushonce('a-b', '__pushonce_a_b_c')"
        );
        same("@pushonce('a', 'b')");
        same("@pushonce('js')");
        same("@pushonce($name)");
        same("@pushonce('a:b\", 'c')");
        same("@pushonce(\"a'b:c\")");
        // The engine's marker of a masked region, a NUL byte in the argument, is never dropped.
        same("@pushonce('\0oxblade:0\0:chart')");
        same("@pushonce('js:char\0t')");
        // The key repeats the stack name, so one with a line break is left to the engine too.
        same("@pushonce('a\nb:chart')");
    }

    #[test]
    fn haserror_passes_its_fields_to_the_error_bag_condition() {
        assert_eq!(rewrite("@haserror('email')"), IF_EMAIL);
        // Every field of the expression is an argument of PHP's `has()`.
        assert_eq!(
            rewrite("@haserror( 'email' , 'name' )"),
            "@if (directives::has_error(errors ?? None, form_errors ?? None, [ 'email' , 'name' ]))"
        );
        assert_eq!(
            rewrite("@haserror(field)"),
            "@if (directives::has_error(errors ?? None, form_errors ?? None, [field]))"
        );
        assert_eq!(rewrite("@endhaserror"), "@endif");
        // The expression stays as written, here with PHP's `null`.
        assert_eq!(
            rewrite("@haserror ( null ) x"),
            "@if (directives::has_error(errors ?? None, form_errors ?? None, [ null ])) x"
        );
        // Without an expression PHP's `has()` gets no field and fails.
        assert_eq!(rewrite("@haserror"), IF_ANY);
        assert_eq!(rewrite("@haserror() y"), format!("{IF_ANY} y"));
        assert_eq!(
            rewrite("@haserror(\n  'email'\n)\nB"),
            "@if (directives::has_error(errors ?? None, form_errors ?? None, [\n  'email'\n]))\nB"
        );
        assert_eq!(
            rewrite("@haserror(f('a,b'))"),
            "@if (directives::has_error(errors ?? None, form_errors ?? None, [f('a,b')]))"
        );
        assert_eq!(
            rewrite("@haserror('a)b')"),
            "@if (directives::has_error(errors ?? None, form_errors ?? None, ['a)b']))"
        );
        // A directive whose arguments never close is left to the engine; the ones after it are not.
        assert_eq!(
            rewrite("@haserror('email y @endhaserror"),
            "@haserror('email y @endif"
        );
    }

    #[test]
    fn text_that_blade_leaves_alone_is_left_alone() {
        same("x@istrue($v, 'x')");
        same("@ISTRUE($v, 'x')");
        same("@HASERROR('email')");
        same("@haserror('email'"); // unclosed
        same("@haserror ( ('email') "); // unclosed
        same("mail@example.com @click");
        same("@haserrorx('email')");
        same("@directives::istrue($v, 'x')");
        // An escaped directive and its arguments are text.
        same("@@haserror('email')");
        same("@@istrue(a, b)");
        same("@@haserror(\"@istrue(a, b)\")");
        // Blade's `\B@`: the first `@` of `user@@haserror` follows a letter, the second is the directive.
        assert_eq!(rewrite("user@@haserror('email')"), format!("user@{IF_EMAIL}"));
    }

    #[test]
    fn blade_replaces_the_first_spelling_after_its_last_replacement() {
        // A spelling that follows a letter isn't a directive, but the one found later is
        // replaced where that spelling first appears, and what was found stays as text.
        assert_eq!(
            rewrite("x@haserror('email') @haserror('email') y @endhaserror"),
            format!("x{{{{ '' }}}}{IF_EMAIL} @@haserror('email') y @endif")
        );
        // The search starts after the directive Blade replaced before it.
        assert_eq!(
            rewrite("x@haserror('a') @if (true) q @endif @haserror('a') y @endhaserror"),
            "x@haserror('a') @if (true) q @endif @if (directives::has_error(errors ?? None, form_errors ?? None, ['a'])) y @endif"
        );
        assert_eq!(
            rewrite("@mix('/a.css') x@mix('/a.css') @mix('/a.css')"),
            "@directives::mixtag('/a.css') x{{ '' }}@directives::mixtag('/a.css') @@mix('/a.css')"
        );
        assert_eq!(
            rewrite("@if (true) @endif x@istrue(v, 'x') @istrue(v, 'x')"),
            "@if (true) @endif x{{ '' }}@directives::istrue(v, 'x') @@istrue(v, 'x')"
        );
        assert_eq!(
            rewrite("x@endhaserror @endhaserror"),
            "x{{ '' }}@endif @@endhaserror"
        );
        // Each directive found takes the next occurrence that no replacement has taken.
        let if_a = "@if (directives::has_error(errors ?? None, form_errors ?? None, ['a']))";
        assert_eq!(
            rewrite("x@haserror('a') @haserror('a') @haserror('a')"),
            format!("x{{{{ '' }}}}{if_a} {if_a} @@haserror('a')")
        );
        // A spelling that differs in its blanks is another spelling.
        assert_eq!(
            rewrite("x@haserror ('a') @haserror('a') y @endhaserror"),
            "x@haserror ('a') @if (directives::has_error(errors ?? None, form_errors ?? None, ['a'])) y @endif"
        );
    }

    #[test]
    fn a_spelling_inside_an_echo_or_a_directive_s_arguments_is_never_taken() {
        assert_eq!(
            rewrite("{{ \"@haserror('a')\" }} @haserror('a') y @endhaserror"),
            "{{ \"@haserror('a')\" }} @if (directives::has_error(errors ?? None, form_errors ?? None, ['a'])) y @endif"
        );
        assert_eq!(
            rewrite("@if (\"@haserror('a')\") @endif @haserror('a') y @endhaserror"),
            "@if (\"@haserror('a')\") @endif @if (directives::has_error(errors ?? None, form_errors ?? None, ['a'])) y @endif"
        );
    }

    #[test]
    fn a_rewrite_keeps_its_neighbours_and_its_line() {
        assert_eq!(
            rewrite("@istrue($v, 'x')tail\n@endistrue"),
            "@directives::istrue($v, 'x')tail\n@endistrue"
        );
        assert_eq!(
            rewrite("@istrue($v, 'x') (note)"),
            "@directives::istrue($v, 'x') (note)"
        );
        let source = "a\r\n@haserror('email') b\r\n@istrue($v, 'x')\r\nc";
        assert_eq!(
            rewrite(source),
            "a\r\n@if (directives::has_error(errors ?? None, form_errors ?? None, ['email'])) b\r\n@directives::istrue($v, 'x')\r\nc"
        );
    }

    #[test]
    fn arguments_keep_their_bytes_so_lines_stay_where_they_were() {
        let source = "@istrue($v,\n  'x')\nB";
        let rewritten = rewrite(source);
        assert_eq!(rewritten, "@directives::istrue($v,\n  'x')\nB");
        assert_eq!(source.matches('\n').count(), rewritten.matches('\n').count());
        assert_eq!(
            rewrite("@mix( '/js/app.js'\n)\nB"),
            "@directives::mixtag( '/js/app.js'\n)\nB"
        );
        assert_eq!(
            rewrite("@haserror(\n 'email'\n)\n@endhaserror"),
            "@if (directives::has_error(errors ?? None, form_errors ?? None, [\n 'email'\n]))\n@endif"
        );
    }

    #[test]
    fn echoes_and_other_directives_are_not_touched() {
        // The engine reads an echo's expression as one token.
        same("{{ \"@haserror('email')\" }}");
        same("{{ '@istrue(a, b)' }}");
        same("{!! \"@haserror('email')\" !!}");
        same("@{{ \"@haserror('email')\" }}");
        same("{{{ \"@haserror('email')\" }}}");
        // Another directive owns its arguments.
        same("@include('partial', ['note' => \"@haserror('email')\"])");
        same("@if ($x == \"@haserror('email')\") y @endif");
        same("@custom(\"@haserror('email')\")");
        same("@include ('partial', [\"@istrue(a, b)\"])");
        same("@custom(\"a @istrue(a, b) b\")");
        // A directive that follows any of them is still found.
        assert_eq!(
            rewrite("{{ \"@haserror('email')\" }} @istrue(v, 'x')"),
            "{{ \"@haserror('email')\" }} @directives::istrue(v, 'x')"
        );
        assert_eq!(
            rewrite("@include('p', ['a' => \"@istrue(a, b)\"])@haserror('email')"),
            format!("@include('p', ['a' => \"@istrue(a, b)\"]){IF_EMAIL}")
        );
    }

    #[test]
    fn an_unclosed_echo_or_directive_does_not_stop_the_rewrites_after_it() {
        assert_eq!(
            rewrite("{{ \"@haserror('email')\" }}\n@istrue(v, 'x')"),
            "{{ \"@haserror('email')\" }}\n@directives::istrue(v, 'x')"
        );
        // Blade gives a directive whose arguments never close no arguments, and goes on.
        assert_eq!(
            rewrite("@istrue(v, 'yes')A @unknown("),
            "@directives::istrue(v, 'yes')A @unknown("
        );
        assert_eq!(
            rewrite("{{ \"unclosed\n@istrue(a, b)"),
            "{{ \"unclosed\n@directives::istrue(a, b)"
        );
        // Such a directive itself is left to the engine, whatever its name.
        same("@haserror('email\n@istrue(a)");
    }

    #[test]
    fn markers_of_masked_regions_are_untouched() {
        let source = "\0oxblade:0\0@istrue(a, b)\0oxblade:1\0";
        assert_eq!(
            rewrite(source),
            "\0oxblade:0\0@directives::istrue(a, b)\0oxblade:1\0"
        );
        // What a rewrite would drop is left alone.
        same("@endhaserror(\0oxblade:0\0)");
        assert_eq!(
            rewrite("@haserror(\0oxblade:0\0)"),
            "@if (directives::has_error(errors ?? None, form_errors ?? None, [\0oxblade:0\0]))"
        );
    }

    #[test]
    fn many_directives_take_time_in_proportion_to_their_number() {
        let source = "@istrue(v, 'x')".repeat(4_000);
        let started = std::time::Instant::now();
        let rewritten = rewrite(&source);
        assert!(rewritten.starts_with("@directives::istrue(v, 'x')"));
        // Quadratic work would take seconds here; this takes a few milliseconds.
        assert!(
            started.elapsed() < std::time::Duration::from_millis(500),
            "{:?} for {} directives",
            started.elapsed(),
            4_000
        );
    }
}
