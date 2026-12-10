#![no_main]

use libfuzzer_sys::fuzz_target;

/// What this package writes in place of a directive, at the start of the rewritten source.
const REWRITES: [&str; 8] = [
    "@directives::istrue(",
    "@directives::isfalse(",
    "@directives::isnull(",
    "@directives::isnotnull(",
    "@directives::mixtag(",
    "@pushonce('",
    "@if (directives::has_error(",
    "@endif",
];

fuzz_target!(|source: &str| {
    let rewritten = oxblade_directives::__private::precompile(source);
    // The engine masks protected regions behind `\0oxblade:N\0`: a rewrite never removes one.
    assert!(
        rewritten.matches("\0oxblade:").count() >= source.matches("\0oxblade:").count(),
        "{source:?} became {rewritten:?}"
    );
    // A rewrite keeps the template's lines and never adds one. `@pushonce` drops the blanks and
    // NUL bytes around its argument, as PHP's `trim()` does; `@haserror` drops them when nothing
    // else is left; and `@endhaserror` drops whatever follows its name, as PHP's does.
    assert!(
        rewritten.matches('\n').count() <= source.matches('\n').count(),
        "{source:?} became {rewritten:?}"
    );
    if !source.contains("@pushonce")
        && !source.contains("@haserror")
        && !source.contains("@endhaserror")
    {
        assert_eq!(
            rewritten.matches('\n').count(),
            source.matches('\n').count(),
            "{source:?} became {rewritten:?}"
        );
    }
    // Text without a directive is returned as it is.
    if !source.contains('@') {
        assert_eq!(rewritten, source);
    }
    // A source that is one directive is rewritten into one of the package's forms, with its
    // arguments as they were written, or left alone.
    let Some((name, args)) = single_directive(source) else {
        return;
    };
    if rewritten == source {
        return;
    }
    assert!(
        REWRITES.iter().any(|form| rewritten.starts_with(form)),
        "{source:?} became {rewritten:?}"
    );
    // `@pushonce` splits its argument in two, `@haserror` whose expression is blanks only takes
    // its no-expression form, as PHP's `trim()` leaves nothing, and `@endhaserror` drops its
    // expression, as PHP's does.
    let blanks = [' ', '\t', '\n', '\r', '\0', '\x0b'];
    if let Some(args) = args
        && name != "pushonce"
        && name != "endhaserror"
        && (name != "haserror" || !args.trim_matches(blanks).is_empty())
    {
        assert!(rewritten.contains(args), "{source:?} became {rewritten:?}");
    }
});

/// The name and the text between the parentheses of a source that is one directive and nothing
/// else: `@name`, `@name(args)` or `@name (args)`, with an expression that has no brackets,
/// quotes or directives of its own.
fn single_directive(source: &str) -> Option<(&str, Option<&str>)> {
    let rest = source.strip_prefix('@')?;
    if rest.starts_with('@') {
        return None;
    }
    let name_end = rest
        .find(|character: char| !(character.is_ascii_alphanumeric() || character == '_'))
        .unwrap_or(rest.len());
    let (name, after) = rest.split_at(name_end);
    if name.is_empty() {
        return None;
    }
    let after = after.trim_start_matches([' ', '\t']);
    if after.is_empty() {
        return Some((name, None));
    }
    let args = after.strip_prefix('(')?.strip_suffix(')')?;
    (!args.is_empty() && !args.contains(['(', ')', '\'', '"', '\\', '@'])).then_some((name, Some(args)))
}
