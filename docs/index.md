# oxblade-directives

Rust port of `appstract/laravel-blade-directives`: 46 extra Blade directives (`@istrue`, `@routeis`, `@mix`, `@pushonce`, `@fa`) for oxblade.

The PHP package registers 46 directive names, from `@istrue` and `@routeis` to `@mix`, `@pushonce` and `@fa`. This crate registers them for [oxblade](https://oss.bowerbird.si/oxblade/), with the same names and the same output, so a view that used the PHP package keeps working once its expressions are Rust. Output is tested against fixtures that PHP itself generates, and every deliberate difference is listed in the [README](https://github.com/bowerbird-si/oxblade-directives#differences-from-php). Community package, not affiliated with Laravel.

## Start

| If you want to… | Read |
| --- | --- |
| Install the crate, register the directives and configure public assets | [Getting started](getting-started.md) |

## Guides

| If you want to… | Read |
| --- | --- |
| Look up all 46 directives, their arguments and their HTML output | [Directives](directives.md) |
| Configure icon directives to render inline SVGs | [Inline SVG icons](getting-started.md#inline-svg-icons) |
| Review HTML escaping, public-directory confinement and trust boundaries | [Security](security.md) |

## Cookbook

| If you want to… | Read |
| --- | --- |
| Build a profile page, versioned/inline assets or a checkout form | [Cookbook](cookbook.md) |

## Reference

| If you want to… | Read |
| --- | --- |
| Diagnose missing variables, Mix manifests, `@inline` paths and newlines | [Troubleshooting](troubleshooting.md) |

## Migrating

| If you want to… | Read |
| --- | --- |
| Move views from `appstract/laravel-blade-directives` to oxblade | [Migrating from PHP](migrating-from-php.md) |
