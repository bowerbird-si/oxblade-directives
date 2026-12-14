# Troubleshooting

Diagnose missing bindings, `@mix` and `@inline` public-directory errors, `@window` identifiers and Blade newline rules.

## `undefined variable or constant 'flag'`

**Cause.** The template reads `flag` and the view doesn't receive it. In PHP, `@istrue($flag)` was false for an undefined variable, because `isset()` is; oxblade treats every missing binding as an error.

**Fix.** Add the field to the view model. For a value that may be absent, make it an `Option` and use `@isnull(field)` or `@isnotnull(field)`: `None` is what PHP's `null` was.

## `expected @endistrue or @else or @elseif or @elseistrue`

**Cause.** The closing directive is not recognised. Usually an `@` follows a letter, a digit or an underscore, as in `done@endistrue`: Blade treats that `@` as text.

**Fix.** Put a space, a newline or a bracket before the `@`. `) @endistrue` works; `x@endistrue` doesn't.

## `@mix and @inline need a public directory`

**Cause.** The directives were registered with `register` on a standalone oxblade environment, which sets no public directory.

**Fix.** Pass one with `register_with`:

```rust
use oxblade::engine::Environment;
use oxblade::loader::MemoryLoader;
use oxblade_directives::{Assets, register_with};

let env = register_with(
    Environment::builder(MemoryLoader::new()),
    &Assets::new().public_dir("public"),
)?
.build();
```

In a Laravel for Rust application the provider takes the directory from the application.

## `Mix manifest not found at: …`, `Mix manifest is not a regular file at: …` or `Mix manifest is too large at: …`

**Cause.** `@mix` found no `mix-manifest.json` in the public directory, or the file is not a regular file, or it is larger than 4 MiB.

**Fix.** Run the Mix build (`npx mix`), and check that the application's public directory is the one Mix writes to. `@mix` doesn't fall back to the unversioned path when the manifest is missing.

## `Unable to locate Mix file: /js/app.js.`

**Cause.** The manifest has no entry for the path, and `app.debug` is on. With debug off, `@mix` prints the path it was given instead.

**Fix.** Pass the path as it appears in the manifest, with the leading slash, or add the entry to `webpack.mix.js` and rebuild.

## `@inline cannot read the file: …`

**Cause.** No file with that path in the public directory. The path is relative to the public directory, as `/js/analytics.js` is.

**Fix.** Create the file or correct the path. A file outside the public directory is refused even when the path resolves: copy it in.

## `@inline reads files inside the public directory only: …`

**Cause.** The path leaves the public directory, through `..` or a symbolic link.

**Fix.** Serve the file from inside the public directory.

## `@mix reads manifests inside the public directory only: …`

**Cause.** After stripping leading `/`, the second argument of `@mix` (the manifest directory) still contains `..`, `.`, or another non-normal path component (such as a platform prefix). This crate accepts only plain subdirectory names inside the public directory.

**Fix.** Pass a directory of plain names under the public directory, such as `@mix('/js/app.js', 'admin')`, or none for the public directory itself.

## `@inline supports .html, .css and .js files only: …`

**Cause.** The file has another extension.

**Fix.** Inline a `.html`, `.css` or `.js` file. For anything else, read it in the handler and pass it to the view.

## `@instanceof has no equivalent here: Rust view data has no classes. Replace the check with a field of the view model.`

**Cause.** A view moved from PHP still has `@instanceof($user, App\Models\User)`.

**Fix.** Decide in the handler what the template needs to know and pass it as a field, such as `is_admin: bool`, then use `@if (is_admin)`. `@typeof(value, 'array')` is available for the type of a value.

## `@style` prints a link, or fails with `map cannot be converted to a string`

**Cause.** The view uses oxblade's `@style([...])`, which prints a conditional `style` attribute. With this package registered, `@style` is the PHP package's directive: a stylesheet link or the start of a `<style>` element. The PHP package replaces Laravel's `@style` the same way.

**Fix.** Build the attribute yourself: `<div style="{{ if active { 'color: red' } else { '' } }}">`.

## `istrue expects one argument, got 0`, `typeof expects two arguments, got 1`

**Cause.** A directive is called with the wrong number of arguments. `blade:check` reports these before deploy.

**Fix.** `@istrue`, `@isfalse`, `@isnull` and `@isnotnull` take one value, or the value and the text to print; `@typeof` takes a value and a type name.

## `@window expects a JavaScript identifier as its name, got …`

**Cause.** The first argument of `@window` isn't a name JavaScript accepts, so it can't be the left side of an assignment.

**Fix.** Pass one identifier, such as `settings` or `_ga`: the directive prints `window.<name> = …`, so a dotted path can't be its name. For a nested object pass a map, as `@window('settings', {ga: {id: 'G-123'}})`.

## `@dataAttributes key "…" is not a valid attribute name`

**Cause.** A key of the map contains a quote, `<`, `>`, `=`, `/` or another character that doesn't belong in an attribute name.

**Fix.** Use keys made of letters, digits, `-`, `_`, `:` and `.`. Keys are validated so they stay valid HTML `data-*` attribute names.

## `@routeis` prints nothing

**Cause.** `@routeis` and `@routeisnot` match the route that Laravel for Rust publishes for a request. Built without the `laravel` feature, or rendered outside such a request, they know no route, and a route without an alias has the empty name: only `*` and `''` match it, as in PHP.

**Fix.** Enable the `laravel` feature and render through the application; `share_route_alias("admin.index")` in a route's handler publishes its alias, as the framework does for named routes. In a standalone environment, pass the route name as view data and use `@if (route == 'admin.index')`.

## `@haserror needs a field`

**Cause.** `@haserror` has no expression, or only `()`. PHP's `$errors->has()` fails the same way, with an argument count error.

**Fix.** Name a field: `@haserror('email')`, several as `@haserror('email', 'name')`, or `@haserror(None)` for any error at all.

## A directive's output is glued to the next line

**Cause.** A directive whose PHP output ends in a PHP tag drops the newline right after it: the conditions, `@count`, `@dataAttributes`, `@nl2br`, `@repeat` and the inline echo forms. Blade has the same rule.

**Fix.** Put the newline where you want it in the output: on the line after the directive, or inside the block. Directives that print HTML (`@mix`, `@style`, `@script`, `@inline`, `@window` and the icons) keep the newline.

## `@dd stopped rendering`

**Cause.** A debug render met `@dd`. oxblade's `@dd` stops the render with this error; PHP's `dd()` ended the process instead. Outside debug renders `@dump` and `@dd` print nothing.

**Fix.** Remove the directive, or keep it for a debug render.

## `@data([...])` prints as text

**Cause.** The PHP package's README calls the directive `@data`; the name it registers is `@dataAttributes`, and so it is here.

**Fix.** Use `@dataAttributes({testing: 123})`.

## `@pushonce('js')` pushes without a group

**Cause.** Without a colon, the directive is oxblade's own `@pushonce('stack')`, which pushes once under a random key. PHP failed on it.

**Fix.** Name the group when it must be stable: `@pushonce('js:chart')`.
