//! Rust port of appstract/laravel-blade-directives: handy extra Blade directives for oxblade and
//! Laravel for Rust.
//!
//! Upstream: <https://github.com/appstract/laravel-blade-directives>
//!
//! The directives are the PHP package's, with Rust expressions in place of PHP's: `@istrue(flag)`,
//! `@routeis('admin.*')`, `@mix('/js/app.js')`, `@pushonce('js:chart')`, `@fa('user', 'large')`
//! and the rest. Register them on an oxblade environment with [`register`], or add
//! [`BladeDirectivesServiceProvider`] to a Laravel for Rust application with the `laravel` feature.
//!
//! ```
//! # use oxblade::{engine::Environment, loader::MemoryLoader};
//! # fn main() -> oxblade::error::Result<()> {
//! let blade = oxblade_directives::register(Environment::builder(MemoryLoader::new()))?.build();
//! assert_eq!(
//!     blade.render_str("@istrue(true)on @endistrue\n@fa('user')", Default::default())?,
//!     "on <i class=\"fa fa-user \"></i>"
//! );
//! # Ok(())
//! # }
//! ```
#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod assets;
mod blade;
mod conditions;
mod errors;
mod fnmatch;
#[cfg(feature = "laravel")]
mod laravel;
mod php;
mod precompiler;
mod routes;

pub use assets::Assets;
#[cfg(feature = "icons")]
pub use blade::register_with_icons;
pub use blade::{register, register_with};
#[cfg(feature = "laravel")]
pub use laravel::BladeDirectivesServiceProvider;

/// Hooks for this package's own fuzz targets, behind the `__private` feature. Not part of the
/// public API.
#[cfg(feature = "__private")]
#[doc(hidden)]
pub mod __private {
    /// Rewrites a template's source the way [`crate::register`] makes an environment do.
    pub fn precompile(source: &str) -> String {
        crate::precompiler::rewrite(source, &[])
    }

    /// PHP's `fnmatch()`.
    pub fn fnmatch(pattern: &str, text: &str) -> bool {
        crate::fnmatch::fnmatch(pattern, text)
    }

    /// Laravel's `Str::is()`.
    pub fn str_is(pattern: &str, text: &str) -> bool {
        crate::fnmatch::str_is(pattern, text)
    }

    /// Reads a Mix entry from `public` with Laravel's default Mix settings.
    pub fn mix(public: &std::path::Path, path: &str, directory: &str) -> oxblade::error::Result<String> {
        crate::assets::mix_from(public, &crate::Assets::new(), path, directory)
    }

    /// Reads a file for `@inline` from `public`.
    pub fn inline(public: &std::path::Path, path: &str) -> oxblade::error::Result<String> {
        crate::assets::inline_from(public, path)
    }

    /// The condition behind `@haserror` for the view's `errors` and `form_errors` and the keys,
    /// each given as JSON.
    pub fn has_error(
        errors: &serde_json::Value,
        bags: &serde_json::Value,
        keys: &serde_json::Value,
    ) -> oxblade::error::Result<bool> {
        use oxblade::value::Value;
        crate::errors::has_error(&Value::Json(errors), &Value::Json(bags), &Value::Json(keys))
    }

    /// One attribute of `@dataAttributes`, for a key and a value given as JSON.
    pub fn data_attribute(
        key: &serde_json::Value,
        value: &serde_json::Value,
    ) -> oxblade::error::Result<String> {
        use oxblade::value::Value;
        crate::blade::data_attribute(&Value::Json(key), &Value::Json(value))
    }
}

/// The version of this crate.
///
/// ```
/// assert_eq!(oxblade_directives::version(), env!("CARGO_PKG_VERSION"));
/// ```
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(test)]
mod tests {
    #[test]
    fn version_is_set() {
        assert_eq!(super::version(), env!("CARGO_PKG_VERSION"));
    }
}
