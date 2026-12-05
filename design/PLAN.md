# Plan: port appstract/laravel-blade-directives 1.14.0 to oxblade

Status: plan, 5 December 2026. Linear: GIN-3473. Upstream commit `22a9986e13d73951b0c64295a9bbc19d5aac443f` (MIT).

## 1. What the PHP package is

One service provider (`BladeDirectivesServiceProvider::boot`) registers 47 directive names through
`Blade::directive`. Each is a function from the raw argument text to PHP source. Two helpers build
that source: `Parser::multipleArgs` splits the argument text on **every** comma and `Parser::stripQuotes`
removes every quote character. Both run at compile time on the literal source text, so most directives
only work with string literals, and several break on ordinary input (see section 3).

### Abilities (the coverage matrix)

| # | Ability | Registered names |
| --- | --- | --- |
| 1 | `@istrue` block | `istrue`, `endistrue` |
| 2 | `@istrue` inline echo (`@istrue($v, 'x')`) | `istrue` |
| 3 | `@isfalse` block | `isfalse`, `endisfalse` |
| 4 | `@isfalse` inline echo | `isfalse` |
| 5 | `@isnull` block | `isnull`, `endisnull` |
| 6 | `@isnull` inline echo | `isnull` |
| 7 | `@isnotnull` block | `isnotnull`, `endisnotnull` |
| 8 | `@isnotnull` inline echo | `isnotnull` |
| 9 | `@mix` tags (`.css'` / `.js'` literal) and bare URL | `mix` |
| 10 | `@style` link and block | `style`, `endstyle` |
| 11 | `@script` source and block | `script`, `endscript` |
| 12 | `@window` | `window` |
| 13 | `@inline` | `inline` |
| 14 | `@routeis` | `routeis`, `endrouteis` |
| 15 | `@routeisnot` | `routeisnot`, `endrouteisnot` |
| 16 | `@instanceof` | `instanceof`, `endinstanceof` |
| 17 | `@typeof` | `typeof`, `endtypeof` |
| 18 | `@dump` | `dump` |
| 19 | `@dd` | `dd` |
| 20 | `@pushonce` | `pushonce`, `endpushonce` |
| 21 | `@repeat` | `repeat`, `endrepeat` |
| 22 | `@dataAttributes` (README says `@data`) | `dataAttributes` |
| 23 | `@fa`, `@fad`, `@fas`, `@far`, `@fal`, `@fab` | six names |
| 24 | `@mdi` | `mdi` |
| 25 | `@glyph` | `glyph` |
| 26 | `@bi` | `bi` |
| 27 | `@haserror` | `haserror`, `endhaserror` |
| 28 | `@count` | `count` |
| 29 | `@nl2br` | `nl2br` |
| 30 | `@kebab`, `@snake`, `@camel` | three names |
| 31 | Service provider registration | `BladeDirectivesServiceProvider` |

Core: 1, 2, 3, 5, 7, 9, 10, 11, 13, 14, 15, 17, 20, 21, 22, 27, 31.

## 2. Design

One crate, `oxblade-directives`, with the features of `oxblade-icons`: `blade` (default) registers the
directives on an `EnvironmentBuilder`; `laravel` adds the service provider and reads the public
directory and debug flag from the application configuration at boot.

```rust
pub fn register<L: Loader>(blade: EnvironmentBuilder<L>) -> Result<EnvironmentBuilder<L>>;
pub fn register_with<L: Loader>(blade: EnvironmentBuilder<L>, assets: &Assets) -> Result<EnvironmentBuilder<L>>;
pub struct Assets { /* public_dir, debug, mix_url, mix_hot_proxy_url, with setters */ }
pub struct BladeDirectivesServiceProvider; // feature `laravel`
```

### 2.1 Mechanism per directive

oxblade's newline rule W2 decides the mechanism: a directive whose PHP output ends in a PHP tag drops
the newline after it; one that ends in HTML keeps it.

| Directive | oxblade mechanism | Why |
| --- | --- | --- |
| `istrue`, `isfalse`, `isnull`, `isnotnull`, `typeof` | `helper_with_signature` + `condition_helper` | a helper takes any value (PHP's untyped parameter); the signature gives the checker its arity |
| inline echo forms | precompiler: `@istrue($v, 'x')` → `@istrue($v){{ 'x' }}@endistrue` | one name can't be both a condition and an echo |
| `mix` tag forms | precompiler: `@mix('/a.css')` → `{{ mix_tag('/a.css') }}` | the tag keeps its newline, an echo too |
| `mix` bare form | `directive_fn` | drops the newline, as PHP's `echo mix(...)` |
| `style`, `endstyle`, `script`, `endscript`, `window`, `inline`, the nine icon names | `helper_with_signature` + `directive_helper(name, false)` | output ends in HTML: the newline stays |
| `routeis`, `routeisnot` | precompiler: `@if (route_is(P))` / `@unless (route_is(P))` | reads the current route, which only the adapter's helper can; `@else` keeps working |
| `haserror` | precompiler: `@if (is_some(error(F)))` | reads the error bag; unlike `@error` it doesn't bind `message`, as PHP doesn't |
| `pushonce` | precompiler: `@pushonce('a:b')` → `@pushonce('a', 'b')` | oxblade's built-in `@pushonce` already has the behaviour |
| `repeat`, `endrepeat` | template directives: `@for (iteration in 0..php::intval({0}))`, `@endfor` | a loop with PHP's `(int)` |
| `dataAttributes`, `count`, `nl2br`, `snake`, `kebab`, `camel` | `directive_fn_with_signature` | output ends in a PHP tag |

The precompiler finds directives with Blade's rules (`\B@`, `@@name`, case-sensitive names, the
closing parenthesis that balances the one after the name) and rewrites only the forms above. Each
rewrite stays on its line.

### 2.2 Files

- `src/php.rs`: PHP value semantics (`(bool)`, `gettype`, string conversion, loose `==` with a string).
- `src/conditions.rs`, `src/assets.rs` (Mix, inline files), `src/blade.rs` (registrations),
  `src/precompiler.rs`, `src/laravel.rs` (provider).
- `conformance/`: PHP oracle (Laravel 13.45.0, the package, a Composer lock), cases, fixtures.
- Tests: `tests/conformance.rs` compares with the fixtures; `tests/laravel.rs` runs the provider in a
  Laravel for Rust app with routes and errors.

## 3. Differences from PHP (each a `diverged` row or a named part of one)

Kept from oxblade, not re-registered:

- **`@instanceof`** is not registered: Rust view data has no classes. (In PHP it only works with an
  unquoted class name; `@instanceof($x, 'User')` is a PHP parse error.)
- **`@dump`, `@dd`** stay oxblade's built-ins: oxblade prints its own format in `<pre class="oxblade-dump">`,
  only in debug renders; `@dd` stops the render with an error where PHP's `dd()` ends the process.
- **`@pushonce`** is oxblade's built-in; the port only rewrites the one-argument form. Its once key
  doesn't collide on `-` vs `_` (PHP: `a-b:c` and `a_b:c` share a key), and a leading space inside
  the parentheses works.

Deliberate changes:

- **Escaping.** Values the directives print are HTML-escaped: the inline echo's second argument, icon
  names and classes, `@dataAttributes` values, `@style`/`@script`/`@mix` URLs, `@nl2br` input,
  `@snake`/`@kebab`/`@camel`. PHP prints them raw. Trusted HTML (oxblade's `Html`) still passes as is.
- **`@window`** always writes a JSON value (PHP prints strings and bools unquoted) and escapes `<` and
  `>` so a value can't close the `<script>` element. Its name must be an identifier.
- **`@inline`** accepts dynamic paths, fails for other extensions than `.html`, `.css` and `.js`
  (PHP prints nothing), reads files as text (no PHP execution) and refuses paths outside the public
  directory. Its comment shows the path without PHP's quotes.
- **`@routeis`** patterns support `*` only (the adapter's `route_is`), not `fnmatch`'s `?`, `[...]`
  and `\`. oxblade gap: a package can't read the current route name (to file).
- **Arguments are evaluated.** Icon names, `@style`/`@script` paths, `@snake`/`@kebab`/`@camel` and
  `@count` take expressions; PHP only understands literals there and prints garbage otherwise.
- **`@repeat`** nests: each loop has its own `iteration`. PHP's loops share one `$iteration`.
- **`@count`** counts maps too; PHP's `json_decode` turns an object into `stdClass`, which `count`
  rejects.
- **`@mix`** follows Laravel 13.45's `Mix` class: `app.mix_url` prefix, a missing entry returns its
  path unless debug, a hot file gives `//localhost:8080`. The missing entry is not reported.
- **Missing bindings are errors.** `@istrue($undefined)` renders an error; PHP's `isset()` is false.

## 4. Verification

- Fixtures: `conformance/generate.php` boots Laravel 13.45.0, registers the provider, and renders each
  case through a named route (HTTP kernel) with a public directory holding a Mix manifest and files.
  Output is the exact response body, or the exception class for error cases.
- Rust: every fixture is rendered through the same registrations; the Laravel cases run in a
  `for_testing` app with the same route alias, public directory and error bag.
- `blade:check` passes on a view using every directive.
- Unit tests for the precompiler, PHP truthiness, `gettype`, Mix and inline file rules.

## 5. Order

1. Scaffold (done), plan review (Codex `gpt-6.2-sol`, xhigh).
2. Oracle and fixtures for the core abilities.
3. Registrations, precompiler, assets, Laravel provider, with tests.
4. README, docs, `parity.toml`, examples.
5. Release audit (Codex `gpt-6.2-sol`, xhigh), release PR, `release.yml`, first publish, docs listing.
