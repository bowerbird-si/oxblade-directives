# Changelog

All notable changes to this package. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow the package standards'
versioning rules: while the version is `0.x`, a minor release may break, a patch never does.

## [Unreleased]

## [0.6.0] - 2026-12-27

Requires `oxblade` 0.9 (was 0.8), `laravel-rust` 0.7 (was 0.5) and, with the `icons` feature, `oxblade-icons` 0.8 (was 0.7).

### Changed

- **Breaking:** requires `oxblade` 0.9 (was 0.8) and `laravel-rust` 0.7 (was 0.5).
- **Breaking:** the `icons` feature requires `oxblade-icons` 0.8 (was 0.7), which uses `oxblade` 0.9 and `oxblade-laravel` 0.9.

### Migration from 0.5
Update your dependencies in `Cargo.toml`. With the `icons` feature, update `oxblade-icons` to `"0.8"` as well.
Before:

```toml
[dependencies]
oxblade = "0.8"
laravel-rust = "0.5"
oxblade-directives = "0.5"
```

After:

```toml
[dependencies]
oxblade = "0.9"
laravel-rust = "0.7"
oxblade-directives = "0.6"
```

## [0.5.0] - 2026-12-23

Requires `oxblade` 0.8 (was 0.7), `laravel-rust` 0.5 (was 0.4) and, with the `icons` feature, `oxblade-icons` 0.7 (was 0.6).

### Changed

- **Breaking:** requires `oxblade` 0.8 (was 0.7) and `laravel-rust` 0.5 (was 0.4).
- **Breaking:** the `icons` feature requires `oxblade-icons` 0.7 (was 0.6), which uses `oxblade` 0.8 and `oxblade-laravel` 0.8.

### Added

- A Discord community badge, a "Questions and help" contact in the issue chooser and `SUPPORT.md`.

### Fixed

- The install commands and requirement lines in the README and the guides name the current versions.

### Migration from 0.4

Update your dependencies in `Cargo.toml`. With the `icons` feature, update `oxblade-icons` to `"0.7"` as well.

Before:

```toml
[dependencies]
oxblade = "0.7"
laravel-rust = "0.4"
oxblade-directives = "0.4"
```

After:

```toml
[dependencies]
oxblade = "0.8"
laravel-rust = "0.5"
oxblade-directives = "0.5"
```

## [0.4.0] - 2026-12-17

Requires `oxblade` 0.7 (was 0.6) and `laravel-rust` 0.4 (was 0.3).

### Changed

- **Breaking:** requires `oxblade` 0.7 (was 0.6) and `laravel-rust` 0.4 (was 0.3).

### Migration from 0.3

Update your dependencies in `Cargo.toml`.

Before:

```toml
[dependencies]
oxblade = "0.6"
laravel-rust = "0.3"
oxblade-directives = "0.3"
```

After:

```toml
[dependencies]
oxblade = "0.7"
laravel-rust = "0.4"
oxblade-directives = "0.4"
```


## [0.3.0] - 2026-12-14

### Added

- Optional `icons` feature for rendering decorative inline SVGs through oxblade-icons 0.5.
  Configure a registry with `register_with_icons` or Laravel application configuration.
  The icon directives escape extra classes and report missing or invalid icons as render errors.

### Changed

- Package kit updated to v0.3.21.

### Upgrade from 0.2

Bump `oxblade-directives` to `"0.3"`. Existing registrations and templates keep their icon-font
output. Enable `icons` and [configure a registry](docs/getting-started.md#inline-svg-icons) to
switch the icon directives to inline SVGs.

## [0.2.0] - 2026-12-11

Requires `oxblade` 0.6, `oxblade-laravel` 0.6, and `laravel-rust` 0.3 (was `oxblade` 0.5,
`oxblade-laravel` 0.5, and `laravel-rust` 0.2).

### Changed

- **Breaking:** requires `oxblade` 0.6 (was 0.5.1), `oxblade-laravel` 0.6 (was 0.5.1), and
  `laravel-rust` 0.3 (was 0.2).

### Migration from 0.1

Update `oxblade`, `oxblade-directives`, and (with the `laravel` feature) `laravel-rust` and
`oxblade-laravel` together. No changes are needed to directive registration or templates.

Before:

```toml
[dependencies]
oxblade = "0.5"
oxblade-directives = "0.1"
```

After:

```toml
[dependencies]
oxblade = "0.6"
oxblade-directives = "0.2"
```

With the `laravel` feature, bump `laravel-rust` to `"0.3"`, `oxblade-laravel` to `"0.6"`, and
`oxblade-directives` to `{ version = "0.2", features = ["laravel"] }`.

## [0.1.0] - 2026-12-10

### Added

- Every directive of [`appstract/laravel-blade-directives`](https://github.com/appstract/laravel-blade-directives)
  1.14.0 for oxblade templates: `@istrue`, `@isfalse`, `@isnull` and `@isnotnull` as blocks and as an
  inline echo, `@typeof`, `@routeis`, `@routeisnot`, `@haserror`, `@mix`, `@style`, `@script`,
  `@window`, `@inline`, `@pushonce`, `@repeat`, `@fa`, `@fad`, `@fas`, `@far`, `@fal`, `@fab`, `@mdi`,
  `@glyph`, `@bi`, `@dataAttributes`, `@count`, `@nl2br`, `@snake`, `@kebab` and `@camel`.
- `register` and `register_with` put the directives on any oxblade environment.
- `BladeDirectivesServiceProvider` registers them in a Laravel for Rust application and reads the
  public directory and `app.debug` from it (feature `laravel`).
- `Assets` holds the public directory and Laravel's `app.mix_url` and `app.mix_hot_proxy_url`.
- `istrue`, `isfalse`, `isnull`, `isnotnull`, `typeof`, `routeis` and `routeisnot` as functions for any expression.
- 225 conformance cases whose fixtures Laravel 13.45.0 with the PHP package generates.
- Docs: getting started, the directives, a cookbook, migrating from PHP, troubleshooting and security.

### Differences from the PHP package

- Plain values are HTML-escaped. Trusted HTML passes as it is.
- `@instanceof` fails the render: Rust view data has no classes.
- `@dump` and `@dd` are oxblade's own directives.
- `@mix` reads its manifest and `hot` file from inside the public directory, where Laravel
  followed a second argument with `..` too.
- `@window` always writes a JSON value and escapes `<` and `>`; `@inline` takes expressions, reads
  text inside the public directory only, and names the path in its comment without quotes.
- Arguments are evaluated, a missing binding is an error, and `@repeat` nests and scopes `iteration`.
- `@count` takes any variable and counts maps too; the tag `@mix` prints follows the entry, not
  how its argument ends.
- A directive spelled inside an echo, in another directive's arguments or in a component tag's
  attributes is text, where Blade compiled the first two.
- An object with a `__proto__` key passed to `@window` has that key written in brackets, so the
  key stays an own property instead of becoming the object's prototype.
- `@style` replaces oxblade's conditional `style` attribute; `@pushonce('stack:group')` takes both
  parts in one argument.
