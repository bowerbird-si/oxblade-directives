# 0002: `@haserror` is an `@if` on the view's error bag

- **Status:** accepted
- **Date:** 2026-12-09

## Context

The PHP package compiles `@haserror(…)` to `isset($errors) && $errors->has(…)`, which gives Laravel
13.45's `MessageBag::has()` the whole expression as its arguments:

- a bag without messages has nothing, whatever the key;
- `has(null)` asks whether any field has a message;
- otherwise every key needs a first message that isn't the empty string, so `has('email', 'name')`
  needs both and a first key that is an array stands for its items;
- a key with `*` names the first field that `Str::is()` matches, and a field without messages that
  a wildcard matches counts as `null`, which isn't `''`;
- `has()` with no argument is an `ArgumentCountError`.

oxblade's own `errors` object answers `has()` with the older rule "the field has messages", takes
one key and knows no wildcards, so it can't stand in.

The first release rewrote the directive to `@if (error(field).unwrap_or('').len() > 0)`, which read
the first message through the adapter's `error()` helper: it worked only in a Laravel for Rust
application, took `has('a', 'b')` as "both" by accident of joining with `&&`, and could not ask for
"any error".

`@haserror` is an `if` in PHP, so `@else` must work inside it. A lazy block directive can read the
request's error bag, but it can't take an `@else`.

## Decision

1. The precompiler rewrites `@haserror(…)` to `@if (directives::has_error(errors ?? None,
   form_errors ?? None, [keys]))` and `@endhaserror` to `@endif`. The keys are the expression's
   top-level parts, as written.
2. `src/errors.rs` implements `MessageBag::has()` and `first()` and reads the default bag from
   whichever the view has:
   - `form_errors.default`, the bags Laravel for Rust shares by name;
   - else the fields under `errors`, when a view shares them as data;
   - else the engine's `errors` object, through its `first()`, `any()` and `all()` methods.
3. Without an expression the helper gets `None` for the keys and fails with `@haserror needs a
   field`, as PHP's `has()` fails without an argument.
4. The bag is read through at most 10,000 fields.

## Consequences

- `@haserror` works in a Laravel for Rust application, in a standalone environment whose
  `RequestContext` carries errors, and in a view that shares `errors` as data. `@else` works.
- With the engine's object a field name with `*` matches nothing, because the object doesn't list
  its fields. The threat model notes it; a Laravel for Rust application always has `form_errors`.
- The conformance harness shares `form_errors` next to `errors`, as the framework's provider does.
- oxblade's `errors.has()` and `@error` follow the older rule; that is the engine's to decide and
  is reported as bowerbird-si/oxblade#173.
