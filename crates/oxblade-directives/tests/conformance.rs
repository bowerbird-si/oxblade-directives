#![allow(missing_docs, clippy::unwrap_used, clippy::expect_used)] // Test, bench and example code may unwrap.
#![cfg(feature = "laravel")]

// Compares the directives' output with the fixtures PHP generated (`conformance/fixtures`).
//
// A case's `rust` template is rendered here and compared with what PHP rendered for its `php`
// template. Where the port differs on purpose, the case says so: `rust_out` is the port's output,
// `rust_error` a part of its error, a missing `rust` means PHP has no counterpart. Each of those
// names a difference from the README's "Differences from PHP" section.

use std::{collections::BTreeMap, path::PathBuf, sync::Arc};

use laravel::{Application, http::Request, testing::MakesHttpRequests, view::view};
use oxblade::{engine::Environment, error::Error, loader::MemoryLoader};
use oxblade_directives::{Assets, BladeDirectivesServiceProvider, register_with};
use oxblade_laravel::{BladeEngine, BladeServiceProvider, share_route_alias};
use serde::Deserialize;
use serde_json::{Value as Json, json};

/// Every difference a case may name, with the words the README's "Differences from PHP" section
/// uses for it.
const DIFFERENCES: &[(&str, &str)] = &[
    ("count-maps", "`@count` counts maps"),
    ("debug-directives", "`@dump` and `@dd` are oxblade's"),
    ("escaping", "Printed values are escaped"),
    ("evaluated-arguments", "Arguments are evaluated"),
    ("icon-quotes", "Arguments are evaluated"),
    ("inline-comment", "`@inline`"),
    ("inline-containment", "`@inline`"),
    ("inline-extensions", "`@inline`"),
    ("instanceof", "`@instanceof` has no equivalent"),
    ("missing-binding", "A missing binding is an error"),
    (
        "mix-containment",
        "`@mix` reads its manifest inside the public directory",
    ),
    ("no-classes", "`@instanceof` has no equivalent"),
    ("pushonce-one-argument", "`@pushonce`"),
    ("repeat-scoped", "`@repeat`"),
    ("style-replaces-core", "`@style` replaces"),
    ("template-text", "Templates use Rust expressions"),
    ("window-escaping", "`@window`"),
    ("window-json", "`@window`"),
    ("window-parser", "`@window`"),
];

const ROOT: &str = env!("CARGO_MANIFEST_DIR");
const DEFAULT_MANIFEST: &str =
    r#"{"/js/app.js": "/js/app.js?id=abc123", "/css/app.css": "/css/app.css?id=def456"}"#;

#[derive(Deserialize)]
struct Cases {
    cases: Vec<Case>,
}

#[derive(Deserialize)]
struct Case {
    id: String,
    #[serde(rename = "rust")]
    rust: Option<String>,
    #[serde(default)]
    data: Json,
    #[serde(default)]
    errors: BTreeMap<String, Vec<String>>,
    route: Option<String>,
    route_name: Option<Option<String>>,
    #[serde(default)]
    debug: bool,
    #[serde(default)]
    public: Json,
    rust_out: Option<String>,
    rust_error: Option<String>,
    difference: Option<String>,
}

#[derive(Deserialize)]
struct Fixture {
    cases: Vec<Outcome>,
}

#[derive(Deserialize)]
struct Outcome {
    id: String,
    html: Option<String>,
    error: Option<String>,
    stdout: Option<String>,
    exit: Option<i32>,
}

fn repository() -> PathBuf {
    PathBuf::from(ROOT).join("../..")
}

fn load(group: &str) -> Vec<(Case, Outcome)> {
    let read = |folder: &str| {
        std::fs::read_to_string(repository().join(format!("conformance/{folder}/{group}.json")))
            .unwrap_or_else(|error| panic!("{group}: {error}"))
    };
    let cases: Cases = serde_json::from_str(&read("cases")).unwrap();
    let fixture: Fixture = serde_json::from_str(&read("fixtures")).unwrap();
    assert_eq!(
        cases.cases.len(),
        fixture.cases.len(),
        "{group}: the fixture is stale"
    );
    cases
        .cases
        .into_iter()
        .zip(fixture.cases)
        .map(|(case, outcome)| {
            assert_eq!(case.id, outcome.id, "{group}: cases and fixture disagree");
            (case, outcome)
        })
        .collect()
}

/// Fails unless the README documents the difference the case names.
fn documented(group: &str, case: &Case) {
    let readme = std::fs::read_to_string(repository().join("README.md")).unwrap();
    let difference = case
        .difference
        .as_deref()
        .unwrap_or_else(|| panic!("{group}/{} differs without naming a difference", case.id));
    let (_, words) = DIFFERENCES
        .iter()
        .find(|(id, _)| *id == difference)
        .unwrap_or_else(|| panic!("{group}/{} names an unknown difference {difference}", case.id));
    assert!(
        readme.contains(words),
        "{group}/{}: the README's Differences from PHP must say {words:?}",
        case.id
    );
}

/// The Mix settings a case ran with, for the application configuration.
struct Mix {
    debug: bool,
    url: String,
    hot_proxy_url: String,
}

/// Builds the public directory the PHP case ran with: the fixture files, a Mix manifest and a hot
/// file as the case's `public` settings say.
fn write_public(public: &std::path::Path, settings: &Json) -> (Assets, Mix) {
    let source = repository().join("conformance/php/public");
    for file in ["js/app.js", "css/app.css", "views/head.html", "readme.txt"] {
        let target = public.join(file);
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        std::fs::copy(source.join(file), target).unwrap();
    }
    let setting = |name: &str| settings.get(name).cloned().unwrap_or(Json::Null);
    match setting("manifest") {
        Json::Bool(false) => {}
        manifest if manifest.is_null() => {
            std::fs::write(public.join("mix-manifest.json"), DEFAULT_MANIFEST).unwrap();
        }
        manifest => std::fs::write(
            public.join("mix-manifest.json"),
            format!("{}\n", serde_json::to_string(&manifest).unwrap()),
        )
        .unwrap(),
    }
    if let Some(hot) = setting("hot").as_str() {
        std::fs::write(public.join("hot"), format!("{hot}\n")).unwrap();
    }
    let text = |name: &str| setting(name).as_str().unwrap_or_default().to_owned();
    let mix = Mix {
        debug: setting("app_debug").as_bool().unwrap_or(false),
        url: text("mix_url"),
        hot_proxy_url: text("mix_hot_proxy_url"),
    };
    let assets = Assets::new()
        .public_dir(public)
        .debug(mix.debug)
        .mix_url(&mix.url)
        .mix_hot_proxy_url(&mix.hot_proxy_url);
    (assets, mix)
}

fn render(template: &str, data: &Json, assets: &Assets) -> Result<String, Error> {
    let mut loader = MemoryLoader::new();
    loader.insert("page", template);
    register_with(Environment::builder(loader), assets)
        .unwrap()
        .build()
        .render_json("page", data)
}

/// Compares one case with PHP, under the Laravel adapter when the case has a route.
async fn compare(group: &str, case: &Case, outcome: &Outcome) {
    let Some(template) = &case.rust else {
        documented(group, case);
        return;
    };
    let actual = match &case.route {
        Some(_) => render_route(case).await,
        None => {
            let public = tempfile::tempdir().unwrap();
            let (assets, _) = write_public(public.path(), &case.public);
            render(template, &case.data, &assets).map_err(|error| error.to_string())
        }
    };
    let php = match (&outcome.html, &outcome.error) {
        (Some(html), _) => format!("rendered {html:?}"),
        (None, Some(error)) => format!("failed with {error}"),
        (None, None) => format!("printed {:?}", outcome.stdout),
    };
    match (&case.rust_error, &actual) {
        (Some(expected), Err(error)) => {
            assert!(
                error.contains(expected),
                "{group}/{}: {error} should contain {expected:?}",
                case.id
            );
            if outcome.error.is_none() {
                documented(group, case);
            }
        }
        (Some(expected), Ok(output)) => {
            panic!(
                "{group}/{}: rendered {output:?} where {expected:?} was expected",
                case.id
            )
        }
        (None, Err(error)) => {
            panic!("{group}/{}: PHP {php}; here it failed: {error}", case.id)
        }
        (None, Ok(output)) => match &case.rust_out {
            Some(expected) => {
                assert_eq!(
                    output.as_str(),
                    expected.as_str(),
                    "{group}/{}: the port's own output changed",
                    case.id
                );
                assert!(
                    outcome.html.as_deref() != Some(output.as_str()),
                    "{group}/{}: matches PHP now; drop rust_out and the difference",
                    case.id
                );
                documented(group, case);
            }
            None => assert_eq!(
                Some(output.as_str()),
                outcome.html.as_deref(),
                "{group}/{}: PHP {php}",
                case.id
            ),
        },
    }
}

/// The path of the route every case with a route renders through; the template never sees it.
const ROUTE: &str = "/case";

/// Renders the case's template through a Laravel for Rust route with its alias and errors.
async fn render_route(case: &Case) -> Result<String, String> {
    let root = tempfile::tempdir().unwrap();
    let public = root.path().join("public");
    std::fs::create_dir_all(&public).unwrap();
    let (_, mix) = write_public(&public, &case.public);
    std::fs::create_dir_all(root.path().join("resources/views")).unwrap();
    std::fs::write(
        root.path().join("resources/views/page.blade.html"),
        case.rust.as_deref().unwrap_or_default(),
    )
    .unwrap();
    let alias = match &case.route_name {
        Some(name) => name.clone(),
        None => Some("webshop.checkout".to_owned()),
    };
    let data = Arc::new(case.data.clone());
    let errors = Arc::new(case.errors.clone());
    let app = Application::configure()
        .for_testing(root.path())
        .with_config(move |config, _| {
            config.app.debug = mix.debug;
            let _ = config.set(
                Assets::new()
                    .mix_url(&mix.url)
                    .mix_hot_proxy_url(&mix.hot_proxy_url),
            );
        })
        .with_providers(|providers| {
            providers.add(BladeDirectivesServiceProvider::new());
            providers.add(BladeServiceProvider::new(|_| BladeEngine::new()));
        })
        .with_routing(|routing, _| {
            routing.routes(|routes| {
                routes.get(ROUTE, move |_: Request| {
                    let data = Arc::clone(&data);
                    let errors = Arc::clone(&errors);
                    async move {
                        if let Some(alias) = alias {
                            share_route_alias(&alias);
                        }
                        if !errors.is_empty() {
                            laravel::view::share("errors", json!(errors.as_ref()));
                            // Laravel for Rust shares every bag by name too, under `form_errors`.
                            laravel::view::share("form_errors", json!({ "default": errors.as_ref() }));
                        }
                        Ok::<_, laravel::Error>(view("page", data.as_ref().clone()))
                    }
                });
            });
        })
        .create();
    let response = app.get(ROUTE).await;
    let status = response.status();
    let text = response.text();
    if status.as_u16() == 200 {
        Ok(text)
    } else {
        Err(format!(
            "HTTP {status}: {}",
            text.chars().take(400).collect::<String>()
        ))
    }
}

#[tokio::test]
async fn conditions_match_php() {
    for (case, outcome) in load("conditions") {
        compare("conditions", &case, &outcome).await;
    }
}

#[tokio::test]
async fn html_directives_match_php() {
    for (case, outcome) in load("html") {
        compare("html", &case, &outcome).await;
    }
}

#[tokio::test]
async fn routes_match_php() {
    for (case, outcome) in load("routes") {
        compare("routes", &case, &outcome).await;
    }
}

#[tokio::test]
async fn stacks_and_repeats_match_php() {
    for (case, outcome) in load("stacks") {
        compare("stacks", &case, &outcome).await;
    }
}

#[tokio::test]
async fn text_directives_match_php() {
    for (case, outcome) in load("text") {
        compare("text", &case, &outcome).await;
    }
}

#[tokio::test]
async fn instanceof_is_a_documented_difference() {
    for (case, outcome) in load("instanceof") {
        compare("instanceof", &case, &outcome).await;
    }
}

#[tokio::test]
async fn dump_and_dd_show_php_s_behaviour_and_the_port_s() {
    for (case, outcome) in load("debug") {
        assert!(case.debug, "debug/{} is not a debug case", case.id);
        documented("debug", &case);
        assert!(
            outcome.exit.is_some(),
            "debug/{}: PHP's output is missing",
            case.id
        );
    }
    // PHP prints the dump and, for `@dd`, ends the script. oxblade prints its own format in
    // debug renders only, and `@dd` stops the render with an error.
    let loader = || {
        let mut loader = MemoryLoader::new();
        loader.insert("page", "A\n@dump(x)\nB\n@dd(x)\nC");
        loader
    };
    let quiet = oxblade_directives::register(Environment::builder(loader()))
        .unwrap()
        .build()
        .render_json("page", &json!({ "x": 1 }))
        .unwrap();
    assert_eq!(quiet, "A\nB\nC");
    let debug = oxblade_directives::register(Environment::builder(loader()).debug_directives(true))
        .unwrap()
        .build();
    let error = debug.render_json("page", &json!({ "x": 1 })).unwrap_err();
    assert!(error.message.starts_with("@dd stopped rendering"), "{error}");
    let mut loader = MemoryLoader::new();
    loader.insert("page", "A\n@dump(x)\nB");
    let debug = oxblade_directives::register(Environment::builder(loader).debug_directives(true))
        .unwrap()
        .build();
    let html = debug.render_json("page", &json!({ "x": 1 })).unwrap();
    assert_eq!(html, "A\n<pre class=\"oxblade-dump\">1</pre>B");
}

/// A Laravel for Rust application with the provider: one view that uses every directive renders
/// through a route, and `blade:check` accepts it.
#[tokio::test]
async fn the_provider_registers_every_directive() {
    use laravel::testing::MakesConsoleRequests;

    let root = tempfile::tempdir().unwrap();
    let public = root.path().join("public");
    std::fs::create_dir_all(&public).unwrap();
    write_public(&public, &Json::Null);
    std::fs::create_dir_all(root.path().join("resources/views")).unwrap();
    std::fs::write(
        root.path().join("resources/views/kitchen.blade.html"),
        "@istrue(true)A @endistrue\n\
         @isfalse(false)B @endisfalse\n\
         @isnull(None)C @endisnull\n\
         @isnotnull(1)D @endisnotnull\n\
         @typeof(1, 'integer')E @endtypeof\n\
         @routeis('kitchen.*')F @endrouteis\n\
         @routeisnot('other')G @endrouteisnot\n\
         @haserror('email')H @endhaserror\n\
         @mix('/js/app.js')\n\
         @style('/css/app.css')\n\
         @style body {} @endstyle\n\
         @script('/js/app.js')\n\
         @script let x; @endscript\n\
         @window('settings', {a: 1})\n\
         @inline('/views/head.html')\n\
         @pushonce('js:demo') P @endpushonce\n\
         @stack('js')\n\
         @repeat(2){{ iteration }} @endrepeat\n\
         @dataAttributes({x: 1})\n\
         @count([1, 2])\n\
         @nl2br(\"a\\nb\")\n\
         @snake('fooBar') @kebab('fooBar') @camel('foo bar')\n\
         @fa('user', 'big') @fad('u') @fas('u') @far('u') @fal('u') @fab('u') @mdi('u') @glyph('u') @bi('u')\n\
         @istrue(true, 'yes')@isnull(None, 'no')\n",
    )
    .unwrap();
    let app = Application::configure()
        .for_testing(root.path())
        .with_config(|config, _| config.app.debug = true)
        .with_providers(|providers| {
            providers.add(BladeDirectivesServiceProvider::new());
            providers.add(BladeServiceProvider::new(|_| BladeEngine::new()));
        })
        .with_routing(|routing, _| {
            routing.routes(|routes| {
                routes.get(ROUTE, || async {
                    share_route_alias("kitchen.page");
                    laravel::view::share("errors", json!({ "email": ["Bad"] }));
                    Ok::<_, laravel::Error>(view("kitchen", ()))
                });
            });
        })
        .create();
    let response = app.get(ROUTE).await;
    let html = response.text();
    assert_eq!(response.status().as_u16(), 200, "{html}");
    let expected = "A B C D E F G H \
        <script src=\"/js/app.js?id=abc123\"></script>\n\
        <link rel=\"stylesheet\" href=\"/css/app.css\">\n\
        <style> body {} </style>\n\
        <script src=\"/js/app.js\"></script>\n\
        <script> let x; </script>\n\
        <script>\nwindow.settings = {\"a\":1};\n</script>\n\
        /* /views/head.html */\n<meta charset=\"utf-8\">\n\n P 0 1 data-x=\"1\"2a<br />\nbfoo_bar foo-bar fooBar\
        <i class=\"fa fa-user big\"></i> <i class=\"fad fa-u \"></i> <i class=\"fas fa-u \"></i> \
        <i class=\"far fa-u \"></i> <i class=\"fal fa-u \"></i> <i class=\"fab fa-u \"></i> \
        <i class=\"mdi mdi-u \"></i> <i class=\"glyphicons glyphicons-u \"></i> <i class=\"bi bi-u \"></i>\n\
        yesno";
    assert_eq!(html, expected);
    app.command("blade:check").await.assert_successful();

    // A wrong number of arguments is a finding before deploy, not a failed render.
    std::fs::write(
        root.path().join("resources/views/broken.blade.html"),
        "@typeof(1)x @endtypeof\n",
    )
    .unwrap();
    let report = app.command("blade:check").await;
    report.assert_failed();
    assert!(report.output().contains("typeof"), "{}", report.output());
}
