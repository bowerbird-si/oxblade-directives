# oxblade-directives

Rust port of [`appstract/laravel-blade-directives`](https://github.com/appstract/laravel-blade-directives): handy extra Blade directives for oxblade and Laravel for Rust. Community package, not affiliated with Laravel.

The PHP package registers 46 directive names, from `@istrue` and `@routeis` to `@mix`, `@pushonce` and `@fa`. This crate registers them for [oxblade](https://github.com/bowerbird-si/oxblade), with the same names and the same output, so a view that used the PHP package keeps working once its expressions are Rust. Output is tested against fixtures that PHP itself generates, and the [README](https://github.com/bowerbird-si/oxblade-directives#differences-from-php) lists every difference.

| If you want to… | Read |
| --- | --- |
| Install the package and register the directives | [Getting started](getting-started.md) |
| Look up a directive and its output | [Directives](directives.md) |
| Move a view from the PHP package | [Migrating from PHP](migrating-from-php.md) |
