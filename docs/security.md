# Security

Escaping rules, public-directory confinement for `@mix`/`@inline` and application responsibilities in oxblade-directives.

## Trust boundaries

- **Templates are code.** Whoever writes a view can already print anything; the directives add no privilege.
- **View data is untrusted** until the application says otherwise. Request input, user names and text from other services reach the template as plain values.
- **HTML is trusted only when marked.** A value of type `oxblade::Html`, or HTML the framework marks as trusted in the view model, passes through an escaped echo as it is. Build it from escaped parts.
- **The public directory is the application's.** `@inline` and `@mix` read it; its contents are what the application ships.

## What the package enforces

**Printed values are escaped.** These take a plain value and HTML-escape it. This applies to the second argument of the inline `@istrue`, `@isfalse`, `@isnull` and `@isnotnull`; icon names and classes; `@dataAttributes` values; the paths of `@style`, `@script` and `@mix`; the input of `@nl2br`; the output of `@snake`, `@kebab` and `@camel`. `An&na` becomes `An&amp;na` and `<b>` becomes `&lt;b&gt;`.

**Attribute names are checked.** `@dataAttributes` accepts a key only when it is a valid attribute name: no quotes, no `<`, `>`, `=`, `/`, `&`, backtick or `*`.

**`@window` writes JSON inside the element.** Every value is JSON, with `<` and `>` written as `\u003C` and `\u003E`, so no value can close the `<script>` element. The name must be a JavaScript identifier. An object with a `__proto__` key has that key written in brackets, so it stays an own property and cannot change what the object inherits.

**`@inline` stays inside the public directory.** The path is resolved first and must stay under the public directory; `..` and symbolic links that lead outside are refused. Nothing is opened before that: the file is read by its resolved name, which must have an `.html`, `.css` or `.js` extension too, and be a regular file of UTF-8 text of at most 32 MiB. It is opened without waiting for a FIFO and, on Unix, without following a link at the path itself; its type is checked again on the open file, and on Linux the open file's own name must lie inside the public directory and have the extension too, so a link swapped in after the first check is seen. On other systems that first check is all there is. Its content is printed as it is, because it is a file the application shipped.

**`@mix` reads its manifest inside the public directory.** The second argument must be made of plain names, so only `mix-manifest.json` and `hot` in a directory of the public directory are read. A symbolic link inside the public directory is followed, as the web server that serves it follows it. Both files must be regular files: the `hot` file UTF-8 text of at most 64 KiB, the manifest of at most 4 MiB and with no entries unless it is UTF-8 JSON, as PHP reads it. The manifest is a file of the application; the URL it maps an entry to is printed escaped.

**Inline SVG selectors and classes are view data.** With an SVG registry configured, oxblade-icons
validates selector names and the directives require a matching icon. The optional class argument is
escaped as text for the SVG's `class` attribute. The directives supply the decorative attributes
`aria-hidden="true"` and `focusable="false"`.

**Renders stay bounded.** The directives write through the engine's output budget: a long inlined file, a huge `@window` value or many `@repeat` iterations stop at the limits of the oxblade environment. `@dataAttributes` prints at most 1,000 attributes, `@inline` reads at most 32 MiB, `@mix` a manifest of at most 4 MiB and a `hot` file of at most 64 KiB, and `@haserror` reads a bag of at most 10,000 fields. That budget bounds the response. `@window` and `@dataAttributes` build what they print in memory first, in proportion to their value, before the engine sees a byte: keep request-sized values out of them.

## What the application must still do

- **Validate URLs.** The paths of `@style`, `@script` and `@mix` are escaped, not checked. Pass paths the application controls. For anything a user can influence, require a path on the application's own origin, or check the parsed URL's origin against an allowlist: a scheme check alone lets a script load from any HTTPS host.
- **Allow inline content in your Content Security Policy, or avoid it.** `@style … @endstyle`, `@script … @endscript`, `@window` and `@inline` print inline `<style>` and `<script>` elements. With a strict CSP, move them to files and load those with `@script('/js/app.js')`, or use nonces or hashes.
- **Inline files the application ships, never uploads.** `@inline` prints a file's content as markup or code, unescaped, and `@style` and `@script` blocks are CSS and JavaScript. What a user uploads doesn't belong there.
- **Register icon assets and defaults you trust.** Application-configured SVG sources and registry defaults
  are trusted markup and configuration. Use application-owned or reviewed assets and keep uploads and
  request data out of registry sources, attribute keys and defaults. Custom lookup callbacks must
  return stable results. Load trusted stylesheets and fonts when using icon-font mode.
- **Don't put secrets in `@window`, and keep its name yours.** The value is printed in the page source, JSON-escaped and visible to everyone who can load the page. The name chooses a property of `window`, so it must be written by the application, not passed in from a request.
- **Keep `app.debug` off in production** for the same reasons as elsewhere: with it on, a missing Mix entry fails the render, and oxblade's `@dump` and `@dd` are active.

## Reporting a vulnerability

Report privately as [SECURITY.md](../SECURITY.md) says.
