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
#[cfg(feature = "laravel")]
mod laravel;
mod php;
mod precompiler;

pub use assets::Assets;
pub use blade::{register, register_with};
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

#[cfg(test)]
mod tests {
    #[test]
    fn version_is_set() {
        assert_eq!(super::version(), env!("CARGO_PKG_VERSION"));
    }
}
