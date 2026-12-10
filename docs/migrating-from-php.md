# Migrating from PHP

Maps every `appstract/laravel-blade-directives` tag and expression form to oxblade-directives in Laravel for Rust.

The directives keep their names and their output. What changes is the code between the parentheses: PHP expressions become Rust expressions, `$variable` becomes `variable`, and an array literal `['a' => 1]` becomes a map literal `{a: 1}`. `oxblade migrate` rewrites a view's expressions; the table shows what to expect for each directive. Install the package as [Getting started](getting-started.md) describes, then replace the PHP package's provider with `BladeDirectivesServiceProvider`.

## Conditions

Side by side, PHP Blade directive blocks keep the same names while dropping `$` and using map literals:

```blade
{{-- PHP Blade (appstract/laravel-blade-directives) --}}
@istrue($member)
    @window('settings', ['locale' => $locale])
    <div @dataAttributes(['role' => 'member'])>@fas('check')</div>
@endistrue
```

```blade
{{-- oxblade (oxblade-directives) --}}
@istrue(member)
    @window('settings', {locale: locale})
    <div @dataAttributes({role: 'member'})>@fas('check')</div>
@endistrue
```

| PHP | oxblade |
| --- | --- |
| `@istrue($member) … @endistrue` | `@istrue(member) … @endistrue` |
| `@istrue($member, 'Welcome!')` | `@istrue(member, 'Welcome!')` |
| `@isfalse($active) … @endisfalse` | `@isfalse(active) … @endisfalse` |
| `@isnull($company) … @endisnull` | `@isnull(company) … @endisnull` |
| `@isnotnull($company) … @endisnotnull` | `@isnotnull(company) … @endisnotnull` |
| `@typeof($count, 'integer') … @endtypeof` | `@typeof(count, 'integer') … @endtypeof` |
| `@routeis('admin.*') … @endrouteis` | `@routeis('admin.*') … @endrouteis` |
| `@routeisnot('checkout') … @endrouteisnot` | `@routeisnot('checkout') … @endrouteisnot` |
| `@haserror('email') … @endhaserror`, `@haserror(null) … @endhaserror` | `@haserror('email') … @endhaserror`, `@haserror(None) … @endhaserror` |
| `@instanceof($user, App\Models\User) … @endinstanceof` | none: add a boolean field to the view model |

A variable that the view doesn't receive fails the render here, where `@istrue($missing)` was false in PHP. `@routeis` patterns match as PHP's `fnmatch()` does, byte by byte, and a route without a name has the empty name, which `*` and `''` match.

## Assets

| PHP | oxblade |
| --- | --- |
| `@mix('/js/app.js')` | `@mix('/js/app.js')` |
| `@mix($entry)` | `@mix(entry)` |
| `@style('/css/app.css')` | `@style('/css/app.css')` |
| `@style … @endstyle` | `@style … @endstyle` |
| `@style(asset('/css/app.css'))` | `@style(asset('/css/app.css'))`: works here; PHP printed the call as text |
| `@script('/js/app.js')` | `@script('/js/app.js')` |
| `@script … @endscript` | `@script … @endscript` |
| `@window('settings', ['locale' => $locale])` | `@window('settings', {locale: locale})` |
| `@window('settings', ['a' => 1, 'b' => 2])` | `@window('settings', {a: 1, b: 2})`: works here; PHP failed to parse it |
| `@inline('/js/analytics.js')` | `@inline('/js/analytics.js')` |
| `@inline($path)` | `@inline(path)`: works here; PHP printed nothing |

`@style([...])`, Laravel's conditional `style` attribute, is replaced by this package in PHP and here alike. `@window` always writes JSON: a string value becomes `"abc"` where PHP printed `abc`. `@inline` reads the file as text and only from inside the public directory.

## Layout, text and markup

| PHP | oxblade |
| --- | --- |
| `@pushonce('js:chart') … @endpushonce` | `@pushonce('js:chart') … @endpushonce` |
| `@repeat(3) … @endrepeat` | `@repeat(3) … @endrepeat` |
| `Iteration #{{ $iteration }}` | `Iteration #{{ iteration }}` |
| `@fa('user', 'large')` | `@fa('user', 'large')` |
| `@fa($icon, 'large')` | `@fa(icon, 'large')`: works here; PHP printed `fa fa-$icon` |
| `@dataAttributes(['testing' => 123])` | `@dataAttributes({testing: 123})` |
| `@count([1, 2, 3])` | `@count([1, 2, 3])` |
| `@count($items)` | `@count(items)`: works here; PHP failed |
| `@nl2br($notes)` | `@nl2br(notes)`; the input is escaped here, where PHP printed it raw |
| `@snake('fooBar')` | `@snake('fooBar')` |
| `@snake($name)` | `@snake(name)`: converts here; PHP printed the name unchanged |
| `@kebab('fooBar')`, `@camel('foo_bar')` | the same |
| `@dump($user)`, `@dd($user)` | the same names, with oxblade's own output |

A nested `@repeat` works here, and `iteration` doesn't exist after the loop. Printed values are HTML-escaped here, where the PHP package printed them raw. [Directives](directives.md) shows each directive's output, and the [README](https://github.com/bowerbird-si/oxblade-directives#differences-from-php) lists every difference with its reason.
