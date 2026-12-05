//! Rust port of appstract/laravel-blade-directives: handy extra Blade directives for oxblade and Laravel for Rust.
//!
//! Upstream: <https://github.com/appstract/laravel-blade-directives>
//!
//! ```
//! assert_eq!(oxblade_directives::version(), env!("CARGO_PKG_VERSION"));
//! ```
#![forbid(unsafe_code)]
#![deny(missing_docs)]

/// The version of this crate.
///
/// ```
/// assert!(!oxblade_directives::version().is_empty());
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
