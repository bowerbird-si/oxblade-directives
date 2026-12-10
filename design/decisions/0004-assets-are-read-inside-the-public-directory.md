# 0004: Assets are read inside the public directory

- **Status:** accepted
- **Date:** 2026-12-09

## Context

`@inline` is `include public_path($path)` in PHP: any literal path, any extension, PHP code
executed. `@mix` is Laravel's `mix()` helper, which reads `mix-manifest.json` and `hot` from the
directory its second argument names, `..` included. Both take their path from the template, which
is code, but a typo or a copied snippet should not print a file from outside the public directory.

## Decision

1. `@inline` accepts a path of plain names only. Nothing is opened before the target resolves,
   through symbolic links, under the resolved public directory; the file is read by that
   resolved name, which must have an `.html`, `.css` or `.js` extension too. On Unix a link at
   the path itself is not opened, and on Linux the open file's own name is checked again
   through `/proc/self/fd`: inside the public directory, with the extension. The file must be a
   regular UTF-8 file of at most 32 MiB, opened without waiting, so a FIFO swapped in between
   the check and the open cannot block the render.
2. Its comment names the path with a leading slash and percent-encoded, without PHP's quotes.
3. `@mix` follows Laravel 13.45's `Mix` class exactly, for a directory of plain names only: `hot`
   wins over the manifest, `app.mix_url` prefixes the result, a missing entry is the path itself
   unless `app.debug` is on, and text that isn't UTF-8 JSON leaves no entry. A symbolic link inside
   the public directory is followed, as a web server follows it; `hot` must be a regular UTF-8
   file of at most 64 KiB and the manifest a regular file of at most 4 MiB.
4. `Assets` holds the public directory and the Mix settings; the provider fills the directory and
   `app.debug` in from the application.

## Consequences

- The `inline-containment` and `mix-containment` cases differ from PHP only in the error they fail
  with, and the README lists `@inline`'s differences and `@mix`'s containment.
- `@inline` reads at most 32 MiB and `@mix` a manifest of at most 4 MiB, so a large file stops
  the render with an error instead of exhausting memory.
- The `inline` fuzz target checks that no path makes `@inline` read a file from outside; `@mix`
  reads only `mix-manifest.json` and `hot`, through symbolic links included.
