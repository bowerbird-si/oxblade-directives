//! The files and URLs behind `@mix` and `@inline`.
//!
//! Both read from Laravel's public directory. `mix` follows Laravel 13.45's `Mix` class: a `hot`
//! file points at the development server, `mix-manifest.json` maps each entry to its versioned
//! path, and `app.mix_url` prefixes the result.

use std::{
    fs,
    path::{Path, PathBuf},
};

use oxblade::error::{Error, ErrorKind, Result};
use serde_json::Value as Json;

/// The largest file `@inline` reads.
const MAX_INLINE_BYTES: u64 = 32 * 1024 * 1024;

/// Where `@mix` and `@inline` read files, and Laravel's Mix settings.
///
/// With the `laravel` feature, the service provider fills `public_dir` and `debug` from the
/// application configuration. Set the others for a Mix build served from another host.
///
/// ```
/// use oxblade_directives::Assets;
///
/// let assets = Assets::new().public_dir("public").mix_url("https://cdn.example.com");
/// ```
#[derive(Clone, Debug, Default)]
pub struct Assets {
    public_dir: Option<PathBuf>,
    debug: bool,
    mix_url: String,
    mix_hot_proxy_url: String,
}

impl Assets {
    /// Settings with no public directory: `@mix` and `@inline` fail until one is set.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the directory `@mix` and `@inline` read, Laravel's `public_path()`.
    pub fn public_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.public_dir = Some(dir.into());
        self
    }

    /// Sets Laravel's `app.debug`: a Mix entry that is missing fails the render instead of
    /// returning its path.
    pub fn debug(mut self, enabled: bool) -> Self {
        self.debug = enabled;
        self
    }

    /// Sets Laravel's `app.mix_url`, the prefix of versioned Mix URLs.
    pub fn mix_url(mut self, url: impl Into<String>) -> Self {
        self.mix_url = url.into();
        self
    }

    /// Sets Laravel's `app.mix_hot_proxy_url`, which replaces the URL in the hot file when set.
    pub fn mix_hot_proxy_url(mut self, url: impl Into<String>) -> Self {
        self.mix_hot_proxy_url = url.into();
        self
    }

    /// Returns `self` with `mix_url` and `mix_hot_proxy_url` taken from `other`.
    #[cfg(feature = "laravel")]
    pub(crate) fn mix_settings_from(self, other: &Assets) -> Self {
        Self {
            mix_url: other.mix_url.clone(),
            mix_hot_proxy_url: other.mix_hot_proxy_url.clone(),
            ..self
        }
    }

    fn directory(&self) -> Result<&Path> {
        self.public_dir
            .as_deref()
            .ok_or_else(|| fault("@mix and @inline need a public directory"))
    }

    /// Laravel's `mix($path)`: the versioned URL of a Mix entry.
    pub(crate) fn mix(&self, path: &str) -> Result<String> {
        let path = if path.starts_with('/') {
            path.to_owned()
        } else {
            format!("/{path}")
        };
        let public = self.directory()?;
        let hot = public.join("hot");
        if hot.is_file() {
            let url = fs::read_to_string(&hot).map_err(|_| fault("@mix cannot read the hot file"))?;
            return Ok(self.hot_url(&url, &path));
        }
        let manifest = public.join("mix-manifest.json");
        let invalid = |what: &str| fault(format!("Mix manifest {what} at: {}", manifest.display()));
        let text = fs::read_to_string(&manifest).map_err(|_| invalid("not found"))?;
        let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
        let manifest: Json = serde_json::from_str(text).map_err(|_| invalid("is not valid JSON"))?;
        match manifest.get(&path) {
            Some(Json::String(url)) => Ok(format!("{}{url}", self.mix_url)),
            Some(_) => Err(fault(format!("Mix file is not a string: {path}."))),
            None if self.debug => Err(fault(format!("Unable to locate Mix file: {path}."))),
            None => Ok(path),
        }
    }

    fn hot_url(&self, url: &str, path: &str) -> String {
        if !self.mix_hot_proxy_url.is_empty() {
            return format!("{}{path}", self.mix_hot_proxy_url);
        }
        let url = php_rtrim(url);
        match url.split_once(':') {
            // Laravel keeps the URL scheme-relative: `http://localhost:8080` gives `//localhost:8080`.
            Some(("http" | "https", rest)) => format!("{rest}{path}"),
            _ => format!("//localhost:8080{path}"),
        }
    }

    /// The stylesheet or script tag of a Mix entry, as `@mix` prints it for a path ending in
    /// `.css` or `.js`.
    pub(crate) fn mix_tag(&self, path: &str) -> Result<String> {
        let url = oxblade::encode::e(&self.mix(path)?);
        Ok(if path.ends_with(".css") {
            format!("<link rel=\"stylesheet\" href=\"{url}\">")
        } else {
            format!("<script src=\"{url}\"></script>")
        })
    }

    /// The text of a public `.html`, `.css` or `.js` file, wrapped for its type.
    pub(crate) fn inline(&self, path: &str) -> Result<String> {
        let public = self.directory()?;
        let reject = |what: &str| fault(format!("@inline {what}: {path}"));
        let root = fs::canonicalize(public).map_err(|_| {
            fault(format!(
                "@inline cannot read the public directory {}",
                public.display()
            ))
        })?;
        let file = fs::canonicalize(public.join(path.trim_start_matches('/')))
            .map_err(|_| reject("cannot read the file"))?;
        if !file.starts_with(&root) {
            return Err(reject("reads files inside the public directory only"));
        }
        if fs::metadata(&file)
            .map_err(|_| reject("cannot read the file"))?
            .len()
            > MAX_INLINE_BYTES
        {
            return Err(reject("file is too large"));
        }
        let bytes = fs::read(&file).map_err(|_| reject("cannot read the file"))?;
        let content = String::from_utf8(bytes).map_err(|_| reject("reads UTF-8 text only"))?;
        let comment = format!("/* {path} */\n");
        Ok(match file.extension().and_then(|extension| extension.to_str()) {
            Some("js") => format!("<script>\n{comment}{content}</script>"),
            Some("css") => format!("<style>\n{comment}{content}</style>"),
            Some("html") => format!("{comment}{content}"),
            _ => return Err(reject("supports .html, .css and .js files only")),
        })
    }
}

fn fault(message: impl Into<String>) -> Error {
    Error::new(ErrorKind::Render, message, None)
}

/// PHP's `rtrim()` with its default characters.
fn php_rtrim(text: &str) -> &str {
    text.trim_end_matches([' ', '\t', '\n', '\r', '\0', '\x0b'])
}

#[cfg(test)]
mod tests {
    use super::Assets;

    fn public(files: &[(&str, &str)]) -> (tempfile::TempDir, Assets) {
        let dir = tempfile::tempdir().unwrap();
        for (name, text) in files {
            let path = dir.path().join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        let assets = Assets::new().public_dir(dir.path());
        (dir, assets)
    }

    const MANIFEST: &str =
        r#"{"/js/app.js": "/js/app.js?id=abc123", "/css/app.css": "/css/app.css?id=def456"}"#;

    #[test]
    fn mix_reads_the_manifest_and_prefixes_the_url() {
        let (_dir, assets) = public(&[("mix-manifest.json", MANIFEST)]);
        assert_eq!(assets.mix("/js/app.js").unwrap(), "/js/app.js?id=abc123");
        assert_eq!(assets.mix("css/app.css").unwrap(), "/css/app.css?id=def456");
        let (_dir, assets) = public(&[("mix-manifest.json", MANIFEST)]);
        let assets = assets.mix_url("https://cdn.example.com");
        assert_eq!(
            assets.mix("/js/app.js").unwrap(),
            "https://cdn.example.com/js/app.js?id=abc123"
        );
    }

    #[test]
    fn mix_returns_a_missing_entry_unless_debug_makes_it_fail() {
        let (_dir, assets) = public(&[("mix-manifest.json", MANIFEST)]);
        assert_eq!(assets.mix("/js/nope.js").unwrap(), "/js/nope.js");
        let error = assets.debug(true).mix("/js/nope.js").unwrap_err();
        assert_eq!(error.message, "Unable to locate Mix file: /js/nope.js.");
    }

    #[test]
    fn mix_without_a_manifest_fails_like_laravel() {
        let (_dir, assets) = public(&[]);
        let error = assets.mix("/js/app.js").unwrap_err();
        assert!(error.message.starts_with("Mix manifest not found at:"), "{error}");
        let (_dir, assets) = public(&[("mix-manifest.json", "{")]);
        let error = assets.mix("/js/app.js").unwrap_err();
        assert!(
            error.message.starts_with("Mix manifest is not valid JSON at:"),
            "{error}"
        );
        let error = Assets::new().mix("/js/app.js").unwrap_err();
        assert_eq!(error.message, "@mix and @inline need a public directory");
    }

    #[test]
    fn a_hot_file_points_at_the_development_server() {
        let (_dir, assets) = public(&[("hot", "http://localhost:8080\n")]);
        assert_eq!(assets.mix("/js/app.js").unwrap(), "//localhost:8080/js/app.js");
        let (_dir, assets) = public(&[("hot", "other")]);
        assert_eq!(assets.mix("/js/app.js").unwrap(), "//localhost:8080/js/app.js");
        let (_dir, assets) = public(&[("hot", "http://localhost:8080\n")]);
        let assets = assets.mix_hot_proxy_url("https://proxy.test");
        assert_eq!(assets.mix("/js/app.js").unwrap(), "https://proxy.test/js/app.js");
    }

    #[test]
    fn mix_tag_prints_the_tag_of_the_entry_s_type() {
        let (_dir, assets) = public(&[("mix-manifest.json", MANIFEST)]);
        assert_eq!(
            assets.mix_tag("/css/app.css").unwrap(),
            "<link rel=\"stylesheet\" href=\"/css/app.css?id=def456\">"
        );
        assert_eq!(
            assets.mix_tag("/js/app.js").unwrap(),
            "<script src=\"/js/app.js?id=abc123\"></script>"
        );
    }

    #[test]
    fn inline_wraps_the_file_for_its_type() {
        let (_dir, assets) = public(&[
            ("js/app.js", "console.log(1);\n"),
            ("css/app.css", "body{}\n"),
            ("views/head.html", "<meta>\n"),
        ]);
        assert_eq!(
            assets.inline("/js/app.js").unwrap(),
            "<script>\n/* /js/app.js */\nconsole.log(1);\n</script>"
        );
        assert_eq!(
            assets.inline("/css/app.css").unwrap(),
            "<style>\n/* /css/app.css */\nbody{}\n</style>"
        );
        assert_eq!(
            assets.inline("/views/head.html").unwrap(),
            "/* /views/head.html */\n<meta>\n"
        );
    }

    #[test]
    fn inline_refuses_what_it_should_not_print() {
        let (dir, assets) = public(&[("js/app.js", "x"), ("readme.txt", "x")]);
        assert_eq!(
            assets.inline("/nope.js").unwrap_err().message,
            "@inline cannot read the file: /nope.js"
        );
        assert_eq!(
            assets.inline("/readme.txt").unwrap_err().message,
            "@inline supports .html, .css and .js files only: /readme.txt"
        );
        assert_eq!(
            assets.inline("../secret.txt").unwrap_err().message,
            "@inline cannot read the file: ../secret.txt"
        );
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("secret.js"), "x").unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(outside.path().join("secret.js"), dir.path().join("link.js")).unwrap();
            assert_eq!(
                assets.inline("/link.js").unwrap_err().message,
                "@inline reads files inside the public directory only: /link.js"
            );
        }
        let error = Assets::new().inline("/js/app.js").unwrap_err();
        assert_eq!(error.message, "@mix and @inline need a public directory");
    }
}
