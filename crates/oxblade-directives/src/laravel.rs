//! Register the directives from a Laravel for Rust service provider.

use laravel::{
    config::{Config, Env},
    foundation::ServiceProvider,
};
use oxblade_laravel::try_register_blade_extensions;

use crate::{Assets, blade};

/// Registers every directive with a Laravel for Rust application.
///
/// Add this provider and `oxblade_laravel::BladeServiceProvider` to the application. `@mix` and
/// `@inline` read the application's public directory, and a missing Mix entry fails the render
/// when `app.debug` is set, as in Laravel. Laravel's `app.mix_url` and `app.mix_hot_proxy_url`
/// have no setting of their own here: store an [`Assets`] value in the configuration before the
/// providers boot, and only its `mix_url` and `mix_hot_proxy_url` are read. A registration that
/// fails stops the application's boot with its error.
///
/// With the `icons` feature, store a `std::sync::Arc<oxblade_icons::Icons>` in the
/// application configuration to render decorative SVGs for `@fa` and the other
/// icon directives. Without that setting they render icon-font tags.
///
/// ```no_run
/// use laravel::foundation::Application;
/// use oxblade_directives::BladeDirectivesServiceProvider;
/// use oxblade_laravel::{BladeEngine, BladeServiceProvider};
///
/// # async fn app() -> laravel::Result<Application> {
/// let app = Application::configure()
///     .with_providers(|providers| {
///         providers.add(BladeDirectivesServiceProvider::new());
///         providers.add(BladeServiceProvider::new(|_| BladeEngine::new()));
///     })
///     .create();
/// # Ok(app)
/// # }
/// ```
#[derive(Default)]
pub struct BladeDirectivesServiceProvider;

impl BladeDirectivesServiceProvider {
    /// Creates the provider.
    pub fn new() -> Self {
        Self
    }
}

impl ServiceProvider for BladeDirectivesServiceProvider {
    fn config(&self, config: &mut Config, _: &Env) {
        // The callback runs when the Blade provider boots, with the application's final
        // configuration.
        try_register_blade_extensions(config, |blade, config| {
            let assets = assets_from(config);
            #[cfg(feature = "icons")]
            if let Some(icons) = config.get::<std::sync::Arc<oxblade_icons::Icons>>() {
                return blade::register_with_icons(blade, &assets, icons.clone());
            }
            blade::register_with(blade, &assets)
        });
    }
}

/// The asset settings of an application: its public directory and debug flag, plus `mix_url` and
/// `mix_hot_proxy_url` from an [`Assets`] value the application stored in the configuration.
fn assets_from(config: &Config) -> Assets {
    let assets = Assets::new()
        .public_dir(config.app.public_path(""))
        .debug(config.app.debug);
    match config.get::<Assets>() {
        Some(custom) => assets.mix_settings_from(custom),
        None => assets,
    }
}
