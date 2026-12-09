# 0004: Assets are read inside the public directory

- **Status:** accepted
- **Date:** 2026-12-09

## Context

`@inline` is `include public_path($path)` in PHP: any literal path, any extension, PHP code
executed. `@mix` is Laravel's `mix()` helper, which reads `mix-manifest.json` and `hot` from the
directory its second argument names, `..` included. Both take their path from the template, which
is code, but a typo or a copied snippet should not print a file from outside the public directory.

## Decision

1. `@inline` accepts a path of plain names only. The target must resolve, through symbolic links,
   under the resolved public directory; on Linux the open handle is checked again through
   `/proc/self/fd`. The file must be a regular UTF-8 file of at most 32 MiB with an `.html`, `.css`
   or `.js` extension.
2. Its comment names the path with a leading slash and percent-encoded, without PHP's quotes.
3. `@mix` follows Laravel 13.45's `Mix` class exactly, for a directory of plain names only: `hot`
   wins over the manifest, `app.mix_url` prefixes the result, a missing entry is the path itself
   unless `app.debug` is on, and text that isn't JSON leaves no entry.
4. `Assets` holds the public directory and the Mix settings; the provider fills the directory and
   `app.debug` in from the application.

## Consequences

- The `inline-containment` and `mix-containment` cases differ from PHP only in the error they fail
  with, and the README lists `@inline`'s differences and `@mix`'s containment.
- `@inline` reads at most 32 MiB, so a large file stops the render with an error instead of
  exhausting memory.
- The `inline` and `mix` fuzz targets check that no path makes either read a file from outside.
