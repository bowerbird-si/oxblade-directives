//! Rust port of appstract/laravel-blade-directives: handy extra Blade directives for oxblade and
//! Laravel for Rust.
//!
//! Upstream: <https://github.com/appstract/laravel-blade-directives>
//!
//! The directives are the PHP package's, with Rust expressions in place of PHP's: `@istrue(flag)`,
//! `@routeis('admin.*')`, `@mix('/js/app.js')`, `@pushonce('js:chart')`, `@fa('user', 'large')`
//! and the rest. Register them on an oxblade environment, or add
//! [`BladeDirectivesServiceProvider`] to a Laravel for Rust application with the `laravel` feature.
//!
//! # fn main() -> oxblade::error::Result<()> {
//! let blade = oxblade_directives::register(Environment::builder(MemoryLoader::new()))?.build();
//! assert_eq!(
//!     blade.render_str("@istrue(true)on@endistrue @fa('user')", Default::default())?,
//!     "on<i class=\"fa fa-user \"></i>"
//! );
//! # Ok(())
//! # }
//! ```
#![forbid(unsafe_code)]
#![deny(missing_docs)]

#[cfg(feature = "blade")]
mod blade;
#[cfg(feature = "blade")]
mod conditions;
#[cfg(feature = "laravel")]
mod laravel;
#[cfg(feature = "blade")]
mod php;
#[cfg(feature = "blade")]
mod precompiler;

mod assets;

#[cfg(feature = "blade")]
pub use blade::{register, register_with};
pub use assets::Assets;
#[cfg(feature = "laravel")]
pub use laravel::BladeDirectivesServiceProvider;

/// The version of this crate.
///
/// ```
/// assert_eq!(oxblade_directives::version(), env!("CARGO_PKG_VERSION"));
/// ```
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[cfg(all(test, feature = "blade"))]
mod tests {
    #[test]
    fn version_is_set() {
        assert_eq!(super::version(), env!("CARGO_PKG_VERSION"));
    }
}
