//! Register the directives from a Laravel for Rust service provider.

use std::sync::{Arc, OnceLock};

use ::laravel::{
    config::{Config, Env},
    container::Container,
    foundation::ServiceProvider,
};
use oxblade_laravel::register_blade_extensions;

use crate::{Assets, blade};

/// Registers every directive with a Laravel for Rust application.
///
/// Add this provider and `oxblade_laravel::BladeServiceProvider` to the application. `@mix` and
/// `@inline` read the application's public directory, and a missing Mix entry fails the render
/// when `app.debug` is set, as in Laravel. Laravel's `app.mix_url` and `app.mix_hot_proxy_url`
/// have no setting of their own here: store an [`Assets`] value in the configuration before the
/// providers run, and only its `mix_url` and `mix_hot_proxy_url` are read.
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
pub struct BladeDirectivesServiceProvider {
    /// The message of a failed registration; the boot hook reports it.
    failure: Arc<OnceLock<String>>,
}

impl BladeDirectivesServiceProvider {
    /// Creates the provider.
    pub fn new() -> Self {
        Self::default()
    }
}

impl ServiceProvider for BladeDirectivesServiceProvider {
    fn config(&self, config: &mut Config, _: &Env) {
        let assets = assets_from(config);
        let failure = Arc::clone(&self.failure);
        register_blade_extensions(config, move |blade, _| {
            match blade::register_with(blade, &assets) {
                Ok(blade) => blade,
                Err(error) => {
                    let _ = failure.set(error.to_string());
                    // The application fails to boot below, so this builder never renders.
                    oxblade::engine::Environment::builder(oxblade::loader::MemoryLoader::new())
                }
            }
        });
    }

    async fn boot(&self, _app: &Container) -> laravel::Result<()> {
        match self.failure.get() {
            Some(message) => Err(std::io::Error::other(format!(
                "the Blade directives could not be registered: {message}"
            ))
            .into()),
            None => Ok(()),
        }
    }
}

/// The asset settings of an application: its public directory and debug flag, plus `mix_url` and
/// `mix_hot_proxy_url` from an [`Assets`] value the application stored in the configuration.
fn assets_from(config: &Config) -> Assets {
    let mut assets = Assets::new()
        .public_dir(config.app.public_path(""))
        .debug(config.app.debug);
    if let Some(custom) = config.get::<Assets>() {
        assets = assets
            .mix_url(custom.mix_url.clone())
            .mix_hot_proxy_url(custom.mix_hot_proxy_url.clone());
    }
    assets
}
