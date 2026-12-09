# 0001: Route patterns follow PHP's `fnmatch()`

- **Status:** accepted
- **Date:** 2026-12-09

## Context

The PHP package compiles `@routeis($pattern)` to `fnmatch($pattern, Route::currentRouteName())`.
The first release of the port accepted `*` as the only wildcard, because oxblade 0.3.5 gave a package
the current route through the adapter's `route_is()` helper alone, which knows `*` only
(bowerbird-si/oxblade#120). oxblade-laravel 0.5.1 publishes `current_route_alias()`, which returns
the exact alias a render uses.

PHP's `fnmatch()` is the C library's: `*` matches any text, `/` included; `?` one character; `[…]`
a set with ranges, character classes and a `!` or `^` that negates it; `\` makes the next character
literal. An unclosed `[` is a literal `[`, a trailing `\` matches nothing, and an unknown character
class makes the whole match fail.

## Decision

1. `@routeis` and `@routeisnot` are conditions backed by helpers that read
   `oxblade_laravel::current_route_alias()` and match it with a port of `fnmatch()` (`src/fnmatch.rs`).
2. The matcher is iterative: each `*` remembers where it stands and takes one more character of text
   when the rest of the pattern fails after it. A pattern with many wildcards stays linear.
3. Text is matched by Unicode character, as the C library does in a UTF-8 locale. Route aliases are
   ASCII in practice; the conformance cases cover ASCII patterns only.
4. Without the `laravel` feature no route is published, so the alias is empty: `*` matches and
   nothing else does, which is also what PHP gives a route without a name.

## Consequences

- `parity.toml` lists `directive.routeis` and `directive.routeisnot` as covered: 45 route cases
  compare the port with PHP, `?`, sets, ranges, classes and an unclosed bracket included.
- The `route-patterns` difference is gone from the README.
- `routeis(pattern)` and `routeisnot(pattern)` are functions in templates as a side effect of how
  oxblade registers conditions; the docs list them.
