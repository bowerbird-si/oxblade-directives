//! Register the directives on an oxblade environment.

use std::sync::Arc;

use oxblade::{
    check::Signature,
    encode::{JsonFlags, e, json},
    engine::EnvironmentBuilder,
    error::Result,
    eval::Helper,
    extend::DirectiveOutput,
    library,
    loader::Loader,
    shape::TypeDesc,
    value::{Arg, Value},
};

use crate::{
    assets::Assets,
    php::{self, fault},
    precompiler::{self, INTERNAL},
    conditions,
};

/// Registers every directive, with the default asset settings.
///
/// With these settings `@mix` and `@inline` fail until a public directory is set with
/// [`register_with`]. `@routeis`, `@routeisnot` and `@haserror` need the Laravel adapter's
/// helpers, so they work in a Laravel for Rust application.
pub fn register<L: Loader>(blade: EnvironmentBuilder<L>) -> Result<EnvironmentBuilder<L>> {
    register_with(blade, &Assets::new())
}

/// Registers every directive. `assets` says where `@mix` and `@inline` read files.
pub fn register_with<L: Loader>(
    blade: EnvironmentBuilder<L>,
    assets: &Assets,
) -> Result<EnvironmentBuilder<L>> {
    let assets = Arc::new(assets.clone());
    let blade = blade.precompiler(precompiler::rewrite);
    let blade = conditions::register(blade)?;
    blade
        // `@repeat($n)`: PHP's `for ($iteration = 0; $iteration < (int) $n; $iteration++)`.
        .directive("repeat", "@for (iteration in 0..php::intval({0}))")?
        .directive("endrepeat", "@endfor")?
        // The two-argument `@istrue($v, 'x')` and its siblings: a block around an echo.
        .directive("directives::istrue", "@istrue({0}){{ directives::echo({1}) }}@endistrue")?
        .directive("directives::isfalse", "@isfalse({0}){{ directives::echo({1}) }}@endisfalse")?
        .directive("directives::isnull", "@isnull({0}){{ directives::echo({1}) }}@endisnull")?
        .directive(
            "directives::isnotnull",
            "@isnotnull({0}){{ directives::echo({1}) }}@endisnotnull",
        )?
        .directive_fn_with_signature(
            "mix",
            {
                let assets = Arc::clone(&assets);
                move |args, out: &mut DirectiveOutput<'_>, _| {
                    out.escaped(&assets.mix(php::string_arg("@mix", args.values(), 0)?)?)
                }
            },
            signature(&[TypeDesc::String]),
        )?
        .directive_fn_with_signature(
            "dataAttributes",
            |args, out: &mut DirectiveOutput<'_>, _| {
                let [value] = args.values() else {
                    return Err(fault(format!(
                        "@dataAttributes expects one array, got {}",
                        args.values().len()
                    )));
                };
                out.raw(&data_attributes(value)?)
            },
            signature(&[TypeDesc::Any]),
        )?
        .directive_fn_with_signature(
            "count",
            |args, out: &mut DirectiveOutput<'_>, _| {
                let [value] = args.values() else {
                    return Err(fault(format!(
                        "@count expects one list or map, got {}",
                        args.values().len()
                    )));
                };
                out.raw(&count(value)?.to_string())
            },
            signature(&[TypeDesc::Any]),
        )?
        .directive_fn_with_signature(
            "nl2br",
            |args, out: &mut DirectiveOutput<'_>, _| {
                let [value] = args.values() else {
                    return Err(fault(format!(
                        "@nl2br expects one value, got {}",
                        args.values().len()
                    )));
                };
                out.raw(&call("nl2br", Value::string(php::strval(value)?))?.display()?)
            },
            signature(&[TypeDesc::Any]),
        )?
        .directive_fn_with_signature(
            "kebab",
            |args, out: &mut DirectiveOutput<'_>, _| out.escaped(&case("kebab", args)?),
            signature(&[TypeDesc::String]),
        )?
        .directive_fn_with_signature(
            "snake",
            |args, out: &mut DirectiveOutput<'_>, _| out.escaped(&case("snake", args)?),
            signature(&[TypeDesc::String]),
        )?
        .directive_fn_with_signature(
            "camel",
            |args, out: &mut DirectiveOutput<'_>, _| out.escaped(&case("camel", args)?),
            signature(&[TypeDesc::String]),
        )?
        .tag("style", &[optional_string()], style)?
        .tag("endstyle", &[], |_| Ok(Value::html("</style>")))?
        .tag("script", &[optional_string()], script)?
        .tag("endscript", &[], |_| Ok(Value::html("</script>")))?
        .tag("window", &[TypeDesc::String, TypeDesc::Any], window)?
        .tag(
            "inline",
            &[TypeDesc::String],
            {
                let assets = Arc::clone(&assets);
                move |args| {
                    Ok(Value::html(assets.inline(php::string_arg("@inline", args, 0)?)?))
                }
            },
        )?
        .tag(
            "directives::mixtag",
            &[TypeDesc::String],
            {
                let assets = Arc::clone(&assets);
                move |args| Ok(Value::html(assets.mix_tag(php::string_arg("mix_tag", args, 0)?)?))
            },
        )?;
    let blade = blade.helper_with_signature(
        "directives::echo",
        Arc::new(php_echo),
        Signature::new(vec![TypeDesc::Any], TypeDesc::Text),
    );
    let blade = ICONS.into_iter().try_fold(blade, |blade, (name, prefix)| {
        blade.tag(name, &[TypeDesc::String, optional_string()], icon(prefix))
    })?;
    Ok(blade)
}

/// PHP's `echo` of a value, as the two-argument `@istrue($v, $x)` prints its second argument:
/// the value as a string, with explicitly trusted HTML kept as it is.
fn php_echo(args: &[Value<'_>]) -> Result<Value<'_>> {
    let [value] = args else {
        return Err(fault(format!(
            "directives::echo expects one value, got {}",
            args.len()
        )));
    };
    if value.is_trusted_html() {
        return Ok(value.clone());
    }
    Ok(Value::string(php::strval(value)?))
}

/// `@fa` and its siblings, with the class prefix of each icon font.
const ICONS: [(&str, &str); 9] = [
    ("bi", "bi"),
    ("fa", "fa"),
    ("fab", "fab"),
    ("fad", "fad"),
    ("fal", "fal"),
    ("far", "far"),
    ("fas", "fas"),
    ("glyph", "glyphicons"),
    ("mdi", "mdi"),
];

/// The directive's parameters; it writes its own output.
fn signature(parameters: &[TypeDesc]) -> Signature {
    Signature::new(parameters.to_vec(), TypeDesc::Null)
}

fn optional_string() -> TypeDesc {
    TypeDesc::Option(Box::new(TypeDesc::String))
}

trait Tags {
    /// Registers a helper-backed directive whose output is HTML, so the newline after it stays.
    fn tag(
        self,
        name: &str,
        parameters: &[TypeDesc],
        helper: impl Fn(&[Value<'_>]) -> Result<Value<'_>> + Send + Sync + 'static,
    ) -> Result<Self>
    where
        Self: Sized;
}

impl<L: Loader> Tags for EnvironmentBuilder<L> {
    fn tag(
        mut self,
        name: &str,
        parameters: &[TypeDesc],
        helper: impl Fn(&[Value<'_>]) -> Result<Value<'_>> + Send + Sync + 'static,
    ) -> Result<Self> {
        self = self.helper_with_signature(
            name,
            Arc::new(helper),
            Signature::new(parameters.to_vec(), TypeDesc::Html),
        );
        self.directive_helper(name, false)
    }
}

/// PHP's `@style`: a `<link>` for a path, a `<style>` opener without one.
fn style(args: &[Value<'_>]) -> Result<Value<'_>> {
    match args {
        [] => Ok(Value::html("<style>")),
        [path] => Ok(Value::html(format!(
            "<link rel=\"stylesheet\" href=\"{}\">",
            e(&php::strval(path)?)
        ))),
        _ => Err(fault("@style expects no argument or a stylesheet path")),
    }
}

/// PHP's `@script`: a `<script src>` for a path, a `<script>` opener without one.
fn script(args: &[Value<'_>]) -> Result<Value<'_>> {
    match args {
        [] => Ok(Value::html("<script>")),
        [path] => Ok(Value::html(format!(
            "<script src=\"{}\"></script>",
            e(&php::strval(path)?)
        ))),
        _ => Err(fault("@script expects no argument or a script path")),
    }
}

/// PHP's `@window('name', value)`: `<script>\nwindow.NAME = …;\n</script>`.
fn window(args: &[Value<'_>]) -> Result<Value<'_>> {
    let [name, value] = args else {
        return Err(fault(format!(
            "@window expects a name and a value, got {}",
            args.len()
        )));
    };
    let name = php::strval(name)?;
    if !is_identifier(&name) {
        return Err(fault(format!(
            "@window expects a JavaScript identifier as its name, got {name}"
        )));
    }
    // PHP's `json_encode` flags plus `JSON_HEX_TAG`: a value can't close the `<script>` element.
    let encoded = json(value, Some(JsonFlags::HEX_TAG), None)
        .map_err(|error| fault(format!("@window cannot encode its value: {error}")))?;
    Ok(Value::html(format!(
        "<script>\nwindow.{name} = {encoded};\n</script>"
    )))
}

fn is_identifier(name: &str) -> bool {
    let Some(first) = name.bytes().next() else {
        return false;
    };
    first.is_ascii_alphabetic() || first == b'_' || first == b'$'
}

/// PHP's `@fa('name', 'class')`: `<i class="fa fa-name class"></i>`. A missing class leaves the
/// space before it, as in PHP.
fn icon(prefix: &'static str) -> impl Fn(&[Value<'_>]) -> Result<Value<'_>> + Send + Sync {
    move |args| {
        if args.len() > 2 {
            return Err(fault(format!(
                "@{prefix} expects an icon name and an optional class, got {}",
                args.len()
            )));
        }
        let text = |index: usize| match args.get(index) {
            Some(value) => php::strval(value),
            None => Ok(String::new()),
        };
        Ok(Value::html(format!(
            "<i class=\"{prefix} {prefix}-{} {}\"></i>",
            e(&text(0)?),
            e(&text(1)?)
        )))
    }
}

/// The most `@dataAttributes` prints.
const MAX_DATA_ATTRIBUTES: usize = 1_000;

/// PHP's `@dataAttributes(['a' => 1])`: `data-a="1"`, one attribute per entry.
fn data_attributes(value: &Value<'_>) -> Result<String> {
    let mut html = String::new();
    let entries = value
        .entries(MAX_DATA_ATTRIBUTES + 1)
        .map_err(|_| fault("@dataAttributes expects a list or a map"))?;
    if entries.len() > MAX_DATA_ATTRIBUTES {
        return Err(fault(format!(
            "@dataAttributes prints at most {MAX_DATA_ATTRIBUTES} attributes"
        )));
    }
    for (index, (key, value)) in entries.into_iter().enumerate() {
        if index > 0 {
            html.push(' ');
        }
        let key = match key.scalar() {
            Value::Int(index) => index.to_string(),
            _ => php::strval(&key)?,
        };
        if key.is_empty()
            || !key
                .bytes()
                .all(|byte| byte.is_ascii_graphic() && !b"\"'<>/=`&*".contains(&byte))
        {
            return Err(fault(format!(
                "@dataAttributes key {key:?} is not a valid attribute name"
            )));
        }
        html.push_str("data-");
        html.push_str(&key);
        html.push_str("=\"");
        html.push_str(&e(&php::strval(&value)?));
        html.push('"');
    }
    Ok(html)
}

/// PHP's `@count([...])`: the number of entries.
fn count(value: &Value<'_>) -> Result<i64> {
    let size = match value {
        Value::List(items) => items.len(),
        Value::Map(fields) => fields.len(),
        Value::Json(serde_json::Value::Array(items)) => items.len(),
        Value::Json(serde_json::Value::Object(fields)) => fields.len(),
        Value::Object(object) => match object.underlying() {
            Some(value) => return count(value),
            None => 0,
        },
        _ => return Err(fault(format!("@count expects a list or a map, got {}", value.type_name()))),
    };
    i64::try_from(size).map_err(|_| fault("@count result is too large"))
}

/// PHP's `@kebab`, `@snake` and `@camel` with the value of their argument.
fn case(name: &str, args: oxblade::extend::DirectiveArgs<'_, '_>) -> Result<String> {
    call(
        name,
        Value::string(php::strval(php::string_arg("@kebab", args.values(), 0)?)?),
    )?
    .display()
}

/// Calls a built-in template function.
fn call(name: &str, value: Value<'_>) -> Result<Value<'_>> {
    library::function(name, vec![Arg::Value(value)])
        .ok_or_else(|| fault(format!("{name} is unavailable")))?
}
