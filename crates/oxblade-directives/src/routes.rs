//! `@routeis` and `@routeisnot`.
//!
//! Translated from `appstract/laravel-blade-directives` 1.14.0 (MIT), `src/directives.php`:
//! `fnmatch($pattern, Route::currentRouteName())` and its negation.

use std::sync::Arc;

use oxblade::{
    check::Signature, engine::EnvironmentBuilder, error::Result, eval::Helper, loader::Loader,
    shape::TypeDesc, value::Value,
};

use crate::{fnmatch, php};

/// Registers `@routeis` and `@routeisnot` as conditions, with the helpers of the same names.
pub(crate) fn register<L: Loader>(blade: EnvironmentBuilder<L>) -> Result<EnvironmentBuilder<L>> {
    let signature = || Signature::new(vec![TypeDesc::String], TypeDesc::Bool);
    blade
        .helper_with_signature("routeis", route_is(true), signature())
        .condition_helper("routeis")?
        .helper_with_signature("routeisnot", route_is(false), signature())
        .condition_helper("routeisnot")
}

fn route_is(positive: bool) -> Helper {
    Arc::new(move |args| {
        let [pattern] = args else {
            return Err(php::fault(format!(
                "@routeis expects one pattern, got {}",
                args.len()
            )));
        };
        let matched = fnmatch::fnmatch(&php::strval(pattern)?, &current_route_alias());
        Ok(Value::Bool(matched == positive))
    })
}

/// The name of the route being rendered. PHP's `Route::currentRouteName()` is null for a route
/// without a name, which `fnmatch()` reads as an empty string. Without the `laravel` feature no
/// route is published, so it is always empty.
#[cfg(feature = "laravel")]
fn current_route_alias() -> String {
    oxblade_laravel::current_route_alias().unwrap_or_default()
}

#[cfg(not(feature = "laravel"))]
fn current_route_alias() -> String {
    String::new()
}
