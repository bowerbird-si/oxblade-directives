# Getting started

This page shows how to add oxblade-directives to a standalone oxblade environment or to a Laravel for Rust application, and how to configure the directives that read files.

Add the crate:

```toml
[dependencies]
oxblade-directives = { git = "https://github.com/bowerbird-si/oxblade-directives" }
```

Until the first release the crate installs from Git.

## Directives on their own

Any oxblade environment can use the directives. Register them before `build()`:

```rust
use oxblade::{engine::Environment, loader::MemoryLoader};
use oxblade_directives::Assets;

let blade = oxblade_directives::register(Environment::builder(MemoryLoader::new()))?
    .build();
```

`@mix` and `@inline` read files from a public directory. `register` uses no directory, so they fail the render until you pass one:

```rust
let assets = Assets::new().public_dir("public");
let blade = oxblade_directives::register_with(Environment::builder(loader), &assets)?.build();
```

`@routeis` and `@routeisnot` need the `laravel` feature and a request of a Laravel for Rust application. Outside one they know no route, and a route without a name has the empty name: only `*` and `''` match. `@haserror` reads the validation errors of the request; a standalone environment has none until its `RequestContext` carries them.

## In a Laravel for Rust application

Enable the `laravel` feature and add the package's provider next to the Blade provider:

```toml
[dependencies]
oxblade-directives = { git = "https://github.com/bowerbird-si/oxblade-directives", features = ["laravel"] }
```

```rust
use oxblade_directives::BladeDirectivesServiceProvider;
use oxblade_laravel::{BladeEngine, BladeServiceProvider};

providers.add(BladeDirectivesServiceProvider::new());
providers.add(BladeServiceProvider::new(|_| BladeEngine::new()));
```

Every `.blade.html` view then has the directives. The provider reads two settings from the application configuration when it boots:

- the public directory, for `@mix` and `@inline`;
- `app.debug`: with it on, a Mix entry that is missing from the manifest fails the render; with it off, `@mix` prints the path it was given, as Laravel does.

Laravel's `app.mix_url` and `app.mix_hot_proxy_url` have no setting of their own in Laravel for Rust. To serve a Mix build from another host, store an `Assets` value in the configuration before the providers run; the provider reads only these two fields of it:

```rust
use oxblade_directives::Assets;

config.set(Assets::new().mix_url("https://cdn.example.com"));
```

## What `@mix` reads

`@mix` follows Laravel's `Mix` class. In the public directory it looks for:

- a `hot` file with the URL of the development server: `@mix` then points there, as `//localhost:8080/js/app.js`, unless `app.mix_hot_proxy_url` is set;
- otherwise `mix-manifest.json`, which maps each entry to its versioned path: `@mix('/js/app.js')` prints `<script src="/js/app.js?id=abc123"></script>`.

Both must be regular files of UTF-8 text: a `hot` file of at most 64 KiB and a manifest of at most 4 MiB. A manifest that isn't JSON has no entries. Without a manifest the render fails. A missing entry returns the path when `app.debug` is off and fails the render when it is on.

## Check templates

`blade:check` knows the directives and their arguments, as it knows the rest of Blade. A wrong number of arguments, such as `@typeof(1)`, is reported before deploy.

## Go on

[Directives](directives.md) lists every directive with its output. [Cookbook](cookbook.md) builds three pages with them: a profile, a page with versioned and inline assets, and a checkout form. [Migrating from PHP](migrating-from-php.md) shows each PHP form next to its Rust form, and [Troubleshooting](troubleshooting.md) explains the errors a render can fail with.
