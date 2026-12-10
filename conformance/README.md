# Conformance

PHP is the oracle. The pinned PHP project in `php/` boots Laravel with appstract/laravel-blade-directives
and renders every case in `cases/`; `fixtures/` holds what PHP printed. The Rust tests render each
case's Rust template the same way and compare.

```text
conformance/
├── cases/       inputs: one case per scenario, each with a stable id
├── php/         the Composer project that pins appstract/laravel-blade-directives 1.14.0 and Laravel
├── fixtures/    PHP's output, generated and committed, with provenance
└── generate.sh  the regeneration command named in parity.toml
```

## A case

`cases/<group>.json` holds a group's cases. Each case has:

| Field | What |
| --- | --- |
| `id` | Stable name, `directive-what-it-checks` |
| `php` | The template PHP renders, with PHP expressions |
| `rust` | The same template for oxblade, with Rust expressions; absent when the port has no counterpart |
| `data` | The view's data |
| `errors` | Messages per field for the default error bag |
| `route`, `route_name` | Render through a route of the HTTP kernel, with this name (the usual one is `webshop.checkout`); `unnamed: true` for a route without one |
| `public` | The public directory for `@mix` and `@inline`: `manifest`, `manifests` (a manifest per directory, because Laravel caches each by its path), `hot`, `mix_url`, `mix_hot_proxy_url`, `app_debug` |
| `debug` | `true` for `@dump` and `@dd`, which run in a child process |
| `rust_out` | The port's output, when it differs from PHP's on purpose |
| `rust_error` | Part of the error the port fails with, when PHP renders or fails differently |
| `php_error` | The class of the exception PHP threw, when the port fails too: both must fail alike |
| `difference` | The difference from the README's "Differences from PHP" that explains the two fields above |

A fixture entry is `html` (the exact output), `error` (the class of the exception PHP threw) or, for a
debug case, `stdout` and `exit` (what the child process printed and how it ended).

A case without `rust_out` and `rust_error` must render exactly what PHP rendered. A case with either
behaves as it says and names a difference; `tests/conformance.rs` fails when the README doesn't
document that difference, when a `rust_out` case matches PHP after all, and when a case says both.
Where PHP fails and the port fails too, `rust_error` says part of the port's error and `php_error`
the class of PHP's exception: the test fails when the fixture holds another class, and when a case
with `rust_error` over a failed PHP run names none. A case without `rust` is rendered nowhere, so
the test lists each with its reason.

A row of `parity.toml` is covered when the port renders what PHP renders for the inputs the PHP
package documents. Where the port goes beyond them (arguments are evaluated, missing bindings fail,
`@repeat` nests), the cases say so with `rust_out` and a difference, and the README lists it.

## The oracle

`php/generate.php` boots Laravel once with the package's service provider. Cases without a route
render through `Blade::render`; a case with a route registers it and sends a request through the HTTP
kernel, so `Route::currentRouteName()` is set. `@dd` ends the PHP process, so a debug case runs in a
child process whose output and exit code the fixture records.

Two things about the process shape the cases. Laravel's `Mix` class caches the manifest for the life
of the process, so the case without a manifest (`mix-missing-manifest`) must come before every other
`@mix` case; `hot` is looked up on every call, so later cases can set it. PHP's `@pushonce` keeps its
keys on the view factory for the life of the process too, where a web request starts with a fresh
one: every `@pushonce` case uses its own group name.

`php/public/` holds the files the cases read: `js/app.js`, `css/app.css`, `views/head.html`,
`readme.txt` and the default `mix-manifest.json`. The generator writes and removes the manifest and
the `hot` file as each case needs them and restores the defaults afterwards.

## Regenerate and check

```sh
scripts/kit parity regenerate
scripts/kit parity check     # fails if the committed fixtures differ from what PHP generates
```

Both run in the image `parity.toml` pins. A PHP installed on the host is fine while writing a case;
its fixtures are not committed. Never edit a fixture by hand. The php-parity skill describes cases,
diffs and differences from PHP.
