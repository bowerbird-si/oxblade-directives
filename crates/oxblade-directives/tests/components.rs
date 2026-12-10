//! A directive spelled inside a component tag is data: the engine reads a component's
//! attributes itself and compiles no directive there.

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
