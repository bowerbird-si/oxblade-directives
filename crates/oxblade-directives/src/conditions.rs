//! The block conditions: `@istrue`, `@isfalse`, `@isnull`, `@isnotnull` and `@typeof`.
//!
//! Each is backed by a helper of the same name, so templates can also call it inside an
//! expression, as in `@if (istrue(flag))`.

use std::sync::Arc;

use oxblade::{
    check::Signature,
    engine::EnvironmentBuilder,
    error::Result,
    loader::Loader,
    shape::TypeDesc,
    value::Value,
};

use crate::php::{self, fault};

type Check = fn(&[Value<'_>]) -> Result<bool>;

trait Conditions {
    /// Registers a condition and the helper of the same name that backs it.
    fn value_condition(
        self,
        name: &str,
        parameters: Vec<TypeDesc>,
        check: Check,
    ) -> Result<Self>
    where
        Self: Sized;
}

impl<L: Loader> Conditions for EnvironmentBuilder<L> {
    fn value_condition(
        mut self,
        name: &str,
        parameters: Vec<TypeDesc>,
        check: Check,
    ) -> Result<Self> {
        self = self.helper_with_signature(
            name,
            Arc::new(move |args| Ok(Value::Bool(check(args)?))),
            Signature::new(parameters, TypeDesc::Bool),
        );
        self.condition_helper(name)
    }
}

pub(crate) fn register<L: Loader>(blade: EnvironmentBuilder<L>) -> Result<EnvironmentBuilder<L>> {
    blade
        .value_condition("istrue", vec![TypeDesc::Any], istrue)?
        .value_condition("isfalse", vec![TypeDesc::Any], isfalse)?
        .value_condition("isnull", vec![TypeDesc::Any], isnull)?
        .value_condition("isnotnull", vec![TypeDesc::Any], isnotnull)?
        .value_condition("typeof", vec![TypeDesc::Any, TypeDesc::Any], type_of)
}

/// PHP's `isset($v) && (bool) $v === true`.
fn istrue(args: &[Value<'_>]) -> Result<bool> {
    let value = single("istrue", args)?;
    Ok(!value.is_null() && php::boolval(value))
}

/// PHP's `isset($v) && (bool) $v === false`: set, and falsy.
fn isfalse(args: &[Value<'_>]) -> Result<bool> {
    let value = single("isfalse", args)?;
    Ok(!value.is_null() && !php::boolval(value))
}

fn isnull(args: &[Value<'_>]) -> Result<bool> {
    Ok(single("isnull", args)?.is_null())
}

fn isnotnull(args: &[Value<'_>]) -> Result<bool> {
    Ok(!single("isnotnull", args)?.is_null())
}

/// PHP's `gettype($v) == $type`.
fn type_of(args: &[Value<'_>]) -> Result<bool> {
    let [value, expected] = args else {
        return Err(fault(format!(
            "typeof expects two arguments, got {}",
            args.len()
        )));
    };
    Ok(php::string_loose_eq(php::gettype(value), expected))
}

fn single<'a>(name: &str, args: &'a [Value<'a>]) -> Result<&'a Value<'a>> {
    let [value] = args else {
        return Err(fault(format!(
            "{name} expects one argument, got {}",
            args.len()
        )));
    };
    Ok(value)
}

#[cfg(test)]
mod tests {
    use oxblade::{
        engine::{Environment, RequestContext},
        loader::MemoryLoader,
    };
    use serde_json::json;

    fn render(template: &str, data: &serde_json::Value) -> String {
        register()
            .render_json("t", data)
            .unwrap_or_else(|error| panic!("{error}"))
    }

    fn register() -> Environment<MemoryLoader> {
        let mut loader = MemoryLoader::new();
        loader.set("t", "");
        Environment::builder(loader)
            .precompiler(crate::precompiler::rewrite)
    }

    #[test]
    fn php_truthiness_decides_istrue_and_isfalse() {
        let cases = [
            (json!(true), "T"),
            (json!(false), "F"),
            (json!(1), "T"),
            (json!(0), "F"),
            (json!(-0.0), "F"),
            (json!("yes"), "T"),
            (json!(""), "F"),
            (json!("0"), "F"),
            (json!(" "), "T"),
            (json!([1]), "T"),
            (json!([]), "F"),
            (json!({"a": 1}), "T"),
            (json!({}), "F"),
        ];
        for (value, expected) in cases {
            let data = json!({ "v": value });
            assert_eq!(
                render("@istrue(v)T@endistrue@isfalse(v)F@endisfalse", &data),
                expected
            );
        }
        for value in [json!(null), json!(null)] {
            assert_eq!(
                render("@istrue(v)T@endistrue@isfalse(v)F@endisfalse", &json!({ "v": value })),
                ""
            );
        }
    }

    #[test]
    fn isnull_and_isnotnull_only_look_at_null() {
        assert_eq!(
            render(
                "@isnull(v)N@endisnull@isnotnull(v)S@endisnotnull",
                &json!({ "v": null })
            ),
            "N"
        );
        assert_eq!(
            render(
                "@isnull(v)N@endisnull@isnotnull(v)S@endisnotnull",
                &json!({ "v": 0 })
            ),
            "S"
        );
    }

    #[test]
    fn typeof_compares_with_php_s_type_names() {
        for (value, name) in [
            (json!(true), "boolean"),
            (json!(1), "integer"),
            (json!(1.5), "double"),
            (json!("x"), "string"),
            (json!([1]), "array"),
            (json!({"a": 1}), "array"),
            (json!(null), "NULL"),
        ] {
            let data = json!({ "x": value, "t": name });
            assert_eq!(render("@typeof(x, t)y@endtypeof", &data), "y");
            let data = json!({ "x": value, "t": "other" });
            assert_eq!(render("@typeof(x, t)y@endtypeof", &data), "");
        }
        // PHP's loose `==`: a truthy right-hand side matches any type name.
        assert_eq!(
            render("@typeof(x, t)y@endtypeof", &json!({ "x": "x", "t": true })),
            "y"
        );
        assert_eq!(
            render("@typeof(x, t)y@endtypeof", &json!({ "x": "x", "t": 1 })),
            ""
        );
    }

    #[test]
    fn conditions_are_helpers_in_expressions() {
        assert_eq!(
            render("{{ if istrue(v) { 'on' } else { 'off' } }}", &json!({ "v": 1 })),
            "on"
        );
    }

    #[test]
    fn wrong_arity_is_a_render_error() {
        let error = register()
            .render_json("t", &json!({ "v": 1 }))
            .and_then(|_| Ok(()))
            .err();
        let mut loader = MemoryLoader::new();
        loader.set("e", "@istrue()");
        let error = Environment::builder(loader)
            .precompiler(crate::precompiler::rewrite)
            .build()
            .render_json("e", &json!({}))
            .unwrap_err();
        assert!(error.message.contains("istrue expects one argument"), "{error}");
        let _ = RequestContext::default();
        let _ = error;
    }
}
