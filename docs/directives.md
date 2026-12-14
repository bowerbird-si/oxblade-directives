# Directives

Reference for all 46 Blade directives ported from `appstract/laravel-blade-directives`, with syntax and rendered HTML.

The examples assume the directives are [registered](getting-started.md). Values in examples come from the view's data. Where a directive prints a value, a plain value is HTML-escaped and HTML the application marks as trusted (`oxblade::Html`) passes as it is.

## Conditions

### `@istrue`, `@isfalse`

`@istrue` shows its body when the value is set and truthy by PHP's rules: `false`, `0`, `0.0`, `""`, `"0"` and an empty list are falsy, and `null` never matches. `@isfalse` shows its body when the value is set and falsy.

```blade
@istrue(member)
    Welcome back, {{ name }}!
@else
    Please sign in.
@endistrue

@isfalse(active)
    This account is closed.
@endisfalse
```

With a second argument the directive prints that argument instead, when the condition holds:

```blade
@istrue(member, 'Welcome back!')
```

A binding that doesn't exist fails the render, where PHP's `isset()` would be false. The four conditions are also functions for any expression: `@if (istrue(member) && isnotnull(company))`.

### `@isnull`, `@isnotnull`

`@isnull` shows its body when the value is `null`; `@isnotnull` when it isn't. Both take the second argument that is printed instead.

```blade
@isnull(company)
    <p>No company yet.</p>
@endisnull

@isnotnull(company, company)
```

### `@typeof`

`@typeof` compares the type of its first argument with its second, using PHP's `gettype()` names: `boolean`, `integer`, `double`, `string`, `array` and `NULL`. A list and a map are both `array`.

```blade
@typeof(count, 'integer')
    {{ count }} items
@endtypeof
```

### `@routeis`, `@routeisnot`

`@routeis` shows its body when the name of the current route matches its pattern; `@routeisnot` when it doesn't. The pattern follows PHP's `fnmatch()`: `*` stands for any text, `?` for one byte and `[abc]` for one of those bytes, so `é` takes `??`. `@else` works inside both. With the `laravel` feature they match the route that Laravel for Rust publishes for the request.

```blade
@routeis('admin.*')
    <admin-menu />
@endrouteis

@routeisnot('checkout')
    <cart-link />
@endrouteisnot
```

Outside such a request, and for a route without a name, the name is empty: `*` and the empty pattern `''` match it and nothing else, as in PHP.

### `@haserror`

`@haserror` shows its body when the field has a validation message in the default error bag, as Laravel's `MessageBag::has()` decides it: the first message must be something other than the empty string. Several fields all need one, and `@haserror(None)` is true when the bag has any message. In a Laravel for Rust application a `*` in a field name stands for any text, as in `@haserror('user.*')`; in a standalone environment, where oxblade's own error bag stands in, a field name is looked up as written. It doesn't define `message`, unlike Laravel's `@error`, so a variable of that name keeps its value. Without an expression the render fails where the view has an error bag, as PHP's `has()` does; without any it is false.

```blade
@haserror('email')
    <span class="invalid-feedback">{{ error('email') }}</span>
@endhaserror
```

## Assets

### `@mix`

`@mix` prints the tag of a Laravel Mix entry, versioned through `public/mix-manifest.json`. An argument ending in `.css'` prints a stylesheet link; one ending in `.js'` prints a script tag; anything else prints the versioned URL alone, as in PHP. The tag follows the entry: the link needs an entry that ends in `.css`, any other gets the script tag.

```blade
@mix('/css/app.css')
@mix('/js/app.js')
@mix(entry)
```

```html
<link rel="stylesheet" href="/css/app.css?id=def456">
<script src="/js/app.js?id=abc123"></script>
/js/app.js?id=abc123
```

[Getting started](getting-started.md#what-mix-reads) describes the manifest and the `hot` file.

### `@style`

With an argument, `@style` prints a stylesheet link. Without one, it opens a `<style>` element that `@endstyle` closes.

```blade
@style('/css/app.css')

@style
    body { color: {{ color }} }
@endstyle
```

```html
<link rel="stylesheet" href="/css/app.css">

<style>
    body { color: red }
</style>
```

With this package registered, `@style` is always this directive; oxblade's own `@style([...])`, which prints a conditional `style` attribute, is replaced, as Laravel's is by the PHP package.

### `@script`

`@script` does the same for JavaScript: an argument prints a `<script src>` tag, no argument opens a `<script>` element that `@endscript` closes.

```blade
@script('/js/app.js')

@script
    alert('Hello, {{ name }}')
@endscript
```

### `@inline`

`@inline` prints the content of a file from the public directory: inside `<script>` for a `.js` file, inside `<style>` for a `.css` file, and as it is for a `.html` file. A comment with the path comes first.

```blade
@inline('/js/analytics.js')
```

```html
<script>
/* /js/analytics.js */
…content of the file…
</script>
```

The path may be an expression. The file must be UTF-8 text inside the public directory; other extensions, a missing file and a path that leads outside the public directory fail the render. PHP executes PHP code in the file; here it is text.

### `@window`

`@window` assigns a value to a global variable in a `<script>` element. The value is JSON, with `<` and `>` escaped so it cannot end the script element; the name must be a JavaScript identifier. An object with a `__proto__` key has that key written in brackets, so it stays an own property of the object instead of becoming its prototype.

```blade
@window('settings', {locale: locale, user: user.id})
```

```html
<script>
window.settings = {"locale":"en","user":1};
</script>
```

PHP prints a string or a boolean without quotes and fails on a map with more than one entry.

## Layout

### `@pushonce`

`@pushonce` pushes its body to a stack once per render. One argument holds the stack and the group: `@pushonce('js:chart')` pushes to the `js` stack the first time the group `chart` is met; later pushes of the same group are skipped. Print the stack with `@stack('js')`.

```blade
@pushonce('js:chart')
    <script src="/js/chart.js"></script>
@endpushonce
```

It is oxblade's own `@pushonce('js', 'chart')` underneath, which stays available.

### `@repeat`

`@repeat` renders its body the given number of times. `iteration` counts from 0. A fractional count is rounded down and a negative one renders nothing, as PHP's `(int)` cast does.

```blade
@repeat(rating)
    <span class="star">★</span>
@endrepeat
```

`iteration` exists only inside the loop, and a loop inside a loop has its own.

## Text and markup

### `@fa`, `@fas`, `@far`, `@fal`, `@fab`, `@fad`, `@mdi`, `@glyph`, `@bi`

The icon directives print an `<i>` element for an icon font. The first argument is the icon's name, the second an optional extra class; a missing class leaves a space, as in PHP.

```blade
@fa('user', 'large')
@fas('address-book')
@mdi('account')
@bi('at')
```

```html
<i class="fa fa-user large"></i>
<i class="fas fa-address-book "></i>
<i class="mdi mdi-account "></i>
<i class="bi bi-at "></i>
```

Load the stylesheet and font for the icon sets you use.

#### SVG icon prefixes

With the [optional SVG registry](getting-started.md#inline-svg-icons) configured, the same
directives render inline SVGs. Use these prefixes when registering sets in oxblade-icons.

| Directive | Registry prefix | Example lookup |
| --- | --- | --- |
| `@fa`, `@fas` | `fas` | `fas-check` |
| `@far` | `far` | `far-check` |
| `@fab` | `fab` | `fab-github` |
| `@fal` | `fal` | `fal-check` |
| `@fad` | `fad` | `fad-check` |
| `@bi` | `bi` | `bi-check` |
| `@mdi` | `mdi` | `mdi-account` |
| `@glyph` | `glyphicons` | `glyphicons-ok` |

The second argument supplies extra CSS classes as escaped text. Each SVG is decorative
with `aria-hidden="true"` and `focusable="false"`. Place an accessible label on the
surrounding UI when the icon conveys meaning. These directives take only a name and a class.
Missing or invalid names produce an oxblade render error even when the registry defines a fallback.

### `@dataAttributes`

`@dataAttributes` prints one `data-*` attribute per entry of a map or a list, separated by spaces. A list gives numbered names.

```blade
<div @dataAttributes({controller: 'greeting', action: 'hello'})>
<div @dataAttributes([1, 2])>
```

```html
<div data-controller="greeting" data-action="hello">
<div data-0="1" data-1="2">
```

The PHP package's README calls this directive `@data`; the name it registers is `@dataAttributes`.

### `@count`

`@count` prints the number of entries of a list or a map.

```blade
<p>@count(items) emails</p>
```

```html
<p>3 emails</p>
```

### `@nl2br`

`@nl2br` prints its argument with `<br />` before every line break, after escaping it.

```blade
@nl2br(notes)
```

### `@snake`, `@kebab`, `@camel`

`@snake`, `@kebab` and `@camel` print their argument as `snake_case`, `kebab-case` or `camelCase`.

```blade
@snake('fooBar') @kebab('fooBar') @camel('foo_bar')
```

```html
foo_bar foo-bar fooBar
```

## Not available

- `@instanceof` has no equivalent: Rust view data has no classes. It fails the render with a message that says so. Replace it with a field of the view model.
- `@dump` and `@dd` are oxblade's own directives: they print oxblade's format, only in debug renders, and `@dd` stops the render with an error.

## Names of this package

The conditions are functions too: `istrue(value)`, `isfalse(value)`, `isnull(value)`, `isnotnull(value)`, `typeof(value, 'type')`, `routeis(pattern)` and `routeisnot(pattern)` return a boolean in any expression. Names that start with `directives::` are the package's internals; don't use them in templates.
