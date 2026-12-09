# Security

The directives turn view data into HTML, and three of them read files or configuration. This page says what the package enforces and what the application is still responsible for.

## Trust boundaries

- **Templates are code.** Whoever writes a view can already print anything; the directives add no privilege.
- **View data is untrusted** until the application says otherwise. Request input, user names and text from other services reach the template as plain values.
- **HTML is trusted only when marked.** A value of type `oxblade::Html`, or HTML the framework marks as trusted in the view model, passes through an escaped echo as it is. Build it from escaped parts.
- **The public directory is the application's.** `@inline` and `@mix` read it; its contents are what the application ships.

## What the package enforces

**Printed values are escaped.** These take a plain value and HTML-escape it, where the PHP package printed raw: the second argument of the inline `@istrue`, `@isfalse`, `@isnull` and `@isnotnull`; icon names and classes; `@dataAttributes` values; the paths of `@style`, `@script` and `@mix`; the input of `@nl2br`; the output of `@snake`, `@kebab` and `@camel`. `An&na` becomes `An&amp;na` and `<b>` becomes `&lt;b&gt;`.

**Attribute names are checked.** `@dataAttributes` accepts a key only when it is a valid attribute name: no quotes, no `<`, `>`, `=`, `/`, `&`, backtick or `*`. PHP printed the key as it was, so a key could end the attribute and add another one.

**`@window` writes JSON inside the element.** Every value is JSON, with `<` and `>` written as `\u003C` and `\u003E`, so no value can close the `<script>` element. The name must be a JavaScript identifier.

**`@inline` stays inside the public directory.** The path is resolved first and must stay under the public directory; `..` and symbolic links that lead outside are refused. The file must be a regular file, checked before it is opened, of UTF-8 text and at most 32 MiB with an `.html`, `.css` or `.js` extension. Its content is printed as it is, because it is a file the application shipped.

**`@mix` reads its manifest inside the public directory.** Laravel reads `mix-manifest.json` from whatever directory the second argument names, `..` included; here that directory must be made of plain names, so the manifest and the `hot` file come from inside the public directory. The manifest is a file of the application; the URL it maps an entry to is printed escaped.

**Renders stay bounded.** The directives write through the engine's output budget: a long inlined file, a huge `@window` value or many `@repeat` iterations stop at the limits of the oxblade environment. `@dataAttributes` prints at most 1,000 attributes, `@inline` reads at most 32 MiB, and `@haserror` reads a bag of at most 10,000 fields.

## What the application must still do

- **Validate URLs.** The paths of `@style`, `@script` and `@mix` are escaped, not checked. Pass paths the application controls, and check the scheme of anything a user can influence.
- **Allow inline content in your Content Security Policy, or avoid it.** `@style … @endstyle`, `@script … @endscript`, `@window` and `@inline` print inline `<style>` and `<script>` elements. With a strict CSP, move them to files and load those with `@script('/js/app.js')`, or use nonces or hashes.
- **Load the icon fonts from a source you trust.** The icon directives print `<i class="…">` elements only. The stylesheet that turns them into glyphs is third-party content; see [oxblade-icons](https://oss.bowerbird.si/oxblade-icons/) for SVG icons that need no font.
- **Don't put secrets in `@window`.** The value is printed in the page source, JSON-escaped and visible to everyone who can load the page.
- **Keep `app.debug` off in production** for the same reasons as elsewhere: with it on, a missing Mix entry fails the render, and oxblade's `@dump` and `@dd` are active.

## Reporting a vulnerability

Report privately as [SECURITY.md](../SECURITY.md) says.
