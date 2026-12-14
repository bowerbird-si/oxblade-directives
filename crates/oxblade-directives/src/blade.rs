//! Register the directives on an oxblade environment.
//!
//! Translated from `appstract/laravel-blade-directives` 1.14.0 (MIT), `src/directives.php`.
//! Each directive's comment names its PHP form.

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

#[cfg(feature = "icons")]
use oxblade_icons::{Attributes, Icons};

use crate::{
    assets::Assets,
    conditions, errors,
    php::{self, fault},
    precompiler, routes,
};

/// Registers every directive, with the default asset settings.
///
/// With these settings `@mix` and `@inline` fail until a public directory is set with
/// [`register_with`]. `@routeis` and `@routeisnot` match the route that the `laravel` feature's
/// adapter publishes; without it they see no route. `@haserror` reads the view's `errors`.
pub fn register<L: Loader>(blade: EnvironmentBuilder<L>) -> Result<EnvironmentBuilder<L>> {
    register_with(blade, &Assets::new())
}

/// Registers every directive. `assets` says where `@mix` and `@inline` read files.
pub fn register_with<L: Loader>(
    blade: EnvironmentBuilder<L>,
    assets: &Assets,
) -> Result<EnvironmentBuilder<L>> {
    register_configured(
        blade,
        assets,
        #[cfg(feature = "icons")]
        None,
    )
}

/// Registers every directive and renders the icon directives as decorative inline SVGs.
///
/// Supply an oxblade-icons registry with the prefixes used by your templates. For example,
/// PHP's `@fa('check')` looks up `fas-check`. The registry's sources must be trusted and
/// provide stable lookups. Missing icons fail the render even if the registry has a fallback.
///
/// ```
/// use std::sync::Arc;
/// use oxblade::{engine::Environment, loader::MemoryLoader};
/// use oxblade_directives::{Assets, register_with_icons};
/// use oxblade_icons::{IconSet, Icons};
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let icons = Icons::builder()
///     .set(IconSet::from_static("solid", "fas", &[("check", "<svg></svg>")]))
///     .build()?;
/// let blade = register_with_icons(
///     Environment::builder(MemoryLoader::new()), &Assets::new(), Arc::new(icons),
/// )?.build();
/// let html = blade.render_str("@fa('check', 'status-icon')", Default::default())?;
/// assert!(html.contains("class=\"status-icon\""));
/// # Ok(())
/// # }
/// ```
#[cfg(feature = "icons")]
pub fn register_with_icons<L: Loader>(
    blade: EnvironmentBuilder<L>,
    assets: &Assets,
    icons: Arc<Icons>,
) -> Result<EnvironmentBuilder<L>> {
    register_configured(blade, assets, Some(icons))
}

fn register_configured<L: Loader>(
    blade: EnvironmentBuilder<L>,
    assets: &Assets,
    #[cfg(feature = "icons")] icons: Option<Arc<Icons>>,
) -> Result<EnvironmentBuilder<L>> {
    let assets = Arc::new(assets.clone());
    let blade = blade.precompiler_with_context(|source, context| {
        // The tags of a registered namespace are component tags, whose attributes the engine
        // reads itself.
        let namespaces: Vec<&str> = context.tag_namespaces().keys().map(String::as_str).collect();
        precompiler::rewrite(source, &namespaces)
    });
    let blade = conditions::register(blade)?;
    let blade = routes::register(blade)?;
    let blade = errors::register(blade);
    let blade = templates(blade)?;
    let blade = printing(blade, &assets)?;
    let blade = tags(
        blade,
        &assets,
        #[cfg(feature = "icons")]
        icons,
    )?;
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
fn templates<L: Loader>(blade: EnvironmentBuilder<L>) -> Result<EnvironmentBuilder<L>> {
    blade
        // PHP's `for ($iteration = 0; $iteration < (int) $n; $iteration++)`.
        .directive("repeat", "@for (iteration in 0..php::intval({0}))")?
        .directive("endrepeat", "@endfor")?
        .directive(
            "directives::istrue",
            "@istrue({0}){{ directives::echo({1}) }}@endistrue",
        )?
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
fn printing<L: Loader>(blade: EnvironmentBuilder<L>, assets: &Assets) -> Result<EnvironmentBuilder<L>> {
    let assets = Arc::new(assets.clone());
    let blade = blade
        .directive_fn_with_signature(
            "mix",
            {
                let assets = Arc::clone(&assets);
                move |args, out, _| {
                    let (path, directory) = mix_arguments("@mix", args.values())?;
                    out.escaped(&assets.mix(path, directory)?)
                }
            },
            signature(&[TypeDesc::String, optional_string()]),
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
    ["kebab", "snake", "camel"]
        .into_iter()
        .try_fold(blade, |blade, name| {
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
    #[cfg(feature = "icons")] icons: Option<Arc<Icons>>,
) -> Result<EnvironmentBuilder<L>> {
    let assets = Arc::new(assets.clone());
    let inline = {
        let assets = Arc::clone(&assets);
        html(move |args| assets.inline(php::string_arg("@inline", args, 0)?))
    };
    let mixtag = {
        let assets = Arc::clone(&assets);
        html(move |args| {
            let (path, directory) = mix_arguments("@mix", args)?;
            assets.mix_tag(path, directory)
        })
    };
    let blade = blade
        .tag("style", &[optional_string()], html(style))?
        .tag("endstyle", &[], html(|_| Ok("</style>".to_owned())))?
        .tag("script", &[optional_string()], html(script))?
        .tag("endscript", &[], html(|_| Ok("</script>".to_owned())))?
        .tag("window", &[TypeDesc::String, TypeDesc::Any], html(window))?
        .tag("inline", &[TypeDesc::String], inline)?
        .tag("directives::mixtag", &[TypeDesc::String], mixtag)?;
    ICONS.into_iter().try_fold(blade, |blade, (name, class, prefix)| {
        #[cfg(feature = "icons")]
        let icons = icons.clone();
        blade.tag(
            name,
            &[TypeDesc::String, optional_string()],
            html(move |args| {
                let (key, extra_class) = icon_arguments(name, args)?;
                #[cfg(feature = "icons")]
                if let Some(icons) = &icons {
                    let svg_prefix = if class == "fa" { "fas" } else { class };
                    return svg_icon(icons, svg_prefix, &key, &extra_class);
                }
                Ok(format!(
                    "<i class=\"{class} {prefix}-{} {}\"></i>",
                    e(&key),
                    e(&extra_class)
                ))
            }),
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
        self = self.helper_with_signature(name, helper, Signature::new(parameters.to_vec(), TypeDesc::Html));
        self.directive_helper(name, false)
    }
}

/// Wraps a function that returns HTML as a helper whose result is trusted markup.
fn html(render: impl Fn(&[Value<'_>]) -> Result<String> + Send + Sync + 'static) -> Helper {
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

/// PHP's `@style`: a `<style>` opener without an argument or with PHP's other empty text `0`,
/// a `<link>` for a path.
fn style(args: &[Value<'_>]) -> Result<String> {
    match args {
        [] | [Value::Int(0)] => Ok("<style>".to_owned()),
        [path] => Ok(format!(
            "<link rel=\"stylesheet\" href=\"{}\">",
            e(&php::strval(path)?)
        )),
        _ => Err(arity("@style", "no argument or a stylesheet path", args.len())),
    }
}

/// PHP's `@script`: a `<script>` opener without an argument or with `0`, a `<script src>` for
/// a path.
fn script(args: &[Value<'_>]) -> Result<String> {
    match args {
        [] | [Value::Int(0)] => Ok("<script>".to_owned()),
        [path] => Ok(format!("<script src=\"{}\"></script>", e(&php::strval(path)?))),
        _ => Err(arity("@script", "no argument or a script path", args.len())),
    }
}

/// Reads `@mix`'s arguments: the entry and, optionally, the manifest directory.
fn mix_arguments<'r, 'a>(name: &str, args: &'r [Value<'a>]) -> Result<(&'r str, &'r str)> {
    let path = php::string_arg(name, args, 0)?;
    let directory = match args.get(1) {
        None | Some(Value::Null) => "",
        Some(_) => php::string_arg(name, args, 1)?,
    };
    Ok((path, directory))
}

/// PHP's `@window('name', value)`: `<script>\nwindow.NAME = …;\n</script>`.
fn window(args: &[Value<'_>]) -> Result<String> {
    let [name, value] = args else {
        return Err(arity("@window", "a name and a value", args.len()));
    };
    let name = php::strval(name)?;
    if !window_name(&name) {
        return Err(fault(format!(
            "@window expects a JavaScript identifier as its name, got {name}"
        )));
    }
    // PHP's `json_encode` flags plus `JSON_HEX_TAG`: a value can't close the `<script>` element.
    let encoded = json(value, Some(JsonFlags::HEX_TAG), None)
        .map_err(|error| fault(format!("@window cannot encode its value: {error}")))?;
    // JavaScript reads a `__proto__` key of an object literal as the object's prototype, not as
    // one of its properties. Written in brackets it is a computed key, and stays what the data
    // has: a property.
    let literal = encoded.replace(PROTO_KEY, COMPUTED_PROTO_KEY);
    Ok(format!("<script>\nwindow.{name} = {literal};\n</script>"))
}

/// How the encoder writes a `__proto__` key, and how JavaScript takes it as an ordinary,
/// computed key instead of the object literal's prototype.
const PROTO_KEY: &str = "\"__proto__\":";
const COMPUTED_PROTO_KEY: &str = "[\"__proto__\"]:";
/// Whether a value can be the left side of `window.NAME = …`: a JavaScript identifier.
pub(crate) fn window_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    bytes
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == b'_' || first == b'$')
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'$')
}

/// PHP's `@fa('name', 'class')`: `<i class="fa fa-name class"></i>`. A missing class leaves the
/// space before it, as in PHP.
fn icon_arguments(name: &str, args: &[Value<'_>]) -> Result<(String, String)> {
    if args.len() > 2 {
        return Err(arity(name, "an icon name and an optional class", args.len()));
    }
    let text = |index: usize| match args.get(index) {
        Some(value) => php::strval(value),
        None => Ok(String::new()),
    };
    Ok((text(0)?, text(1)?))
}

#[cfg(feature = "icons")]
fn svg_icon(icons: &Icons, prefix: &str, key: &str, class: &str) -> Result<String> {
    let name = format!("{prefix}-{key}");
    // Only render exact matches. Icons::svg on its own can substitute a configured fallback.
    if key.is_empty() || !icons.has(&name) {
        return Err(fault(format!("unknown or invalid icon {name:?}")));
    }
    let attributes = Attributes::new().decorative().set("focusable", "false");
    let svg = icons
        .svg(&name, &e(class), attributes)
        .map_err(|error| fault(error.to_string()))?;
    if svg.name() != key {
        return Err(fault(format!("could not resolve icon {name:?}")));
    }
    Ok(svg.to_html())
}

/// The most `@dataAttributes` prints.
const MAX_DATA_ATTRIBUTES: usize = 1_000;

/// PHP's `@dataAttributes(['a' => 1])`: `data-a="1"`, one attribute per entry. As PHP's
/// `(array)` cast does, a value that isn't a list or a map becomes one entry under `0`, and
/// `None` becomes none.
fn data_attributes(value: &Value<'_>) -> Result<String> {
    let entries = match value {
        Value::Null | Value::Json(serde_json::Value::Null) => Vec::new(),
        Value::List(_)
        | Value::Map(_)
        | Value::Object(_)
        | Value::Json(serde_json::Value::Array(_))
        | Value::Json(serde_json::Value::Object(_)) => value
            .entries(MAX_DATA_ATTRIBUTES + 1)
            .map_err(|_| fault("@dataAttributes expects a list or a map"))?,
        _ => vec![(Value::Int(0), value.clone())],
    };
    if entries.len() > MAX_DATA_ATTRIBUTES {
        return Err(fault(format!(
            "@dataAttributes prints at most {MAX_DATA_ATTRIBUTES} attributes"
        )));
    }
    let mut attributes = Vec::with_capacity(entries.len());
    for (key, value) in entries {
        attributes.push(data_attribute(&key, &value)?);
    }
    Ok(attributes.join(" "))
}

/// One attribute of `@dataAttributes`: `data-{key}="{value}"`, with a key that can only be part
/// of an attribute name and a value that is escaped HTML. A list's index is PHP's `0`, `1`, …
/// key.
pub(crate) fn data_attribute(key: &Value<'_>, value: &Value<'_>) -> Result<String> {
    let key = match key.scalar() {
        Value::Int(index) => index.to_string(),
        _ => php::strval(key)?,
    };
    if !data_attribute_name(&key) {
        return Err(fault(format!(
            "@dataAttributes key {key:?} is not a valid attribute name"
        )));
    }
    Ok(format!("data-{key}=\"{}\"", e(&php::strval(value)?)))
}

/// Whether a map key can be part of an HTML attribute name: printable ASCII without a quote,
/// `<`, `>`, `/`, `=`, `&`, a backtick or `*`.
pub(crate) fn data_attribute_name(key: &str) -> bool {
    !key.is_empty()
        && key
            .bytes()
            .all(|byte| byte.is_ascii_graphic() && !b"\"'<>/=`&*".contains(&byte))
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

/// PHP's `@kebab`, `@snake` and `@camel`. PHP converts the directive's source text, quotes
/// included, so a leading capital gets a separator in front of it and `camel` leaves a leading
/// capital alone; converting the value inside quotes gives the same text.
fn case(name: &str, args: DirectiveArgs<'_, '_>) -> Result<String> {
    let value = args.get(0).map_err(|_| arity(name, "one string", 0))?;
    let quoted = format!("'{}'", php::strval(value)?);
    // The case functions are methods of a string in the template language.
    let converted = library::method(name, &Value::string(quoted), Vec::new())
        .ok_or_else(|| fault(format!("{name} is unavailable")))??;
    let text = converted.display()?;
    Ok(text
        .strip_prefix('\'')
        .unwrap_or(&text)
        .strip_suffix('\'')
        .unwrap_or(&text)
        .to_owned())
}

/// Calls a built-in template function.
fn call<'a>(name: &str, value: Value<'a>) -> Result<Value<'a>> {
    library::function(name, vec![Arg::Value(value)]).ok_or_else(|| fault(format!("{name} is unavailable")))?
}

#[cfg(all(test, feature = "icons"))]
mod svg_tests {
    use super::svg_icon;
    use oxblade::error::ErrorKind;
    use oxblade_icons::{IconSet, Icons};

    #[test]
    fn invalid_svg_source_returns_a_render_error() -> oxblade_icons::Result<()> {
        let icons = Icons::builder()
            .set(IconSet::from_static(
                "solid",
                "fas",
                &[("check", "<div>check</div>")],
            ))
            .build()?;
        let result = svg_icon(&icons, "fas", "check", "");
        assert!(matches!(result, Err(error) if matches!(error.kind, ErrorKind::Render)));
        Ok(())
    }
}
