//! Icon directives with and without a configured SVG registry.
#![allow(clippy::unwrap_used, clippy::expect_used)] // Test code may unwrap.

use oxblade::{engine::Environment, loader::MemoryLoader};

#[test]
fn icon_font_is_the_default() -> oxblade::error::Result<()> {
    let blade = oxblade_directives::register(Environment::builder(MemoryLoader::new()))?.build();
    assert_eq!(
        blade.render_str("@fa('check', 'status-icon') @glyph('ok')", Default::default())?,
        "<i class=\"fa fa-check status-icon\"></i> <i class=\"glyphicons glyphicons-ok \"></i>"
    );
    Ok(())
}

#[cfg(feature = "icons")]
mod svg {
    use super::*;
    use oxblade::{error::ErrorKind, value::Value};
    use oxblade_directives::{Assets, register_with_icons};
    use oxblade_icons::{IconSet, Icons};
    use std::sync::Arc;

    fn icons() -> Arc<Icons> {
        Arc::new(
            Icons::builder()
                .set(
                    IconSet::from_static(
                        "solid",
                        "fas",
                        &[
                            ("check", r#"<svg><path d="M1 0"/></svg>"#),
                            ("small/check", r#"<svg><path d="M1 1"/></svg>"#),
                        ],
                    )
                    .fallback("check"),
                )
                .set(IconSet::from_static(
                    "regular",
                    "far",
                    &[("check", r#"<svg><path d="M2 0"/></svg>"#)],
                ))
                .set(IconSet::from_static(
                    "brands",
                    "fab",
                    &[("check", r#"<svg><path d="M3 0"/></svg>"#)],
                ))
                .set(IconSet::from_static(
                    "light",
                    "fal",
                    &[("check", r#"<svg><path d="M4 0"/></svg>"#)],
                ))
                .set(IconSet::from_static(
                    "duotone",
                    "fad",
                    &[("check", r#"<svg><path d="M5 0"/></svg>"#)],
                ))
                .set(IconSet::from_static(
                    "bootstrap",
                    "bi",
                    &[("check", r#"<svg><path d="M6 0"/></svg>"#)],
                ))
                .set(IconSet::from_static(
                    "material",
                    "mdi",
                    &[("check", r#"<svg><path d="M7 0"/></svg>"#)],
                ))
                .set(IconSet::from_static(
                    "glyphicons",
                    "glyphicons",
                    &[("check", r#"<svg><path d="M8 0"/></svg>"#)],
                ))
                .fallback("fas-check")
                .build()
                .unwrap(),
        )
    }

    #[test]
    fn all_directives_render_decorative_svg() -> oxblade::error::Result<()> {
        let blade =
            register_with_icons(Environment::builder(MemoryLoader::new()), &Assets::new(), icons())?.build();
        for (directive, path) in [
            ("fa", 1),
            ("fas", 1),
            ("far", 2),
            ("fab", 3),
            ("fal", 4),
            ("fad", 5),
            ("bi", 6),
            ("mdi", 7),
            ("glyph", 8),
        ] {
            let html = blade.render_str(
                &format!("@{directive}('check', 'status-icon large')"),
                Default::default(),
            )?;
            assert_eq!(
                html,
                format!(
                    r#"<svg aria-hidden="true" focusable="false" class="status-icon large"><path d="M{path} 0"/></svg>"#
                )
            );
        }
        let html = blade.render_str("@fa('small.check')", Default::default())?;
        assert_eq!(
            html,
            r#"<svg aria-hidden="true" focusable="false"><path d="M1 1"/></svg>"#
        );
        Ok(())
    }

    #[test]
    fn overlapping_prefixes_resolve_exact_directive_set() -> oxblade::error::Result<()> {
        let icons = Arc::new(
            Icons::builder()
                .set(IconSet::from_static(
                    "fa-solid",
                    "fas",
                    &[("circle-check", r#"<svg><circle/></svg>"#)],
                ))
                .set(IconSet::from_static(
                    "fa-solid-circle",
                    "fas-circle",
                    &[("check", r#"<svg><rect/></svg>"#)],
                ))
                .build()
                .unwrap(),
        );
        let blade =
            register_with_icons(Environment::builder(MemoryLoader::new()), &Assets::new(), icons)?.build();
        for template in ["@fa('circle-check')", "@fas('circle-check')"] {
            assert_eq!(
                blade.render_str(template, Default::default())?,
                r#"<svg aria-hidden="true" focusable="false"><circle/></svg>"#,
                "{template}"
            );
        }
        Ok(())
    }

    #[test]
    fn invalid_and_missing_names_fail_even_with_fallbacks() -> oxblade::error::Result<()> {
        let blade =
            register_with_icons(Environment::builder(MemoryLoader::new()), &Assets::new(), icons())?.build();
        for name in [
            "missing",
            "",
            "../check",
            ".check",
            r#"check" onload="alert(1)"#,
            "check<script>",
        ] {
            let data = [("name".into(), Value::string(name))].into_iter().collect();
            let error = blade.render_str("@fa(name)", data).unwrap_err();
            assert!(matches!(error.kind, ErrorKind::Render), "{error}");
            assert!(error.to_string().contains("unknown or invalid icon"), "{error}");
        }
        Ok(())
    }

    #[test]
    fn class_cannot_add_attributes_or_markup() -> oxblade::error::Result<()> {
        let blade =
            register_with_icons(Environment::builder(MemoryLoader::new()), &Assets::new(), icons())?.build();
        let data = [(
            "classes".into(),
            Value::html(r#"x" onload="x"><script>&quot;</script>'"#),
        )]
        .into_iter()
        .collect();
        let html = blade.render_str("@fa('check', classes)", data)?;
        assert_eq!(
            html,
            format!(
                "<svg aria-hidden=\"true\" focusable=\"false\" class=\"{}\"><path d=\"M1 0\"/></svg>",
                oxblade::encode::e(r#"x" onload="x"><script>&quot;</script>'"#)
            )
        );
        assert!(!html.contains("<script>"));
        assert!(!html.contains(r#"" onload=""#));
        Ok(())
    }

    #[cfg(feature = "laravel")]
    #[tokio::test]
    async fn laravel_provider_uses_the_configured_registry() {
        use laravel::{Application, testing::MakesHttpRequests, view::view};
        use oxblade_directives::BladeDirectivesServiceProvider;
        use oxblade_laravel::{BladeEngine, BladeServiceProvider};

        let root = tempfile::tempdir().unwrap();
        let views = root.path().join("resources/views");
        std::fs::create_dir_all(&views).unwrap();
        std::fs::write(views.join("page.blade.html"), "@fa('check', 'status-icon')").unwrap();
        let icons = icons();
        let app = Application::configure()
            .for_testing(root.path())
            .with_config(move |config, _| {
                config.set(Arc::clone(&icons));
            })
            .with_providers(|providers| {
                providers.add(BladeDirectivesServiceProvider::new());
                providers.add(BladeServiceProvider::new(|_| BladeEngine::new()));
            })
            .with_routing(|routing, _| {
                routing.routes(|routes| {
                    routes.get("/", || async { Ok::<_, laravel::Error>(view("page", ())) });
                });
            })
            .create();

        let response = app.get("/").await;
        assert_eq!(response.status().as_u16(), 200, "{}", response.text());
        assert_eq!(
            response.text(),
            r#"<svg aria-hidden="true" focusable="false" class="status-icon"><path d="M1 0"/></svg>"#
        );
    }
}
