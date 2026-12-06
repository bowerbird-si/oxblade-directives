//! Register the directives on an oxblade environment.

use std::sync::Arc;

use oxblade::{
    check::Signature,
    encode::{JsonFlags, e, json},
    engine::EnvironmentBuilder,
    error::Result,
    eval::Helper,
    extend::DirectiveArgs,
    library,
    loader::Loader,
    shape::TypeDesc,
    value::{Arg, Value},
};

use crate::{
    assets::Assets,
    conditions,
    php::{self, fault},
    precompiler,
};

/// Registers every directive, with the default asset settings.
///
/// With these settings `@mix` and `@inline` fail until a public directory is set with
/// [`register_with`]. `@routeis`, `@routeisnot` and `@haserror` read request facts through the
/// Laravel adapter's helpers, so they need a Laravel for Rust application.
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
    let blade = templates(blade)?;
    let blade = printing(blade, &assets)?;
    let blade = tags(blade, &assets)?;
    let blade = blade.helper_with_signature(
        "directives::echo",
        php_echo(),
        Signature::new(vec![TypeDesc::Any], TypeDesc::Text),
    );
    blade
        .directive_fn_with_signature(
            "instanceof",
            |_, _, _| Err(instanceof_error()),
            signature(&[TypeDesc::Any, TypeDesc::Any]),
        )?
        .directive_fn_with_signature("endinstanceof", |_, _, _| Err(instanceof_error()), signature(&[]))
}

/// `@repeat`, and the two-argument `@istrue($v, 'x')` and its siblings: a block around an echo.
fn templates<L: Loader>(
    blade: EnvironmentBuilder<L>,
) -> Result<EnvironmentBuilder<L>> {
    blade
        // PHP's `for ($iteration = 0; $iteration < (int) $n; $iteration++)`.
        .directive("repeat", "@for (iteration in 0..php::intval({0}))")?
        .directive("endrepeat", "@endfor")?
        .directive("directives::istrue", "@istrue({0}){{ directives::echo({1}) }}@endistrue")?
        .directive(
            "directives::isfalse",
            "@isfalse({0}){{ directives::echo({1}) }}@endisfalse",
        )?
        .directive(
            "directives::isnull",
            "@isnull({0}){{ directives::echo({1}) }}@endisnull",
        )?
        .directive(
            "directives::isnotnull",
            "@isnotnull({0}){{ directives::echo({1}) }}@endisnotnull",
        )
}

/// The directives whose output ends in a PHP tag, so the newline after them is dropped.
fn printing<L: Loader>(
    blade: EnvironmentBuilder<L>,
    assets: &Assets,
) -> Result<EnvironmentBuilder<L>> {
    let assets = Arc::new(assets.clone());
    let blade = blade
        .directive_fn_with_signature(
            "mix",
            {
                let assets = Arc::clone(&assets);
                move |args, out, _| {
                    out.escaped(&assets.mix(php::string_arg("@mix", args.values(), 0)?)?)
                }
            },
            signature(&[TypeDesc::String]),
        )?
        .directive_fn_with_signature(
            "dataAttributes",
            |args, out, _| {
                let [value] = args.values() else {
                    return Err(arity("@dataAttributes", "one array", args.values().len()));
                };
                out.raw(&data_attributes(value)?)
            },
            signature(&[TypeDesc::Any]),
        )?
        .directive_fn_with_signature(
            "count",
            |args, out, _| {
                let [value] = args.values() else {
                    return Err(arity("@count", "one list or map", args.values().len()));
                };
                out.raw(&count(value)?.to_string())
            },
            signature(&[TypeDesc::Any]),
        )?
        .directive_fn_with_signature(
            "nl2br",
            |args, out, _| {
                let [value] = args.values() else {
                    return Err(arity("@nl2br", "one value", args.values().len()));
                };
                out.raw(&call("nl2br", Value::string(php::strval(value)?))?.display()?)
            },
            signature(&[TypeDesc::Any]),
        )?;
    ["kebab", "snake", "camel"].into_iter().try_fold(blade, |blade, name| {
        blade.directive_fn_with_signature(
            name,
            move |args, out, _| out.escaped(&case(name, args)?),
            signature(&[TypeDesc::String]),
        )
    })
}

/// The directives whose output ends in HTML, so the newline after them stays.
fn tags<L: Loader>(
    blade: EnvironmentBuilder<L>,
    assets: &Assets,
) -> Result<EnvironmentBuilder<L>> {
    let assets = Arc::new(assets.clone());
    let inline = {
        let assets = Arc::clone(&assets);
        html(move |args| assets.inline(php::string_arg("@inline", args, 0)?))
    };
    let mixtag = {
        let assets = Arc::clone(&assets);
        html(move |args| assets.mix_tag(php::string_arg("@mix", args, 0)?))
    };
    let blade = blade
        .tag("style", &[optional_string()], html(style))?
        .tag("endstyle", &[], html(|_| Ok("</style>".to_owned())))?
        .tag("script", &[optional_string()], html(script))?
        .tag("endscript", &[], html(|_| Ok("</script>".to_owned())))?
        .tag("window", &[TypeDesc::String, TypeDesc::Any], html(window))?
        .tag("inline", &[TypeDesc::String], inline)?
        .tag("directives::mixtag", &[TypeDesc::String], mixtag)?;
    ICONS
        .into_iter()
        .try_fold(blade, |blade, (name, class, prefix)| {
            blade.tag(
                name,
                &[TypeDesc::String, optional_string()],
                html(move |args| icon(name, class, prefix, args)),
            )
        })
}

/// `@fa` and its siblings: the directive, the class of its icon font, and the prefix of its icon
/// names. The Font Awesome variants all use `fa-` names.
const ICONS: [(&str, &str, &str); 9] = [
    ("bi", "bi", "bi"),
    ("fa", "fa", "fa"),
    ("fab", "fab", "fa"),
    ("fad", "fad", "fa"),
    ("fal", "fal", "fa"),
    ("far", "far", "fa"),
    ("fas", "fas", "fa"),
    ("glyph", "glyphicons", "glyphicons"),
    ("mdi", "mdi", "mdi"),
];

/// The directive's parameters; it writes its own output.
fn signature(parameters: &[TypeDesc]) -> Signature {
    Signature::new(parameters.to_vec(), TypeDesc::Null)
}

fn optional_string() -> TypeDesc {
    TypeDesc::Option(Box::new(TypeDesc::String))
}

fn arity(name: &str, expected: &str, count: usize) -> oxblade::error::Error {
    fault(format!("{name} expects {expected}, got {count}"))
}

trait Tags {
    /// Registers a helper-backed directive whose output is HTML, so the newline after it stays.
    fn tag(self, name: &str, parameters: &[TypeDesc], helper: Helper) -> Result<Self>
    where
        Self: Sized;
}

impl<L: Loader> Tags for EnvironmentBuilder<L> {
    fn tag(mut self, name: &str, parameters: &[TypeDesc], helper: Helper) -> Result<Self> {
        self = self.helper_with_signature(
            name,
            helper,
            Signature::new(parameters.to_vec(), TypeDesc::Html),
        );
        self.directive_helper(name, false)
    }
}

/// Wraps a function that returns HTML as a helper whose result is trusted markup.
fn html(
    render: impl Fn(&[Value<'_>]) -> Result<String> + Send + Sync + 'static,
) -> Helper {
    let helper: Helper = Arc::new(move |args| Ok(Value::html(render(args)?)));
    helper
}

/// The error of `@instanceof`, which checks a PHP class; Rust view data has none.
fn instanceof_error() -> oxblade::error::Error {
    fault(
        "@instanceof has no equivalent here: Rust view data has no classes. Replace the check \
         with a field of the view model.",
    )
}

/// PHP's `echo` of a value, as the two-argument `@istrue($v, $x)` prints its second argument.
/// It is the value as a PHP string, so `true` prints `1`, and trusted HTML stays as it is.
fn php_echo() -> Helper {
    let helper: Helper = Arc::new(move |args| {
        let [value] = args else {
            return Err(arity("directives::echo", "one value", args.len()));
        };
        if value.is_trusted_html() {
            return Ok(value.clone());
        }
        Ok(Value::string(php::strval(value)?))
    });
    helper
}

/// PHP's `@style`: a `<style>` opener without an argument, a `<link>` for a path.
fn style(args: &[Value<'_>]) -> Result<String> {
    match args {
        [] => Ok("<style>".to_owned()),
        [path] => Ok(format!(
            "<link rel=\"stylesheet\" href=\"{}\">",
            e(&php::strval(path)?)
        )),
        _ => Err(arity("@style", "no argument or a stylesheet path", args.len())),
    }
}

/// PHP's `@script`: a `<script>` opener without an argument, a `<script src>` for a path.
fn script(args: &[Value<'_>]) -> Result<String> {
    match args {
        [] => Ok("<script>".to_owned()),
        [path] => Ok(format!(
            "<script src=\"{}\"></script>",
            e(&php::strval(path)?)
        )),
        _ => Err(arity("@script", "no argument or a script path", args.len())),
    }
}

/// PHP's `@window('name', value)`: `<script>\nwindow.NAME = …;\n</script>`.
fn window(args: &[Value<'_>]) -> Result<String> {
    let [name, value] = args else {
        return Err(arity("@window", "a name and a value", args.len()));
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
    Ok(format!(
        "<script>\nwindow.{name} = {encoded};\n</script>"
    ))
}

fn is_identifier(name: &str) -> bool {
    let mut bytes = name.bytes();
    bytes
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == b'_' || first == b'$')
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'$')
}

/// PHP's `@fa('name', 'class')`: `<i class="fa fa-name class"></i>`. A missing class leaves the
/// space before it, as in PHP.
fn icon(name: &str, class: &str, prefix: &str, args: &[Value<'_>]) -> Result<String> {
    if args.len() > 2 {
        return Err(arity(name, "an icon name and an optional class", args.len()));
    }
    let text = |index: usize| match args.get(index) {
        Some(value) => php::strval(value),
        None => Ok(String::new()),
    };
    Ok(format!(
        "<i class=\"{class} {prefix}-{} {}\"></i>",
        e(&text(0)?),
        e(&text(1)?)
    ))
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
        _ => {
            return Err(fault(format!(
                "@count expects a list or a map, got {}",
                value.type_name()
            )));
        }
    };
    i64::try_from(size).map_err(|_| fault("@count result is too large"))
}

/// PHP's `@kebab`, `@snake` and `@camel` with the value of their argument.
fn case(name: &str, args: DirectiveArgs<'_, '_>) -> Result<String> {
    let value = args.get(0).map_err(|_| arity(name, "one string", 0))?;
    // The case functions are methods of a string in the template language.
    let converted = library::method(name, &Value::string(php::strval(value)?), Vec::new())
        .ok_or_else(|| fault(format!("{name} is unavailable")))??;
    converted.display()
}

/// Calls a built-in template function.
fn call<'a>(name: &str, value: Value<'a>) -> Result<Value<'a>> {
    library::function(name, vec![Arg::Value(value)])
        .ok_or_else(|| fault(format!("{name} is unavailable")))?
}
