//! The condition behind `@haserror`, which reads the view's error bag.
//!
//! `appstract/laravel-blade-directives` 1.14.0 (MIT) compiles `@haserror` to
//! `isset($errors) && $errors->has(…)`; the precompiler writes it as an `@if` around this
//! module's helper. The helper follows Laravel 13.45's `MessageBag::has()` and `first()`.

use std::sync::Arc;

use oxblade::{
    check::Signature,
    engine::EnvironmentBuilder,
    error::Result,
    loader::Loader,
    shape::TypeDesc,
    value::{Arg, Value},
};
use serde_json::Value as Json;

use crate::{
    fnmatch,
    php::{self, fault},
    precompiler::HAS_ERROR,
};

/// The most fields of an error bag that `@haserror` reads.
const MAX_FIELDS: usize = 10_000;

/// Registers the helper that the precompiler's `@if` for `@haserror` calls: the view's `errors`
/// and `form_errors`, and the keys to look up.
pub(crate) fn register<L: Loader>(blade: EnvironmentBuilder<L>) -> EnvironmentBuilder<L> {
    blade.helper_with_signature(
        HAS_ERROR,
        Arc::new(|args| {
            let [errors, bags, keys] = args else {
                return Err(fault(format!(
                    "{HAS_ERROR} expects the error bag, its bags and a list of fields, got {}",
                    args.len()
                )));
            };
            Ok(Value::Bool(has_error(errors, bags, keys)?))
        }),
        Signature::new(
            vec![
                TypeDesc::Any,
                TypeDesc::Any,
                TypeDesc::Option(Box::new(TypeDesc::Any)),
            ],
            TypeDesc::Bool,
        ),
    )
}

/// Laravel's `MessageBag::has()` on the default bag: a bag without messages has nothing, a null
/// first key asks for any message, and otherwise every key needs a first message that isn't the
/// empty string. A first key that is a list stands for its items, and a key with `*` names the
/// first field it matches.
pub(crate) fn has_error<'a>(errors: &Value<'a>, bags: &Value<'a>, keys: &Value<'_>) -> Result<bool> {
    if keys.is_null() {
        // The precompiler writes no list for `@haserror` without an expression: PHP's `has()`
        // fails then, with an argument count error.
        return Err(fault(
            "@haserror needs a field, as PHP's has() does: @haserror('email')",
        ));
    }
    let bag = Bag::read(errors, bags)?;
    if bag.first_of_all()?.is_none() {
        // `isEmpty()`: a field without messages doesn't make a bag.
        return Ok(false);
    }
    for (index, key) in keys_of(keys).into_iter().enumerate() {
        let has = if !key.is_null() {
            bag.has(&php::strval(&key)?)?
        } else if index == 0 {
            return bag.any();
        } else {
            // `first(null)`: the first message of the bag.
            bag.first_of_all()?.is_some_and(|message| !message.is_empty())
        };
        if !has {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The view's default error bag, as `@haserror` reads it.
enum Bag<'a> {
    /// Each field with its first message, as data shares the bag.
    Fields(Vec<(String, Option<String>)>),
    /// The engine's own `errors` object, which answers `first()`, `any()` and `all()` but
    /// doesn't list its fields.
    Object(Value<'a>),
}

impl<'a> Bag<'a> {
    /// Reads the default bag from what the view has: Laravel for Rust shares the bags by name
    /// under `form_errors` and the default bag's fields under `errors`; without them the engine
    /// gives `errors` its own object.
    fn read(errors: &Value<'a>, bags: &Value<'a>) -> Result<Self> {
        let map = |value: &Value<'_>| matches!(value, Value::Map(_) | Value::Json(Json::Object(_)));
        // Bags shared under `errors` keep the default one under `default` too.
        let nested = bags
            .field("default")
            .or_else(|| errors.field("default").filter(|bag| map(bag)));
        let source = nested.as_ref().unwrap_or(errors);
        match source {
            fields @ (Value::Map(_) | Value::Json(Json::Object(_))) => {
                let mut list = Vec::new();
                for (key, messages) in fields.entries(MAX_FIELDS).map_err(|_| {
                    fault("@haserror expects the error bag to be a map of fields with its messages")
                })? {
                    list.push((php::strval(&key)?, first_message(&messages)?));
                }
                Ok(Self::Fields(list))
            }
            Value::Object(_) => Ok(Self::Object(errors.clone())),
            Value::Null | Value::Json(Json::Null) if nested.is_none() => Ok(Self::Fields(Vec::new())),
            _ => Err(fault(
                "@haserror expects the error bag to be a map of fields with its messages",
            )),
        }
    }

    /// `any()`: some field has a message.
    fn any(&self) -> Result<bool> {
        match self {
            Self::Fields(fields) => Ok(fields.iter().any(|(_, first)| first.is_some())),
            Self::Object(object) => match call(object, "any", None)? {
                Value::Bool(any) => Ok(any),
                _ => Err(fault("@haserror expects the error bag's any() to give a boolean")),
            },
        }
    }

    /// `first($key) !== ''`, as `has()` reads it.
    fn has(&self, pattern: &str) -> Result<bool> {
        Ok(match self.first(pattern)? {
            First::Null => true,
            First::Message(message) => !message.is_empty(),
        })
    }

    /// `MessageBag::first()` for a key: the first field of that name, else the first field a `*`
    /// pattern matches. The engine's object looks names up as written.
    fn first(&self, pattern: &str) -> Result<First> {
        match self {
            Self::Fields(fields) => Ok(field_first(fields, pattern)),
            Self::Object(object) => {
                let first = call(object, "first", Some(Value::string(pattern.to_owned())))?;
                Ok(match first.as_str() {
                    Some("") | None => First::Message(String::new()),
                    Some(message) => First::Message(message.to_owned()),
                })
            }
        }
    }

    /// `first(null)`: the first message of the bag, or nothing without one.
    fn first_of_all(&self) -> Result<Option<String>> {
        match self {
            Self::Fields(fields) => Ok(fields.iter().find_map(|(_, first)| first.clone())),
            Self::Object(object) => match call(object, "all", None)? {
                Value::List(messages) => Ok(messages
                    .first()
                    .map(|message| php::strval(message))
                    .transpose()?
                    .filter(|message| !message.is_empty())),
                _ => Ok(None),
            },
        }
    }
}

/// What `MessageBag::first()` gives for a key: a message, the empty string, or `null` for a
/// wildcard's field without messages, which isn't the empty string.
enum First {
    Null,
    Message(String),
}

fn field_first(fields: &[(String, Option<String>)], pattern: &str) -> First {
    let named = fields.iter().find(|(name, _)| name == pattern);
    let found = named.or_else(|| {
        pattern
            .contains('*')
            .then(|| fields.iter().find(|(name, _)| fnmatch::str_is(pattern, name)))
            .flatten()
    });
    let Some((_, first)) = found else {
        return First::Message(String::new());
    };
    match first {
        Some(message) => First::Message(message.clone()),
        // A field of that name has the format applied, which gives `''` without a message.
        None if named.is_some() => First::Message(String::new()),
        None => First::Null,
    }
}

/// Calls a method of the engine's error bag object.
fn call<'a>(object: &Value<'a>, name: &str, arg: Option<Value<'a>>) -> Result<Value<'a>> {
    let Value::Object(object) = object else {
        return Err(fault("@haserror expects the error bag to be an object"));
    };
    let args = arg.map(|arg| vec![Arg::Value(arg)]).unwrap_or_default();
    object
        .method(name, args)
        .ok_or_else(|| fault(format!("@haserror expects the error bag to have {name}()")))?
}

/// The keys `has()` reads: the items of a list, with a first item's own items in its place.
fn keys_of<'a>(keys: &Value<'a>) -> Vec<Value<'a>> {
    let items: Vec<Value<'a>> = match keys {
        Value::List(items) => items.clone(),
        Value::Json(Json::Array(items)) => items.iter().map(Value::Json).collect(),
        key => vec![key.clone()],
    };
    let mut keys = Vec::with_capacity(items.len());
    for (index, key) in items.iter().enumerate() {
        match key {
            Value::List(nested) if index == 0 => keys.extend(nested.iter().cloned()),
            Value::Json(Json::Array(nested)) if index == 0 => {
                keys.extend(nested.iter().map(Value::Json));
            }
            key => keys.push(key.clone()),
        }
    }
    keys
}

/// The first message of a field, as `(array) $messages` and `Arr::first()` give it.
fn first_message(messages: &Value<'_>) -> Result<Option<String>> {
    let first = match messages {
        Value::Null | Value::Json(Json::Null) => None,
        Value::List(items) => items.first().cloned(),
        Value::Json(Json::Array(items)) => items.first().map(Value::Json),
        Value::Map(_) | Value::Json(Json::Object(_)) | Value::Object(_) => messages
            .entries(MAX_FIELDS)
            .ok()
            .and_then(|entries| entries.into_iter().next())
            .map(|(_, value)| value),
        value => Some(value.clone()),
    };
    first.map(|value| php::strval(&value)).transpose()
}

#[cfg(test)]
mod tests {
    use oxblade::{engine::Environment, error::Result, loader::MemoryLoader, value::Value};
    use serde_json::{Value as Json, json};

    use super::has_error;

    fn in_data(errors: Json, keys: Json) -> Result<bool> {
        has_error(&Value::Json(&errors), &Value::Null, &Value::Json(&keys))
    }

    #[test]
    fn a_field_needs_a_first_message_that_isn_t_empty() {
        let errors = json!({"email": ["Bad"], "name": ["", "later"], "city": []});
        assert!(in_data(errors.clone(), json!(["email"])).unwrap());
        assert!(!in_data(errors.clone(), json!(["name"])).unwrap());
        assert!(!in_data(errors.clone(), json!(["city"])).unwrap());
        assert!(!in_data(errors.clone(), json!(["phone"])).unwrap());
        // Every key has to have one.
        assert!(!in_data(errors.clone(), json!(["email", "phone"])).unwrap());
        assert!(!in_data(errors, json!(["phone", "email"])).unwrap());
    }

    #[test]
    fn a_null_key_asks_for_any_message() {
        assert!(in_data(json!({"email": ["Bad"]}), json!([null])).unwrap());
        // A message that is the empty string is a message.
        assert!(in_data(json!({"email": [""]}), json!([null])).unwrap());
        assert!(!in_data(json!({"email": []}), json!([null])).unwrap());
        assert!(!in_data(json!({}), json!([null])).unwrap());
        // A bag without messages has nothing, whatever the key.
        assert!(!in_data(json!({"email": []}), json!(["email"])).unwrap());
        // After another key, `first(null)` is the first message of the bag.
        let errors = json!({"phone": ["Bad"], "name": ["", "later"]});
        assert!(in_data(errors.clone(), json!(["phone", null])).unwrap());
        assert!(!in_data(errors, json!(["name", null])).unwrap());
    }

    #[test]
    fn no_error_bag_is_no_error() {
        assert!(!has_error(&Value::Null, &Value::Null, &Value::Json(&json!([null]))).unwrap());
        assert!(!has_error(&Value::Null, &Value::Null, &Value::Json(&json!(["email"]))).unwrap());
        let scalar = json!(" Bad ");
        assert!(
            has_error(
                &Value::Json(&scalar),
                &Value::Null,
                &Value::Json(&json!(["email"]))
            )
            .is_err()
        );
        assert!(!in_data(json!({}), json!(["email"])).unwrap());
    }

    #[test]
    fn a_list_of_keys_stands_for_its_items_and_a_star_for_any_text() {
        let errors = json!({"user.email": ["Bad"], "user.name": ["Bad"]});
        assert!(in_data(errors.clone(), json!([["user.email", "user.name"]])).unwrap());
        assert!(!in_data(errors.clone(), json!([["user.email", "user.phone"]])).unwrap());
        assert!(in_data(errors.clone(), json!(["user.*"])).unwrap());
        assert!(!in_data(errors.clone(), json!(["admin.*"])).unwrap());
        assert!(!in_data(errors, json!(["user.?mail"])).unwrap());
        // The first field a wildcard matches decides.
        assert!(in_data(json!({"a.x": ["Bad"], "a.y": [""]}), json!(["a.*"])).unwrap());
        assert!(!in_data(json!({"a.x": [""], "a.y": ["Bad"]}), json!(["a.*"])).unwrap());
        assert!(!in_data(json!({"a.x": []}), json!(["a.*"])).unwrap());
        assert!(in_data(json!({"a.x": [], "b": ["Bad"]}), json!(["a.*"])).unwrap());
    }

    #[test]
    fn errors_shared_by_bag_read_the_default_bag() {
        let bags = json!({"default": {"email": ["Bad"]}, "login": {"name": ["Bad"]}});
        let errors = json!({"phone": ["Bad"]});
        let has =
            |keys: Json| has_error(&Value::Json(&errors), &Value::Json(&bags), &Value::Json(&keys)).unwrap();
        assert!(has(json!(["email"])));
        assert!(has(json!(["em*"])));
        assert!(!has(json!(["phone"])));
        // Bags under `errors` alone work too, and a field named `default` is a field.
        assert!(in_data(json!({"default": {"email": ["Bad"]}}), json!(["email"])).unwrap());
        assert!(!in_data(json!({"default": ["Bad"]}), json!(["email"])).unwrap());
        assert!(in_data(json!({"default": ["Bad"]}), json!(["default"])).unwrap());
    }

    #[test]
    fn a_field_s_messages_can_be_one_scalar() {
        assert!(in_data(json!({"email": "Bad"}), json!(["email"])).unwrap());
        assert!(in_data(json!({"email": 5}), json!(["email"])).unwrap());
        assert!(!in_data(json!({"email": false}), json!(["email"])).unwrap());
        assert!(!in_data(json!({"email": null}), json!(["email"])).unwrap());
    }

    /// One bag of a request's error bags: each field with its messages.
    fn bag_fields(bag: &Json) -> oxblade::value::ValueMap<'_> {
        bag.as_object()
            .unwrap()
            .iter()
            .map(|(field, messages)| (field.clone(), Value::Json(messages)))
            .collect()
    }

    /// Renders a template with a request that carries error bags and shares no `errors` data:
    /// there `errors` is the engine's own object.
    fn in_request(bags: &Json, template: &str) -> Result<String> {
        let mut loader = MemoryLoader::new();
        loader.insert("page", template);
        let errors = bags
            .as_object()
            .unwrap()
            .iter()
            .map(|(name, bag)| (name.clone(), Value::Map(bag_fields(bag))))
            .collect();
        let request = oxblade::engine::RequestContext::new().with_errors(errors);
        let data = Vec::new().into_iter().collect();
        crate::register(Environment::builder(loader))
            .unwrap()
            .build()
            .render_layers("page", [data], &request, None)
    }

    #[test]
    fn the_engine_s_error_object_is_read_through_its_methods() {
        let bags = json!({"default": {"email": ["Bad"], "name": ["", "later"], "city": []}});
        // The blanks after a directive stay, as in PHP.
        assert_eq!(
            in_request(&bags, "A @haserror('email') H @endhaserror").unwrap(),
            "A  H "
        );
        assert_eq!(
            in_request(&bags, "A @haserror('email') H @else N @endhaserror").unwrap(),
            "A  H "
        );
        assert_eq!(
            in_request(&bags, "A @haserror('name') H @else N @endhaserror").unwrap(),
            "A  N "
        );
        assert_eq!(
            in_request(&bags, "A @haserror(None) H @endhaserror").unwrap(),
            "A  H "
        );
        assert_eq!(
            in_request(&bags, "A @haserror('email', 'name') H @else N @endhaserror").unwrap(),
            "A  N "
        );
        // Without a bag for the request there is nothing.
        assert_eq!(
            in_request(
                &json!({}),
                "A @haserror('email') H @else N @endhaserror @haserror(None) A @else B @endhaserror"
            )
            .unwrap(),
            "A  N   B "
        );
        assert_eq!(
            in_request(
                &json!({"default": {"email": []}}),
                "A @haserror('email') H @else N @endhaserror"
            )
            .unwrap(),
            "A  N "
        );
        // Without a field, PHP's `has()` fails wherever the view has an error bag.
        for template in ["A @haserror H @endhaserror", "A @haserror() H @endhaserror"] {
            let error = in_request(&bags, template).unwrap_err();
            assert!(error.message.contains("@haserror needs a field"), "{error}");
            assert!(in_request(&json!({}), template).is_err());
        }
    }
}
