# Design: port appstract/laravel-blade-directives 1.14.0 to oxblade

Status: built as described, 6 December 2026. Linear: GIN-3473. Upstream commit
`22a9986e13d73951b0c64295a9bbc19d5aac443f` (MIT). The plan had a read-only review from Codex
`gpt-6.2-sol` (xhigh); its findings are folded in and marked **review** below.

Changed after the release audit, 9 December 2026; the decisions in `decisions/` say how and why:
`@routeis` patterns follow PHP's `fnmatch()`, `@haserror` is an `@if` on the view's error bag, the
precompiler replaces directives in Blade's order, and `@inline` and `@mix` read inside the public
directory only. This page keeps the plan as it was; `parity.toml`, the README and
`threat-model.md` describe what is built.

## 1. What the PHP package is

One service provider (`BladeDirectivesServiceProvider::boot`) registers 46 directive names through
`Blade::directive`. Each is a function from the raw argument text to PHP source. Two helpers build
that source: `Parser::multipleArgs` splits the argument text on **every** comma and `Parser::stripQuotes`
removes every quote character. Most run at compile time on the literal source text.

### Abilities (the coverage matrix, 31 rows in `parity.toml`)

| # | Ability | Registered names |
| --- | --- | --- |
| 1 | `@istrue` block | `istrue`, `endistrue` |
| 2 | `@istrue` inline echo (`@istrue($v, 'x')`) | `istrue` |
| 3 | `@istrue`/`@isfalse`/`@isnull`/`@isnotnull` blocks and inline echoes | 8 names |
| 9 | `@mix` tags (`.css'` / `.js'` literal) and bare URL | `mix` |
| 10 | `@style` link and block | `style`, `endstyle` |
| 11 | `@script` source and block | `script`, `endscript` |
| 12 | `@window` | `window` |
| 13 | `@inline` | `inline` |
| 14–15 | `@routeis`, `@routeisnot` | `routeis`, `endrouteis`, `routeisnot`, `endrouteisnot` |
| 16 | `@instanceof` | `instanceof`, `endinstanceof` |
| 17 | `@typeof` | `typeof`, `endtypeof` |
| 18–19 | `@dump`, `@dd` | `dump`, `dd` |
| 20 | `@pushonce` | `pushonce`, `endpushonce` |
| 21 | `@repeat` | `repeat`, `endrepeat` |
| 22 | `@dataAttributes` (the README says `@data`) | `dataAttributes` |
| 23–26 | `@fa`, `@fad`, `@fas`, `@far`, `@fal`, `@fab`; `@mdi`; `@glyph`; `@bi` | 9 names |
| 27 | `@haserror` | `haserror`, `endhaserror` |
| 28–30 | `@count`; `@nl2br`; `@kebab`, `@snake`, `@camel` | 5 names |
| 31 | Service provider registration | `BladeDirectivesServiceProvider` |

## 2. Design

One crate, `oxblade-directives`, on `oxblade` and `serde_json`: the registrations for any oxblade
`EnvironmentBuilder` are always there. The optional feature `laravel` adds the service provider,
which reads the public directory and `app.debug` from the application.

```rust
pub fn register<L: Loader>(blade: EnvironmentBuilder<L>) -> Result<EnvironmentBuilder<L>>;
pub fn register_with<L: Loader>(blade: EnvironmentBuilder<L>, assets: &Assets) -> Result<EnvironmentBuilder<L>>;
pub struct Assets { /* public_dir, debug, mix_url, mix_hot_proxy_url */ }
pub struct BladeDirectivesServiceProvider;
```

### 2.1 Mechanism per directive

oxblade's newline rule W2 decides the mechanism: a directive whose PHP output ends in a PHP tag drops
the newline after it; one that ends in HTML keeps it.

| Directive | oxblade mechanism | Why |
| --- | --- | --- |
| `istrue`, `isfalse`, `isnull`, `isnotnull`, `typeof` | `helper_with_signature` + `condition_helper` | a helper takes any value, as PHP's untyped parameter does; the signature gives the checker its arity (**review**: a typed `condition` can't take an arbitrary value) |
| inline echo forms | precompiler renames `@istrue($v, 'x')` to `@directives::istrue($v, 'x')`; a template directive expands to `@istrue({0}){{ directives::echo({1}) }}@endistrue` (**review**: the generated closer can't absorb the following text) | one name can't be both a condition and an echo; oxblade's argument parser splits the arguments |
| `directives::echo` | helper: PHP's string conversion (`true` prints `1`); trusted HTML passes | PHP's `echo` semantics |
| `mix` tag forms | precompiler renames to `@directives::mixtag(…)`, a helper-backed directive that keeps the newline | the tag keeps the newline after it, a URL doesn't (**review**: namespace generated names) |
| `mix` bare form | `directive_fn` | drops the newline, as PHP's `echo mix(...)` |
| `style`, `endstyle`, `script`, `endscript`, `window`, `inline`, the nine icon names | `helper_with_signature` + `directive_helper(name, false)` | output ends in HTML: the newline stays |
| `routeis`, `routeisnot` | precompiler: `@if (route_is(P))` / `@unless (route_is(P))` | reads the current route, which only the adapter's helper can; `@else` keeps working (**review**: a lazy block directive has no `@else`) |
| `haserror` | precompiler: `@if (error(F).is_some())` | reads the error bag; unlike `@error` it doesn't bind `message`, as PHP doesn't |
| `pushonce` | precompiler: `@pushonce('js:foobar')` → `@pushonce('js', '__pushonce_js_foobar')` (**review**: oxblade keys on the second argument alone; the key carries both parts) | oxblade's built-in `@pushonce` already has the behaviour |
| `repeat`, `endrepeat` | template directives: `@for (iteration in 0..php::intval({0}))`, `@endfor` | a loop with PHP's `(int)` |
| `dataAttributes`, `count`, `nl2br`, `snake`, `kebab`, `camel` | `directive_fn_with_signature` | output ends in a PHP tag |
| `instanceof`, `endinstanceof` | `directive_fn` that fails the render | a view that still has it fails loudly instead of printing the directive as text |
| `dump`, `dd` | not registered: oxblade's built-ins | different output by design, documented |

The precompiler finds directives with Blade's rules (`\B@`, `@@name`, case-sensitive names, the
parenthesis that closes the one after the name) and rewrites only the forms above. Each rewrite
stays on its line. It uses public API only; the hand-written scanner mirrors the engine's own.

### 2.2 Files

- `src/php.rs`: PHP value semantics (`(bool)`, `gettype`, string conversion, a loose `==` with a string).
- `src/conditions.rs`: the five conditions and the helpers behind them.
- `src/assets.rs`: Laravel's `Mix` class and the files behind `@inline`.
- `src/blade.rs`: the registrations. `src/precompiler.rs`: the rewrites.
- `src/laravel.rs`: the provider; a failed registration is reported by its `boot` hook.
- `conformance/`: the PHP oracle (Laravel 13.45.0, the package, a Composer lock), 170 cases, fixtures.

## 3. Differences from PHP

The fixtures hold every case's PHP output next to the port's. A row is covered when the port renders
what PHP renders for the inputs the PHP package documents.

Diverged rows (11): the four inline echoes (escaping), `@window` (always JSON, multi-entry maps work,
`<`/`>` escaped), `@inline` (comment without quotes, expressions, containment, text only),
`@routeis`/`@routeisnot` (`*` only: the adapter exposes the route through `route_is()` alone),
`@instanceof` (no classes), `@dump`/`@dd` (oxblade's own).

Beyond PHP's inputs, documented in the README and tagged in the cases: arguments are evaluated
(`@fa(icon, 'x')`, `@style(asset(…))`, `@snake(name)`, `@count(items)`, `@inline(path)`), a missing
binding is an error, `@repeat` nests and scopes `iteration`, `@count` counts maps, `@style` replaces
oxblade's `@style([...])` as the PHP package replaces Laravel's, `@pushonce('js')` without a group is
oxblade's one-argument form.

## 4. Verification

- `conformance/php/generate.php` boots Laravel 13.45.0 with the provider and renders each case:
  through `Blade::render`, through a named route of the HTTP kernel when the case has a route, and in
  a child process for `@dd`. The fixture holds the exact output, the exception class, or the child's
  output and exit code.
- `tests/conformance.rs` renders each case's Rust template (through a Laravel for Rust application
  when the case has a route) and compares. A `rust_out` or `rust_error` case must name a README
  difference, and fails when it matches PHP after all.
- `tests/conformance.rs::the_provider_registers_every_directive`: a view with every directive renders
  through the provider, `blade:check` accepts it and rejects `@typeof(1)`.
- `tests/cookbook.rs` renders the three pages of `docs/cookbook.md`.
- Unit tests: PHP truthiness and `gettype`, the precompiler's scanner, Mix and `@inline`.

## 5. Decisions a reviewer may question

- **Escaping over byte parity.** The inline echoes, icons, `@dataAttributes`, `@nl2br` and the case
  functions escape plain values. The PHP package echoes raw; that is an XSS hole for request data.
  Trusted HTML (`oxblade::Html`) keeps PHP's output.
- **`@instanceof` fails instead of printing.** Blade prints an unknown directive as text, which would
  silently show `@instanceof($user, App\User)` on the page.
- **`route_is` patterns.** A condition registered by a package can't read the current route; the
  adapter's helper knows `*` only. Recorded as an oxblade gap.
- **No process-wide cache for the Mix manifest.** PHP caches it per process; here it is read on each
  render, so a rebuilt manifest is picked up without a restart.
