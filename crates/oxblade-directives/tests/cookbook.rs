#![cfg(feature = "laravel")]
#![allow(missing_docs, clippy::unwrap_used, clippy::expect_used)] // Test, bench and example code may unwrap.
//! The recipes of `docs/cookbook.md`, rendered here so the page's templates and output stay true.

use std::path::PathBuf;

use laravel::{Application, http::Request, testing::MakesHttpRequests, view::view};
use oxblade_directives::BladeDirectivesServiceProvider;
use oxblade_laravel::{BladeEngine, BladeServiceProvider, share_route_alias};
use serde::Serialize;
use serde_json::json;

/// The view of the first recipe.
const PROFILE: &str = "<h1>{{ name }}</h1>
@istrue(member)
    <p class=\"badge\">@fas('check') Member</p>
@endistrue
@isnull(company)
    <p>No company yet.</p>
@endisnull
@typeof(post_count, 'integer')
    <article @dataAttributes({controller: 'posts', count: post_count})>{{ post_count }} posts</article>
@endtypeof
";

const PROFILE_HTML: &str = "<h1>Ada</h1>
    <p class=\"badge\"><i class=\"fas fa-check \"></i> Member</p>
    <p>No company yet.</p>
    <article data-controller=\"posts\" data-count=\"3\">3 posts</article>
";

/// The view of the second recipe.
const LANDING: &str = "@mix('/css/app.css')
@style
    .hero { background-image: url({{ hero }}) }
@endstyle
@inline('/js/analytics.js')
@mix('/js/app.js')
@script
    window.init({{ flag }});
@endscript
";

const LANDING_HTML: &str = "<link rel=\"stylesheet\" href=\"/css/app.css?id=def456\">
<style>
    .hero { background-image: url(/img/hero.jpg) }
</style>
<script>
/* /js/analytics.js */
console.log(\"analytics\");
</script>
<script src=\"/js/app.js?id=abc123\"></script>
<script>
    window.init(true);
</script>
";

/// The layout and the view of the third recipe.
const LAYOUT: &str = "<!doctype html>
<html>
<body>
@yield('content')
</body>
@stack('js')
</body>
</html>
";

const CHECKOUT: &str = "@extends('layouts.app')
@section('content')
<label for=\"email\">Email</label>
<input id=\"email\" type=\"email\" @haserror('email')aria-invalid=\"true\"@endhaserror>
@haserror('email')
    <span class=\"error\">{{ error('email') }}</span>
@endhaserror
@routeis('checkout.*')
@pushonce('js:checkout')<script src=\"/js/checkout.js\"></script>@endpushonce
@endrouteis
@endsection
";

const CHECKOUT_HTML: &str = "<!doctype html>
<html>
<body>
<label for=\"email\">Email</label>
<input id=\"email\" type=\"email\" aria-invalid=\"true\">
    <span class=\"error\">Enter an email address</span>
</body>
<script src=\"/js/checkout.js\"></script></body>
</html>
";

/// Writes files under a fresh application root and returns the root.
fn prepare(files: &[(&str, &str)]) -> PathBuf {
    let root = tempfile::tempdir().unwrap().keep();
    for (file, text) in files {
        let path = root.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    root
}

async fn assert_page(application: &Application, path: &str, expected: &str) {
    let response = application.get(path).await;
    let html = response.text();
    assert_eq!(response.status().as_u16(), 200, "{html}");
    assert_eq!(html, expected);
}

/// The view model of the first recipe.
#[derive(Serialize)]
struct Profile {
    name: &'static str,
    member: bool,
    company: Option<&'static str>,
    post_count: i64,
}

#[tokio::test]
async fn a_profile_page() {
    let root = prepare(&[("resources/views/profile.blade.html", PROFILE)]);
    let application = Application::configure()
        .for_testing(&root)
        .with_providers(|providers| {
            providers.add(BladeDirectivesServiceProvider::new());
            providers.add(BladeServiceProvider::new(|_| BladeEngine::new()));
        })
        .with_routing(|routing, _| {
            routing.routes(|routes| {
                routes.get("/profile", || async {
                    share_route_alias("profile.show");
                    Ok::<_, laravel::Error>(view(
                        "profile",
                        Profile {
                            name: "Ada",
                            member: true,
                            company: None,
                            post_count: 3,
                        },
                    ))
                });
            });
        })
        .create();
    assert_page(&application, "/profile", PROFILE_HTML).await;
}

#[tokio::test]
async fn versioned_and_inline_assets() {
    let root = prepare(&[
        ("resources/views/landing.blade.html", LANDING),
        (
            "public/mix-manifest.json",
            "{\n  \"/js/app.js\": \"/js/app.js?id=abc123\",\n  \"/css/app.css\": \"/css/app.css?id=def456\"\n}\n",
        ),
        ("public/js/analytics.js", "console.log(\"analytics\");\n"),
    ]);
    let application = Application::configure()
        .for_testing(&root)
        .with_providers(|providers| {
            providers.add(BladeDirectivesServiceProvider::new());
            providers.add(BladeServiceProvider::new(|_| BladeEngine::new()));
        })
        .with_routing(|routing, _| {
            routing.routes(|routes| {
                routes.get("/landing", || async {
                    Ok::<_, laravel::Error>(view(
                        "landing",
                        json!({ "hero": "/img/hero.jpg", "flag": true }),
                    ))
                });
            });
        })
        .create();
    assert_page(&application, "/landing", LANDING_HTML).await;
}

#[tokio::test]
async fn a_checkout_page_with_errors_and_a_page_script() {
    let root = prepare(&[
        ("resources/views/layouts/app.blade.html", LAYOUT),
        ("resources/views/checkout.blade.html", CHECKOUT),
    ]);
    let application = Application::configure()
        .for_testing(&root)
        .with_providers(|providers| {
            providers.add(BladeDirectivesServiceProvider::new());
            providers.add(BladeServiceProvider::new(|_| BladeEngine::new()));
        })
        .with_routing(|routing, _| {
            routing.routes(|routes| {
                routes.get("/checkout", |_: Request| async {
                    share_route_alias("checkout.show");
                    laravel::view::share("errors", json!({ "email": ["Enter an email address"] }));
                    Ok::<_, laravel::Error>(view("checkout", json!(null)))
                });
            });
        })
        .create();
    assert_page(&application, "/checkout", CHECKOUT_HTML).await;
}
