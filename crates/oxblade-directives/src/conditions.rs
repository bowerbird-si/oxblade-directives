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
    let [value] = args else {
        return Err(arity("istrue", args.len()));
    };
    Ok(!value.is_null() && php::boolval(value))
}

/// PHP's `isset($v) && (bool) $v === false`: set, and falsy.
fn isfalse(args: &[Value<'_>]) -> Result<bool> {
    let [value] = args else {
        return Err(arity("isfalse", args.len()));
    };
    Ok(!value.is_null() && !php::boolval(value))
}

/// PHP's `is_null($v)`.
fn isnull(args: &[Value<'_>]) -> Result<bool> {
    let [value] = args else {
        return Err(arity("isnull", args.len()));
    };
    Ok(value.is_null())
}

/// PHP's `! is_null($v)`.
fn isnotnull(args: &[Value<'_>]) -> Result<bool> {
    let [value] = args else {
        return Err(arity("isnotnull", args.len()));
    };
    Ok(!value.is_null())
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

fn arity(name: &str, count: usize) -> oxblade::error::Error {
    fault(format!("{name} expects one argument, got {count}"))
}

#[cfg(test)]
mod tests {
    use oxblade::{engine::Environment, loader::MemoryLoader};
    use serde_json::json;

    /// Renders `template`; a `@` must follow a space or a bracket, as in Blade.
    fn render(template: &str, data: serde_json::Value) -> String {
        let mut loader = MemoryLoader::new();
        loader.insert("t", template);
        let env = crate::register(Environment::builder(loader)).unwrap().build();
        env.render_json("t", &data).unwrap().trim().to_owned()
    }

    #[test]
    fn php_truthiness_decides_istrue_and_isfalse() {
        for (value, expected) in [
            (json!(true), "T"),
            (json!(1), "T"),
            (json!(0), "F"),
            (json!(-0.0), "F"),
            (json!("yes"), "T"),
            (json!("0"), "F"),
            (json!(" "), "T"),
            (json!([1]), "T"),
            (json!([]), "F"),
            (json!({"a": 1}), "T"),
            (json!({}), "F"),
            (json!(""), "F"),
        ] {
            let template = "@istrue(v)T @endistrue @isfalse(v)F @endisfalse";
            assert_eq!(render(template, json!({ "v": value })), expected);
        }
        let template = "@istrue(v)T @endistrue @isfalse(v)F @endisfalse";
        assert_eq!(render(template, json!({ "v": null })), "");
    }

    #[test]
    fn isnull_and_isnotnull_only_look_at_null() {
        let template = "@isnull(v)N @endisnull @isnotnull(v)S @endisnotnull";
        assert_eq!(render(template, json!({ "v": null })), "N");
        assert_eq!(render(template, json!({ "v": 0 })), "S");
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
            let template = "@typeof(x, t)y @endtypeof";
            let data = json!({ "x": value, "t": name });
            assert_eq!(render(template, data), "y");
            let data = json!({ "x": value, "t": "other" });
            assert_eq!(render(template, data), "");
        }
        // PHP's loose `==`: a truthy right-hand side matches any type name.
        assert_eq!(render("@typeof(x, t)y @endtypeof", json!({ "x": 1, "t": true })), "y");
        assert_eq!(render("@typeof(x, t)y @endtypeof", json!({ "x": 1, "t": 1 })), "");
    }

    #[test]
    fn the_inline_form_echoes_only_when_the_condition_holds() {
        let template = "@istrue(v, text)@isfalse(v, text)@isnull(v, text)@isnotnull(v, text)";
        assert_eq!(render(template, json!({ "v": 1, "text": "<b>" })), "&lt;b&gt;&lt;b&gt;");
        assert_eq!(render(template, json!({ "v": null, "text": "x" })), "x");
        // The operand isn't evaluated on the false branch.
        assert_eq!(render("@istrue(false, missing)", json!({})), "");
    }

    #[test]
    fn the_inline_echo_prints_php_strings() {
        assert_eq!(render("@istrue(true, flag)", json!({ "flag": true })), "1");
        assert_eq!(render("@istrue(true, flag)", json!({ "flag": false })), "");
        assert_eq!(render("@istrue(true, price)", json!({ "price": 1.0 })), "1");
    }

    #[test]
    fn conditions_are_helpers_in_expressions() {
        assert_eq!(
            render("{{ if istrue(v) { 1 } else { 0 } }}", json!({ "v": 1 })),
            "1"
        );
    }

    #[test]
    fn wrong_arity_and_missing_bindings_are_render_errors() {
        let mut loader = MemoryLoader::new();
        loader.insert("arity", "@istrue()x @endistrue");
        loader.insert("missing", "@istrue(undefined)x @endistrue");
        let env = crate::register(Environment::builder(loader)).unwrap().build();
        let error = env.render_json("arity", &json!({})).unwrap_err();
        assert!(error.message.contains("istrue expects one argument"), "{error}");
        let error = env.render_json("missing", &json!({})).unwrap_err();
        assert!(error.message.contains("undefined variable"), "{error}");
    }
}
