//! A directive spelled inside a component tag is data: the engine reads a component's
//! attributes itself and compiles no directive there.
#![allow(clippy::unwrap_used, clippy::expect_used)] // Test code may unwrap.

use std::sync::{Arc, Mutex};

use oxblade::{
    attributes::AttributeValue,
    engine::Environment,
    extend::{ComponentContext, Output, PrefixComponentRender},
    loader::MemoryLoader,
};

/// A component that prints what it received as `title` and `note`.
fn card(
    _: &str,
    _: &str,
    cx: &ComponentContext<'_, '_>,
    out: &mut Output,
) -> oxblade::error::Result<PrefixComponentRender> {
    let text = |name: &str| match cx.attributes().get(name) {
        Some(AttributeValue::Text(text)) => text.clone(),
        Some(value) => format!("{value:?}"),
        None => String::new(),
    };
    out.raw(&format!("[title={}|note={}]", text("title"), text("note")))?;
    Ok(PrefixComponentRender::Direct)
}

fn render(template: &str) -> oxblade::error::Result<String> {
    let mut loader = MemoryLoader::new();
    loader.insert("page", template);
    let html = oxblade_directives::register(Environment::builder(loader))?
        .component_prefix("ui", card)
        .build()
        .render_json("page", &serde_json::json!({ "x": 1 }))?;
    Ok(html.to_string())
}

#[test]
fn a_directive_inside_a_component_tag_s_attributes_is_data() {
    let html = render(
        "<x-ui-card :title=\"'@endhaserror'\" note=\"@haserror('email')\" /> \
         A @haserror('email') y @endhaserror B",
    )
    .unwrap();
    assert_eq!(html, "[title=@endhaserror|note=@haserror('email')] A  B");
    // A tag the engine can't read as a component is text, and its directives are compiled.
    assert!(render("<x-ui-card =@haserror('email')>").is_err());
}

/// Renders `template` with a `ui` prefix component that records whether it was asked to render,
/// which is the case exactly when the engine reads a component tag, and what attributes it
/// received. With `package`, the directives of this package are registered first.
fn render_recording(template: &str, namespace: bool, package: bool) -> (bool, String) {
    let mut loader = MemoryLoader::new();
    loader.insert("page", template);
    let builder = Environment::builder(loader);
    let builder = if namespace {
        builder.tag_namespace("wire", "ui").unwrap()
    } else {
        builder
    };
    let builder = if package {
        oxblade_directives::register(builder).unwrap()
    } else {
        builder
    };
    let seen = Arc::new(Mutex::new((false, String::new())));
    let record = Arc::clone(&seen);
    let html = builder
        .component_prefix("ui", move |_, _, cx, out| {
            let mut seen = record.lock().unwrap();
            seen.0 = true;
            seen.1.push_str(&format!("{:?} ", cx.attributes().all()));
            out.raw("<card />")?;
            Ok(PrefixComponentRender::Direct)
        })
        .build()
        .render_json("page", &serde_json::json!({ "x": 1 }));
    let _ = html;
    let seen = seen.lock().unwrap().clone();
    (seen.0, seen.1)
}

#[test]
fn the_precompiler_reads_the_same_component_tags_as_the_engine() {
    // The engine sees the same tags with the directive spelled without its `@`, so that a tag
    // it reads as text still renders.
    let samples = [
        "<x-ui-card note=\"@haserror('a')\" />",
        "<x:ui-card note=\"@haserror('a')\" />",
        "<x-ui-card note='@haserror(\"a\")' />",
        "<x-ui-card t=\"a>b\" note=\"@haserror('a')\" />",
        "<x-ui-card t=\"{{ 1 > 0 }}\" note=\"@haserror('a')\" />",
        "<x-ui-card @class=\"@haserror('a')\" />",
        "<x-ui-card @class=\"p(1 > 0)\" note=\"@haserror('a')\" />",
        "<x-ui-card note=x@haserror('a')>",
        "<x-ui-card\n  note=\"@haserror('a')\"\n/>",
        "<x-ui-card :$note=\"@haserror('a')\" />",
        "<x-ui-card><x-ui-card note=\"@haserror('a')\" /></x-ui-card>",
        "<x-ui-card note=\"@haserror('a')\"",
        "<x-ui-card note=\"@haserror('a')>",
        "<x-ui-card =@haserror('a')>",
        "<x-ui-card note==\"@haserror('a')\">",
        "</x-ui-card @haserror('a')>",
        "</x-ui-card>@haserror('a')",
        "<div note=\"@haserror('a')\"></div>",
        "<x-ui-card note=\"@haserror('a')\" />@haserror('a') y @endhaserror",
        "<x-ui-ca<rd note=\"@haserror('a')\">",
        "<wire:button note=\"@haserror('a')\" />",
    ];
    for namespace in [false, true] {
        for template in samples {
            let plain = template
                .replace("@haserror('a')", "haserror('a')")
                .replace("@endhaserror", "endhaserror");
            let (engine, _) = render_recording(&plain, namespace, false);
            let (package, attributes) = render_recording(template, namespace, true);
            assert_eq!(package, engine, "namespace registered: {namespace}: {template:?}");
            // A component tag is left alone: the directive reaches the component as written.
            assert_eq!(
                attributes.contains("@haserror("),
                package,
                "namespace registered: {namespace}: {template:?}: {attributes}"
            );
        }
    }
}
