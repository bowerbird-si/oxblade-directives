#![allow(missing_docs, clippy::unwrap_used, clippy::expect_used)] // Test, bench and example code may unwrap.
#![cfg(feature = "laravel")]

// Compares the directives' output with the fixtures PHP generated (`conformance/fixtures`).
//
// A case's `rust` template is rendered here and compared with what PHP rendered for its `php`
// template. Where the port differs on purpose, the case says so: `rust_out` is the port's output,
// `rust_error` a part of its error, a missing `rust` means PHP has no counterpart. Each of those
// names a difference from the README's "Differences from PHP" section.

use std::{path::PathBuf, sync::Arc};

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
    ("mix-tag", "The tag follows the entry"),
    (
        "nested-text",
        "inside an echo or another directive's arguments is text",
    ),
    ("no-classes", "`@instanceof` has no equivalent"),
    ("pushonce-one-argument", "`@pushonce`"),
    ("repeat-scoped", "`@repeat`"),
    ("style-replaces-core", "`@style` replaces"),
    ("template-text", "Templates use Rust expressions"),
    ("window-escaping", "`@window`"),
    ("window-json", "`@window`"),
    ("window-parser", "`@window`"),
    ("window-proto", "`__proto__` stays an own property"),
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
    /// Messages per field, in the order the case lists them.
    #[serde(default, deserialize_with = "messages_per_field")]
    errors: Vec<(String, Vec<String>)>,
    route: Option<String>,
    route_name: Option<String>,
    /// The route has no name, which is not the same as a missing `route_name`.
    #[serde(default)]
    unnamed: bool,
    #[serde(default)]
    debug: bool,
    #[serde(default)]
    public: Json,
    rust_out: Option<String>,
    rust_error: Option<String>,
    /// The class of the exception PHP threw, when the port fails too: both must fail alike.
    php_error: Option<String>,
    difference: Option<String>,
}

/// The cases with no Rust template, and why nothing here can stand in for them.
const NO_RUST: &[(&str, &str)] = &[
    ("conditions/istrue-object", "PHP's truthiness of an object"),
    ("conditions/typeof-object", "PHP names the class of an object"),
    ("debug/dump", "oxblade's own `@dump` prints another format"),
    (
        "debug/dump-two-values",
        "oxblade's own `@dump` prints another format",
    ),
    ("debug/dd", "oxblade's own `@dd` stops the render"),
];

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
            well_formed(group, &case, &outcome);
            (case, outcome)
        })
        .collect()
}

/// Fails unless a case says one thing about the port: its own output or its own error, never
/// both; a difference wherever it departs from PHP; and, where PHP fails, both exception
/// classes.
fn well_formed(group: &str, case: &Case, outcome: &Outcome) {
    let id = &case.id;
    assert!(
        case.rust_out.is_none() || case.rust_error.is_none(),
        "{group}/{id}: rust_out and rust_error exclude each other"
    );
    assert!(
        case.rust.is_some() || (case.rust_out.is_none() && case.rust_error.is_none()),
        "{group}/{id}: rust_out and rust_error need a Rust template"
    );
    if case.rust_out.is_some() || (case.rust_error.is_some() && outcome.error.is_none()) {
        assert!(
            case.difference.is_some(),
            "{group}/{id}: name the difference from PHP"
        );
    }
    match (&case.php_error, &outcome.error) {
        // Where PHP fails too, both fail with the same exception.
        (Some(php_error), Some(error)) => assert_eq!(
            php_error, error,
            "{group}/{id}: PHP failed with {error}, not {php_error}"
        ),
        (Some(_), None) => panic!("{group}/{id}: PHP rendered: drop php_error"),
        (None, Some(error)) if case.rust_error.is_some() => {
            panic!("{group}/{id}: PHP failed with {error}: name that class in php_error")
        }
        // PHP fails where the port renders: `rust_out` and the difference say so.
        (None, Some(_)) => {}
        (None, None) => {}
    }
}

/// Reads a case's `errors` object into its fields in the order it lists them: a wildcard picks
/// the first field of a bag, so the order reaches the template.
fn messages_per_field<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<(String, Vec<String>)>, D::Error> {
    let fields = Json::deserialize(deserializer)?;
    Ok(fields
        .as_object()
        .map(|fields| {
            fields
                .iter()
                .map(|(field, messages)| {
                    (
                        field.clone(),
                        serde_json::from_value(messages.clone()).unwrap_or_default(),
                    )
                })
                .collect()
        })
        .unwrap_or_default())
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
    // Laravel caches each manifest by its path for the life of the process, so a case whose
    // entries are its own reads the manifest of a directory: `manifests` maps one to it.
    if let Some(manifests) = setting("manifests").as_object() {
        for (directory, manifest) in manifests {
            let target = public.join(directory).join("mix-manifest.json");
            std::fs::create_dir_all(target.parent().unwrap()).unwrap();
            std::fs::write(target, format!("{}\n", serde_json::to_string(manifest).unwrap())).unwrap();
        }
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
        assert!(
            NO_RUST
                .iter()
                .any(|(id, _)| *id == format!("{group}/{}", case.id)),
            "{group}/{}: give the case a Rust template, or list it with its reason",
            case.id
        );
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
            // Where PHP fails too, both fail with the same exception.
            if let (Some(php_error), Some(error)) = (&case.php_error, &outcome.error) {
                assert_eq!(
                    php_error, error,
                    "{group}/{}: PHP failed with {error}, not {php_error}",
                    case.id
                );
            }
            // A difference is documented even where PHP fails as well.
            if outcome.error.is_none() || case.difference.is_some() {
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

/// A case's messages per field, as a JSON object in the order the case lists them.
fn error_bag(fields: &[(String, Vec<String>)]) -> Json {
    let mut bag = serde_json::Map::new();
    for (field, messages) in fields {
        bag.insert(field.clone(), json!(messages));
    }
    Json::Object(bag)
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
    let alias = if case.unnamed {
        None
    } else {
        Some(
            case.route_name
                .clone()
                .unwrap_or_else(|| "webshop.checkout".to_owned()),
        )
    };
    let data = Arc::new(case.data.clone());
    let errors = Arc::new(error_bag(&case.errors));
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
                        if !errors.as_object().is_some_and(|fields| fields.is_empty()) {
                            // A wildcard picks the first field in the bag's order.
                            laravel::view::share("errors", errors.as_ref().clone());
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
    let debug = load("debug");
    for (case, outcome) in &debug {
        assert!(case.debug, "debug/{} is not a debug case", case.id);
        documented("debug", case);
        assert!(
            outcome.exit.is_some(),
            "debug/{}: PHP's output is missing",
            case.id
        );
    }
    let outcome = |id: &str| {
        debug
            .iter()
            .find(|(case, _)| case.id == id)
            .map(|(_, outcome)| outcome)
            .unwrap_or_else(|| panic!("debug/{id} is missing"))
    };
    // PHP prints the dump and the page goes on.
    assert_eq!(outcome("dump").exit, Some(0));
    assert!(
        outcome("dump")
            .stdout
            .as_deref()
            .is_some_and(|out| out.ends_with("OUTER A\nB"))
    );
    // `@dd` ends the script before the rest of the page.
    assert_ne!(outcome("dd").exit, Some(0));
    assert!(
        outcome("dd")
            .stdout
            .as_deref()
            .is_some_and(|out| out.ends_with("OUTER A\n"))
    );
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

/// A form that fails validation redirects back with its errors in the session, and the page it
/// returns to reads them through `@haserror`. Nothing is shared by hand here: this is the path a
/// Laravel for Rust application takes.
#[tokio::test]
async fn haserror_reads_the_errors_a_form_flashed_to_the_session() {
    use laravel::testing::MakesHttpRequests;
    use laravel::{http::Redirect, validation::InvalidInput};

    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(root.path().join("resources/views")).unwrap();
    std::fs::write(
        root.path().join("resources/views/page.blade.html"),
        "@haserror('email') H @else N @endhaserror \
         @haserror(None) A @else B @endhaserror \
         @haserror('user.*') U @else V @endhaserror",
    )
    .unwrap();
    let app = Application::configure()
        .for_testing(root.path())
        .with_providers(|providers| {
            providers.add(BladeDirectivesServiceProvider::new());
            providers.add(BladeServiceProvider::new(|_| BladeEngine::new()));
        })
        .with_routing(|routing, _| {
            routing.web(|routes| {
                routes.get(ROUTE, |_: Request| async move {
                    Ok::<_, laravel::Error>(view("page", ()))
                });
                routes.post("/form", |_: Request| async move {
                    let errors = InvalidInput::new()
                        .with("email", "The email field is required.")
                        .with("user.name", "The name field is required.");
                    Ok::<_, laravel::Error>(Redirect::back().with_errors(errors))
                });
            });
        })
        .create();

    // Without errors the page shows its other branches.
    let page = app.get(ROUTE).await;
    assert_eq!(page.status().as_u16(), 200, "{}", page.text());
    assert_eq!(page.text(), "N   B   V ");

    // The test client follows the redirect back and carries the session along.
    let page = app.post("/form").from(ROUTE).follow_redirects().await;
    assert_eq!(page.status().as_u16(), 200, "{}", page.text());
    assert_eq!(page.text(), "H   A   U ");

    // The errors were flashed for one request: the next page has none again.
    let page = app.get(ROUTE).with_cookies_from(&page).await;
    assert_eq!(page.text(), "N   B   V ");
}
