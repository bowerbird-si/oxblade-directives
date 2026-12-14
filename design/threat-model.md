# Threat model

This document describes the security boundaries, threats, and mitigations for `oxblade-directives` (`security_sensitive = true`). The package turns view data into HTML, writes JSON into `<script>` elements and reads files from the application's public directory. A mistake in any of these operations can lead to cross-site scripting or file disclosure.

## 1. Assets and sensitivity

- **View data printed into HTML:** request input, user names and text from other services. Not secret, but printing it unescaped lets anyone who controls it run script in another user's browser.
- **The public directory:** what the application ships. Files outside it (`.env`, sources, logs, other users' uploads) are not for the public, and `@inline` must never print them.
- **Request facts:** the current route's alias and the validation error bag. They decide what a page shows and which fields are marked invalid.
- **The Mix manifest and `hot` file:** build output. The URLs they hold go into `href` and `src` attributes.

## 2. Trust boundaries and entry points

1. **Templates are code.** Whoever writes a view can already print anything, so the template source, the directives' literal arguments and the patterns of `@routeis` are trusted.
2. **View data is untrusted** until the application marks it as `oxblade::Html`. It reaches the output through the second argument of the inline `@istrue` and its siblings, `@dataAttributes` (keys and values), `@window`, the icon directives, `@nl2br`, `@count`, the case functions and the paths of `@style`, `@script` and `@mix`.
3. **Request facts** come from the framework: the route alias through oxblade-laravel's `current_route_alias()`, the error bag as the view's `errors` and `form_errors` data or as the engine's `errors` object.
4. **Files:** `@inline` reads one file under the public directory; `@mix` reads `mix-manifest.json` and `hot` from a directory under it.
5. **Template source** passes through the precompiler before the engine sees it. It is a parser, and it must never panic, hang or turn text into a directive.

6. **SVG assets and renderer defaults are trusted application configuration.** With `icons` enabled
   and a registry configured, directive arguments can select a registered icon and add escaped class
   text. The renderer's assets, attributes and lookup callbacks are application-owned.

## 3. Threats and mitigations

### T1. Cross-site scripting through printed view data

- **Risk:** Untrusted view data reaches HTML text, HTML attribute names (`@dataAttributes`), `<script>` blocks (`@window`), and HTML comments (`@inline`), where unescaped characters or unsafe identifiers could break out of context and inject markup or script.
- **Mitigation:**
  - Every plain value goes through oxblade's `e()` before it reaches HTML; only a value the application marked as `oxblade::Html` passes unchanged.
  - `@dataAttributes` accepts a key only as an attribute name: non-empty, printable ASCII without a quote, `<`, `>`, `/`, `=`, `&`, a backtick or `*`. The value is escaped.
  - `@window` writes JSON with `<` and `>` escaped, so no value can close the `<script>` element; the name must be a JavaScript identifier, and a `__proto__` key is written in brackets, so it stays an own property.
  - `@inline` percent-encodes the path it prints in its comment, so a path cannot end the comment or open markup.
  - Checked by the `escaping` conformance cases, the `window-*` cases, `data_attribute_name` and the `data_attributes` fuzz target.

### Inline SVG injection and unintended icon selection

- **Risk:** An attacker supplies a selector that would resolve outside the configured icon or a class
  that attempts to add an attribute or element.
- **Mitigation:** The directives resolve the exact set prefix and icon key in a single call to
  `Icons::svg_exact`, which validates the selector and skips set and global fallbacks. Missing or
  invalid matches fail with a render error. The directive encodes class text for the fixed `class`
  attribute and only marks the registry's rendered SVG as HTML after a successful lookup. The
  directive adds `aria-hidden="true"` and `focusable="false"` through the registry's attribute API.
- **Application responsibility:** Register only trusted SVG markup and defaults. The registry is
  not a sanitizer for uploaded SVGs.

### T2. File disclosure through `@inline`

- **Risk:** Path traversal or unexpected file types in `@inline` (such as `../.env` or non-static files) could disclose secrets or inject unexpected content into the rendered HTML.
- **Mitigation:**
  - The path may hold plain names only: no `..`, no root, no NUL byte.
  - The target is resolved with `canonicalize` and must stay under the resolved public directory, and the resolved file must have the extension. On Linux the open handle is resolved again through `/proc/self/fd`: its name must lie under the public directory and have the extension too, so a link swapped in after the checks is seen. On Unix a link at the path itself is not opened.
  - It must be a regular file. The extension is checked before anything is opened, the type before the open, because opening a FIFO waits for a writer, and again on the open handle: the file is opened without waiting on Unix, so a FIFO swapped in between cannot block. At most 32 MiB, checked before the read and again on the bytes read, and valid UTF-8.
  - Only `.html`, `.css` and `.js` files are printed; nothing is executed.
  - Checked by `inline_refuses_what_it_should_not_print`, `inline_refuses_a_fifo_without_waiting_for_a_writer`, `inline_refuses_content_it_cannot_print_safely`, the `inline-*` conformance cases and the `inline` fuzz target.

### T3. Reading outside the public directory with `@mix`

- **Risk:** An unconstrained manifest directory in `@mix` (such as `../config`) could read files outside the public directory or accept an untrusted `hot` file that redirects asset URLs.
- **Mitigation:** the directory may hold plain names only, so only `mix-manifest.json` and `hot` of a directory of the public directory are read. A symbolic link inside the public directory is followed, as the web server that serves the directory follows it; what it reaches is published by the same server anyway. Both must be regular files: the `hot` file UTF-8 text of at most 64 KiB, the manifest of at most 4 MiB and with no entries unless it is UTF-8 JSON. Only a URL comes out, escaped into the attribute. Checked by `mix_reads_manifests_inside_the_public_directory_only`, `mix_reads_small_regular_files_and_follows_links` and the `mix` and `mix_files` fuzz targets.

### T4. Denial of service

- **Risk:** a route pattern or a field pattern with many wildcards makes a backtracking matcher take exponential time; a directive that prints unbounded output exhausts the render budget.
- **Mitigation:**
  - `fnmatch()` and `Str::is()` never backtrack into exponential time: each `*` takes one more byte of text when the rest of the pattern fails after it. Time is at most pattern length × text length, and both are short and trusted: the pattern comes from the template, the name from the application's routes. `many_stars_stay_linear` checks 200 stars against 2,000 characters.
  - The precompiler scans the source once and searches for each directive's spelling only from the previous replacement onwards. An expression whose closer never comes is not scanned at all; one whose only closer sits behind an unclosed quote is scanned to the end, once per such opener: templates are trusted and small.
  - `@dataAttributes` prints at most 1,000 attributes, `@haserror` reads a bag of at most 10,000 fields, `@inline` reads at most 32 MiB, and `@mix` a manifest of at most 4 MiB and a `hot` file of at most 64 KiB.
  - The directives write through the engine's output budget, so a long file or many `@repeat` iterations stop at the environment's limits.

### T5. Template confusion through the precompiler

- **Risk:** the precompiler rewrites directives before the engine lexes the template. A rewrite inside an echo's expression or inside another directive's arguments would turn text into a directive; a lost marker would let a rewrite enter a verbatim block; a directive moved to where a letter precedes it would silently print as text.
- **Mitigation:**
  - The scanner skips the expression of every echo, the arguments of every directive and the whole of a component tag, whose attributes the engine reads itself, and never takes a spelling from there.
  - The masked markers of verbatim and raw blocks (`\0oxblade:N\0`) are never rewritten.
  - A directive that Blade replaces where a letter precedes it gets an empty echo in front (`{{ '' }}`), which the engine accepts anywhere and prints as nothing; the directive Blade leaves as text gets a second `@`.
  - Rewrites keep the arguments as they were written, so the number of lines never changes; `@endhaserror` drops its expression, as PHP's does, so a line break inside it shifts the lines after it.
  - Checked by the `precompiler` unit tests, the `*-spelling-after-a-letter` conformance cases against PHP itself, and the `precompile` fuzz target.

### T6. Supply chain and memory safety

- **Mitigation:**
  - `#![forbid(unsafe_code)]`, and `clippy::unwrap_used` and `clippy::expect_used` are denied in the library.
  - Dependencies are oxblade, serde_json, `libc` on Unix for one open flag, and, behind the `laravel` feature, oxblade-laravel. The `icons` feature adds oxblade-icons. No network calls, no telemetry, no environment reads. The `__private` hooks are behind a feature only the fuzz targets enable.
  - `cargo-deny` (advisories, licences, bans, sources) runs in `scripts/kit ci` and in the kit's daily run.

## 4. Residual risks and non-goals

- `@inline` prints a file the application shipped as it is. Whatever that file contains, including script, is the application's decision. A link swapped in between the path check and the open is caught on Linux only; elsewhere the path check is all there is.
- The paths of `@style`, `@script` and `@mix` are escaped, not checked: an application that lets a user choose them must check the origin itself, since the scheme alone lets a script load from any HTTPS host.
- A `@window` value is in the page source for everyone who can load the page.
- `@haserror` reads the engine's own `errors` object through its `first()`, `any()` and `all()` methods when the view shares no error data. That object doesn't list its fields, so a field name with `*` then matches nothing.
- `@mix` follows symbolic links inside the public directory, as a web server does: a link that leaves the directory makes `@mix` read a manifest or a `hot` file from outside it. Only a URL comes out, escaped.
- `@window` and `@dataAttributes` build their output in memory before the engine's budget sees it, in proportion to the value: a request-sized value costs a few copies of itself. Byte limits before the copy are planned for v0.1.1.
- `@haserror` looks each field of a bag up by walking its fields, so a template that asks for very many fields of a very large bag does keys × fields comparisons; both come from the template and the application.
