# Cookbook

Complete recipes for the jobs these directives solve in a Laravel for Rust application: a profile page, versioned and inline assets, and a checkout page with validation errors and one script per page.

The recipes assume the package is [installed and its provider registered](getting-started.md#in-a-laravel-for-rust-application). [The test file](../crates/oxblade-directives/tests/cookbook.rs) renders every page here and compares its output, so the templates and the output stay true.

## A profile page

**Goal.** Show a member badge, a notice for a missing company and a post counter, each only when its condition holds.

**Setup.** A route and a typed view model. The model has the fields the template reads, so a missing field is a compile-time or check-time problem, not an empty page.

**Complete code.** The handler and its model:

```rust
use laravel::view::view;
use oxblade_laravel::share_route_alias;
use serde::Serialize;

#[derive(Serialize)]
struct Profile {
    name: String,
    member: bool,
    company: Option<String>,
    post_count: i64,
}

async fn profile() -> laravel::Result<laravel::view::View> {
    share_route_alias("profile.show");
    Ok(view(
        "profile",
        Profile {
            name: "Ada".to_owned(),
            member: true,
            company: None,
            post_count: 3,
        },
    ))
}
```

Register it with `routes.get("/profile", profile)`. The view, `resources/views/profile.blade.html`:

```blade
<h1>{{ name }}</h1>
@istrue(member)
    <p class="badge">@fas('check') Member</p>
@endistrue
@isnull(company)
    <p>No company yet.</p>
@endisnull
@typeof(post_count, 'integer')
    <article @dataAttributes({controller: 'posts', count: post_count})>{{ post_count }} posts</article>
@endtypeof
```

It renders:

```html
<h1>Ada</h1>
    <p class="badge"><i class="fas fa-check "></i> Member</p>
    <p>No company yet.</p>
    <article data-controller="posts" data-count="3">3 posts</article>
```

**How it works and pitfalls.**

- `company` is `Option<String>` in the model. With `None` it reaches the template as `None`, and `@isnull(company)` shows its body. A field that isn't in the model at all fails the render instead, where PHP's `@isnull($company)` was true: add the field.
- A directive that opens a block drops the newline after it, as in PHP Blade. That is why the body keeps its indentation and no blank line appears between the blocks.
- `@dataAttributes` prints the attributes without a leading space: write the space before the directive yourself, as in `<article @dataAttributes(…)`.
- The icon directives only print the `<i>` element. Load the icon font's CSS, or use [oxblade-icons](https://oss.bowerbird.si/oxblade-icons/) for SVG icons without a font.
- The directive drops the newline after it too, so the element is followed directly by ` posts` inside the article.

## Versioned and inline assets

**Goal.** A landing page that loads its versioned stylesheet and script from a Laravel Mix build, adds one page-specific style, and inlines a small analytics script without another request.

**Setup.** Run Mix, so `public/mix-manifest.json` lists the entries, and put the small script in the public directory. A minimal manifest:

```json
{
  "/js/app.js": "/js/app.js?id=abc123",
  "/css/app.css": "/css/app.css?id=def456"
}
```

**Complete code.** The handler passes the page's data:

```rust
use laravel::view::view;
use serde_json::json;

async fn landing() -> laravel::Result<laravel::view::View> {
    Ok(view(
        "landing",
        json!({ "hero": "/img/hero.jpg", "flag": true }),
    ))
}
```

The view, `resources/views/landing.blade.html`, with `public/js/analytics.js` next to the manifest:

```blade
@mix('/css/app.css')
@style
    .hero { background-image: url({{ hero }}) }
@endstyle
@inline('/js/analytics.js')
@mix('/js/app.js')
@script
    window.init({{ flag }});
@endscript
```

It renders:

```html
<link rel="stylesheet" href="/css/app.css?id=def456">
<style>
    .hero { background-image: url(/img/hero.jpg) }
</style>
<script>
/* /js/analytics.js */
console.log("analytics");
</script>
<script src="/js/app.js?id=abc123"></script>
<script>
    window.init(true);
</script>
```

**How it works and pitfalls.**

- `@mix` reads the manifest on every render and prints the tag for a path that ends in `.css'` or `.js'`. Any other argument prints the versioned URL alone, as in PHP.
- An entry missing from the manifest prints the path it was given when `app.debug` is off, and fails the render with `Unable to locate Mix file` when it is on. A missing manifest always fails, with `Mix manifest not found at: …`.
- With a `hot` file in the public directory, `@mix` points at the development server instead, so the same template serves the development build.
- `@inline` prints the file's text between a comment with the path and the closing tag. The file must be UTF-8 text inside the public directory and end in `.html`, `.css` or `.js`; anything else fails the render, where PHP printed nothing for other extensions.
- The paths of `@style`, `@script` and `@mix` are printed escaped. They are still URLs: pass values your application controls.

## A checkout page with errors and one script per page

**Goal.** Mark an invalid field, show its message, and load the checkout script on the checkout routes only, once, even when a partial pushes it again.

**Setup.** A layout with a stack for scripts, `resources/views/layouts/app.blade.html`:

```blade
<!doctype html>
<html>
<body>
@yield('content')
</body>
@stack('js')
</body>
</html>
```

**Complete code.** The handler shares the route's alias and, as the framework does after a failed validation, the error bag:

```rust
use laravel::http::Request;
use laravel::view::view;
use oxblade_laravel::share_route_alias;
use serde_json::json;

async fn checkout(_: Request) -> laravel::Result<laravel::view::View> {
    share_route_alias("checkout.show");
    laravel::view::share("errors", json!({ "email": ["Enter an email address"] }));
    Ok(view("checkout", json!(null)))
}
```

The view, `resources/views/checkout.blade.html`:

```blade
@extends('layouts.app')
@section('content')
<label for="email">Email</label>
<input id="email" type="email" @haserror('email')aria-invalid="true"@endhaserror>
@haserror('email')
    <span class="error">{{ error('email') }}</span>
@endhaserror
@routeis('checkout.*')
@pushonce('js:checkout')<script src="/js/checkout.js"></script>@endpushonce
@endrouteis
@endsection
```

It renders:

```html
<!doctype html>
<html>
<body>
<label for="email">Email</label>
<input id="email" type="email" aria-invalid="true">
    <span class="error">Enter an email address</span>
</body>
<script src="/js/checkout.js"></script></body>
</html>
```

**How it works and pitfalls.**

- `@haserror('email')` is true when the default error bag has a message for the field. It doesn't define `message`, so read the message with oxblade-laravel's `error('email')` helper.
- `@routeis('checkout.*')` compares the route's alias, which is the name you give a route in Laravel for Rust. An `@else` branch works inside it.
- `@pushonce('js:checkout')` is the stack `js` and the group `checkout`. The first push of the group lands on the stack; later ones are skipped. `@stack('js')` prints it where the layout puts it, and drops the newline after it, so `</body>` follows the script directly.
- An `@` directly after a letter, a digit or an underscore is text, not a directive. `@haserror('email')aria-invalid="true"@endhaserror` works because a directive is recognised after `)` or `"`; `true@endhaserror` would not.

## Go on

[Directives](directives.md) has every directive with its output, and [Troubleshooting](troubleshooting.md) lists the errors these pages can produce.
