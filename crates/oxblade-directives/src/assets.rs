//! The files and URLs behind `@mix` and `@inline`.
//!
//! Both read from Laravel's public directory. `mix` follows Laravel 13.45's `Mix` class: a `hot`
//! file points at the development server, `mix-manifest.json` maps each entry to its versioned
//! path, and `app.mix_url` prefixes the result.
//!
//! Translated from `appstract/laravel-blade-directives` 1.14.0 (MIT), `src/directives.php`, with
//! Laravel's `Illuminate\Foundation\Mix` as the model for the manifest.

use std::{
    fmt,
    fs::{self, File, OpenOptions},
    io::{self, Read},
    path::{Component, Path, PathBuf},
};

use oxblade::{
    error::{Error, ErrorKind, Result},
    value::Value,
};
use serde_json::Value as Json;

use crate::php;

/// The largest file `@inline` reads, and the largest `hot` file and Mix manifest `@mix` reads.
const MAX_INLINE_BYTES: u64 = 32 * 1024 * 1024;
const MAX_HOT_BYTES: u64 = 64 * 1024;
const MAX_MANIFEST_BYTES: u64 = 4 * 1024 * 1024;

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

    /// Laravel's `mix($path, $manifestDirectory)`: the versioned URL of a Mix entry.
    pub(crate) fn mix(&self, path: &str, directory: &str) -> Result<String> {
        mix_from(self.directory()?, self, path, directory)
    }

    /// Laravel's hot-file URL: scheme-relative when the file holds an `http://` or `https://`
    /// URL, and its development server otherwise.
    fn hot_url(&self, url: &str, path: &str) -> String {
        if !self.mix_hot_proxy_url.is_empty() {
            return format!("{}{path}", self.mix_hot_proxy_url);
        }
        let url = php_rtrim(url);
        for scheme in ["http://", "https://"] {
            if let Some(rest) = url.strip_prefix(scheme) {
                return format!("//{rest}{path}");
            }
        }
        format!("//localhost:8080{path}")
    }

    /// The stylesheet or script tag of a Mix entry, as `@mix` prints it for a path ending in
    /// `.css` or `.js`.
    pub(crate) fn mix_tag(&self, path: &str, directory: &str) -> Result<String> {
        let url = oxblade::encode::e(&self.mix(path, directory)?);
        Ok(if path.ends_with(".css") {
            format!("<link rel=\"stylesheet\" href=\"{url}\">")
        } else {
            format!("<script src=\"{url}\"></script>")
        })
    }

    /// The text of a public `.html`, `.css` or `.js` file, wrapped for its type.
    ///
    /// The path is relative to the public directory, leading slash or not, and may hold plain
    /// names only: no `..`, no root. The file must be a regular UTF-8 text file of at most
    /// [`MAX_INLINE_BYTES`] that resolves inside the public directory.
    pub(crate) fn inline(&self, path: &str) -> Result<String> {
        let public = self.directory()?;
        inline_from(public, path)
    }
}

/// Reads a Mix entry from `public` as Laravel's `Mix` class does, with `settings` standing in
/// for `app.mix_url`, `app.mix_hot_proxy_url` and `app.debug`.
///
/// The `hot` file and the manifest are read through symbolic links, as a web server serves the
/// public directory; only a URL comes out of them. Each must be a regular file of UTF-8 text.
pub(crate) fn mix_from(public: &Path, settings: &Assets, path: &str, directory: &str) -> Result<String> {
    let path = leading_slash(path);
    // Laravel leaves an empty directory or one that starts with `/` as written and prefixes any other.
    let directory = if directory.is_empty() || directory.starts_with('/') {
        directory.to_owned()
    } else {
        leading_slash(directory)
    };
    let public = manifest_directory(public, &directory)?;
    let hot = public.join("hot");
    if hot.is_file() {
        let url = read_regular(&hot, MAX_HOT_BYTES)
            .map_err(|error| fault(format!("Mix hot file {error} at: {}", hot.display())))?;
        return Ok(settings.hot_url(&url, &path));
    }
    let manifest = public.join("mix-manifest.json");
    let unreadable = |error: ReadError| fault(format!("Mix manifest {error} at: {}", manifest.display()));
    // PHP's `json_decode()` returns null for text that isn't JSON, which leaves no entry.
    let text = match read_regular(&manifest, MAX_MANIFEST_BYTES) {
        Ok(text) => text,
        Err(ReadError::NotUtf8) => String::new(),
        Err(error) => return Err(unreadable(error)),
    };
    let entries: Json = serde_json::from_str(&text).unwrap_or(Json::Null);
    match entries.get(&path) {
        Some(entry @ (Json::String(_) | Json::Number(_) | Json::Bool(_))) => {
            // PHP prints the entry as it is: `123`, `1` for true and nothing for false.
            let entry = php::strval(&Value::Json(entry))?;
            Ok(format!("{}{directory}{entry}", settings.mix_url))
        }
        Some(Json::Null) | None if settings.debug => {
            Err(fault(format!("Unable to locate Mix file: {path}.")))
        }
        Some(Json::Null) | None => Ok(path),
        // PHP fails on "Array to string conversion".
        Some(_) => Err(fault(format!("Mix file is not a string: {path}."))),
    }
}

/// `text` with a leading slash, as Laravel writes Mix paths.
fn leading_slash(text: &str) -> String {
    if text.starts_with('/') {
        text.to_owned()
    } else {
        format!("/{text}")
    }
}

/// The directory of a Mix manifest: `directory` under `public`, made of plain names only, so
/// `..` or a root can't lead out of the public directory.
fn manifest_directory(public: &Path, directory: &str) -> Result<PathBuf> {
    let relative = Path::new(directory.trim_start_matches('/'));
    if !relative
        .components()
        .all(|component| matches!(component, Component::Normal(_)))
    {
        return Err(fault(format!(
            "@mix reads manifests inside the public directory only: {directory}"
        )));
    }
    Ok(public.join(relative))
}

/// Reads a file for `@inline` from `public`, as [`Assets::inline`] describes.
pub(crate) fn inline_from(public: &Path, path: &str) -> Result<String> {
    let outside = || {
        fault(format!(
            "@inline reads files inside the public directory only: {path}"
        ))
    };
    let relative = Path::new(path.trim_start_matches('/'));
    if !relative
        .components()
        .all(|component| matches!(component, Component::Normal(_)))
    {
        return Err(outside());
    }
    let reject = |what: &str| fault(format!("@inline {what}: {path}"));
    let (open, close) = match relative.extension().and_then(|extension| extension.to_str()) {
        Some("js") => ("<script>\n", "</script>"),
        Some("css") => ("<style>\n", "</style>"),
        Some("html") => ("", ""),
        // The extension is checked before anything is opened.
        _ => return Err(reject("supports .html, .css and .js files only")),
    };
    let target = public.join(relative);
    let root = fs::canonicalize(public).map_err(|_| {
        fault(format!(
            "@inline cannot read the public directory {}",
            public.display()
        ))
    })?;
    // Nothing is opened before the path is resolved and found inside the public directory;
    // the file is read by its resolved name.
    let resolved = fs::canonicalize(&target).map_err(|_| reject("cannot read the file"))?;
    if !resolved.starts_with(&root) {
        return Err(outside());
    }
    // A link inside the public directory is followed, and the file it leads to must have the
    // extension too.
    if !inline_extension(&resolved) {
        return Err(reject("supports .html, .css and .js files only"));
    }
    // Opening a FIFO or a device waits for a peer, so the type is checked before the open too.
    if !fs::metadata(&resolved)
        .map_err(|_| reject("cannot read the file"))?
        .file_type()
        .is_file()
    {
        return Err(reject("reads regular files only"));
    }
    let file = open_regular(&resolved, true).map_err(|_| reject("cannot read the file"))?;
    let metadata = file.metadata().map_err(|_| reject("cannot read the file"))?;
    if !metadata.file_type().is_file() {
        return Err(reject("reads regular files only"));
    }
    // Between the checks and the open a file or a directory could have been replaced by a
    // link. On Unix a link at the path itself is not opened; where the system shows the open
    // file's own name, that name must lie inside the public directory and have the extension.
    match opened_path(&file) {
        Some(name) => {
            if !name.starts_with(&root) {
                return Err(outside());
            }
            if !inline_extension(&name) {
                return Err(reject("supports .html, .css and .js files only"));
            }
        }
        // Linux shows the name of every open file; without it nothing is read.
        None if cfg!(target_os = "linux") => return Err(outside()),
        None => {}
    }
    let content = read_text(file, metadata.len(), MAX_INLINE_BYTES).map_err(|error| {
        reject(match error {
            ReadError::TooLarge => "file is too large",
            ReadError::NotUtf8 => "reads UTF-8 text only",
            _ => "cannot read the file",
        })
    })?;
    // The comment names the file as `/js/app.js`, written with the slash or without.
    let comment = format!(
        "/* {} */\n",
        comment_path(&leading_slash(path.trim_start_matches('/')))
    );
    Ok(format!("{open}{comment}{content}{close}"))
}

/// Why a file of the public directory couldn't be read whole.
#[derive(Debug)]
enum ReadError {
    /// Nothing of that name.
    NotFound,
    /// A directory, a FIFO or a device.
    NotRegular,
    /// More bytes than the reader accepts.
    TooLarge,
    /// Not UTF-8.
    NotUtf8,
    /// Any other failure of the system's file calls.
    Other,
}

impl fmt::Display for ReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotFound => "not found",
            Self::NotRegular => "is not a regular file",
            Self::TooLarge => "is too large",
            Self::NotUtf8 => "is not UTF-8 text",
            Self::Other => "cannot be read",
        })
    }
}

/// Opens a file for reading without waiting: on Unix a FIFO or a device opens at once instead
/// of waiting for a peer, and the caller tells its type from the handle. With `nofollow`, a
/// link at the path itself is not opened, on Unix.
fn open_regular(path: &Path, nofollow: bool) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        let mut flags = libc::O_NONBLOCK;
        if nofollow {
            flags |= libc::O_NOFOLLOW;
        }
        options.custom_flags(flags);
    }
    let _ = nofollow;
    options.open(path)
}

/// Reads a regular file of at most `limit` bytes of UTF-8 text, whole.
fn read_regular(path: &Path, limit: u64) -> std::result::Result<String, ReadError> {
    let file = open_regular(path, false).map_err(|error| {
        if error.kind() == io::ErrorKind::NotFound {
            ReadError::NotFound
        } else {
            ReadError::Other
        }
    })?;
    let metadata = file.metadata().map_err(|_| ReadError::Other)?;
    if !metadata.file_type().is_file() {
        return Err(ReadError::NotRegular);
    }
    read_text(file, metadata.len(), limit)
}

/// Reads an open file of `len` bytes, if that is at most `limit`, as UTF-8 text.
fn read_text(file: File, len: u64, limit: u64) -> std::result::Result<String, ReadError> {
    if len > limit {
        return Err(ReadError::TooLarge);
    }
    // One byte more tells when the file grew since its length was read.
    let mut bytes = Vec::new();
    file.take(limit.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|_| ReadError::Other)?;
    if bytes.len() as u64 > limit {
        return Err(ReadError::TooLarge);
    }
    String::from_utf8(bytes).map_err(|_| ReadError::NotUtf8)
}

/// The name of the file behind an open handle, as the system shows it.
///
/// On Linux the handle itself is resolved, so a link swapped in after the path check is seen.
/// Elsewhere the system shows no such name.
fn opened_path(file: &File) -> Option<PathBuf> {
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::io::AsRawFd;
        fs::read_link(format!("/proc/self/fd/{}", file.as_raw_fd())).ok()
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = file;
        None
    }
}

/// Whether a file is one `@inline` prints: an `.html`, `.css` or `.js` file.
fn inline_extension(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|extension| extension.to_str()),
        Some("html" | "css" | "js")
    )
}

/// The path as `@inline` names it in its comment: every byte outside the URL-unreserved
/// characters and `/` is percent-encoded, so a path can't end the comment or open markup.
fn comment_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~' | b'/') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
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
    use std::fs::File;

    use super::{Assets, MAX_INLINE_BYTES};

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

    const MANIFEST: &str = r#"{"/js/app.js": "/js/app.js?id=abc123", "/css/app.css": "/css/app.css?id=def456", "/js/gone.js": null}"#;

    #[test]
    fn mix_reads_the_manifest_and_prefixes_the_url() {
        let (_dir, assets) = public(&[("mix-manifest.json", MANIFEST)]);
        assert_eq!(assets.mix("/js/app.js", "").unwrap(), "/js/app.js?id=abc123");
        assert_eq!(assets.mix("css/app.css", "").unwrap(), "/css/app.css?id=def456");
        let (_dir, assets) = public(&[("mix-manifest.json", MANIFEST)]);
        let assets = assets.mix_url("https://cdn.example.com");
        assert_eq!(
            assets.mix("/js/app.js", "").unwrap(),
            "https://cdn.example.com/js/app.js?id=abc123"
        );
    }

    #[test]
    fn mix_reads_a_manifest_directory_as_laravel_does() {
        let (_dir, assets) = public(&[("admin/mix-manifest.json", r#"{"/js/app.js": "/js/app.js?v=2"}"#)]);
        assert_eq!(assets.mix("/js/app.js", "admin").unwrap(), "/admin/js/app.js?v=2");
        assert_eq!(
            assets.mix("/js/app.js", "/admin").unwrap(),
            "/admin/js/app.js?v=2"
        );
        let (_dir, assets) = public(&[("admin/hot", "http://localhost:8080\n")]);
        assert_eq!(
            assets.mix("/js/app.js", "admin").unwrap(),
            "//localhost:8080/js/app.js"
        );
    }

    #[test]
    fn mix_reads_manifests_inside_the_public_directory_only() {
        let root = tempfile::tempdir().unwrap();
        let outside = root.path();
        let public = outside.join("public");
        std::fs::create_dir_all(public.join("admin")).unwrap();
        std::fs::write(
            public.join("admin/mix-manifest.json"),
            r#"{"/js/app.js": "/admin.js"}"#,
        )
        .unwrap();
        std::fs::write(outside.join("mix-manifest.json"), r#"{"/js/app.js": "OUTSIDE"}"#).unwrap();
        let assets = Assets::new().public_dir(&public);
        assert_eq!(assets.mix("/js/app.js", "admin").unwrap(), "/admin/admin.js");
        for directory in ["..", "/..", "admin/..", "admin/../..", "../public/admin"] {
            let error = assets.mix("/js/app.js", directory).unwrap_err();
            assert!(
                error
                    .message
                    .starts_with("@mix reads manifests inside the public directory only: "),
                "{error}"
            );
        }
        std::fs::write(outside.join("hot"), "http://outside.test\n").unwrap();
        assert!(assets.mix("/js/app.js", "..").is_err());
    }

    #[test]
    fn mix_returns_a_missing_entry_unless_debug_makes_it_fail() {
        let (_dir, assets) = public(&[("mix-manifest.json", MANIFEST)]);
        assert_eq!(assets.mix("/js/nope.js", "").unwrap(), "/js/nope.js");
        // A null entry is a missing one in PHP's `isset()`.
        assert_eq!(assets.mix("/js/gone.js", "").unwrap(), "/js/gone.js");
        let error = assets.debug(true).mix("/js/nope.js", "").unwrap_err();
        assert_eq!(error.message, "Unable to locate Mix file: /js/nope.js.");
    }

    #[test]
    fn mix_without_a_usable_manifest_fails_like_laravel() {
        let (_dir, assets) = public(&[]);
        let error = assets.mix("/js/app.js", "").unwrap_err();
        assert!(error.message.starts_with("Mix manifest not found at:"), "{error}");
        // Text that isn't JSON decodes to null in PHP: every entry is missing.
        for text in ["{", "\u{feff}{}", "null", "[]"] {
            let (_dir, assets) = public(&[("mix-manifest.json", text)]);
            assert_eq!(assets.mix("/js/app.js", "").unwrap(), "/js/app.js", "{text:?}");
            let error = assets.clone().debug(true).mix("/js/app.js", "").unwrap_err();
            assert_eq!(
                error.message, "Unable to locate Mix file: /js/app.js.",
                "{text:?}"
            );
        }
        let (_dir, assets) = public(&[("mix-manifest.json", r#"{"/js/app.js": ["a", "b"]}"#)]);
        assert!(
            assets
                .mix("/js/app.js", "")
                .unwrap_err()
                .message
                .contains("not a string")
        );
        let error = Assets::new().mix("/js/app.js", "").unwrap_err();
        assert_eq!(error.message, "@mix and @inline need a public directory");
    }

    #[test]
    fn mix_prints_a_scalar_manifest_entry_as_php_does() {
        let (_dir, assets) = public(&[(
            "mix-manifest.json",
            r#"{"/n.js": 123, "/f.js": 1.5, "/t.js": true, "/no.js": false, "/s.js": "/js/app.js?id=abc123"}"#,
        )]);
        assert_eq!(assets.mix("/n.js", "").unwrap(), "123");
        assert_eq!(assets.mix("/f.js", "").unwrap(), "1.5");
        assert_eq!(assets.mix("/t.js", "").unwrap(), "1");
        assert_eq!(assets.mix("/no.js", "").unwrap(), "");
        assert_eq!(assets.mix("/s.js", "").unwrap(), "/js/app.js?id=abc123");
        // The manifest directory is printed in front of whatever the entry is.
        let (_dir, assets) = public(&[("admin/mix-manifest.json", r#"{"/n.js": 123}"#)]);
        assert_eq!(assets.mix("/n.js", "admin").unwrap(), "/admin123");
    }

    #[test]
    fn mix_reads_small_regular_files_and_follows_links() {
        let (dir, assets) = public(&[("hot", "http://localhost:8080\n")]);
        std::fs::write(dir.path().join("hot"), "x".repeat(64 * 1024 + 1)).unwrap();
        let error = assets.mix("/js/app.js", "").unwrap_err();
        assert!(
            error.message.starts_with("Mix hot file is too large at: "),
            "{error}"
        );

        let (dir, assets) = public(&[]);
        std::fs::write(
            dir.path().join("mix-manifest.json"),
            " ".repeat(4 * 1024 * 1024 + 1),
        )
        .unwrap();
        let error = assets.mix("/js/app.js", "").unwrap_err();
        assert!(
            error.message.starts_with("Mix manifest is too large at: "),
            "{error}"
        );

        // Text that isn't UTF-8 decodes to null in PHP, as any text that isn't JSON does.
        let (dir, assets) = public(&[]);
        std::fs::write(dir.path().join("mix-manifest.json"), [0xff, b'\n']).unwrap();
        assert_eq!(assets.mix("/js/app.js", "").unwrap(), "/js/app.js");

        // A manifest directory that is a link out of the public directory is read, as a web
        // server would serve it.
        #[cfg(unix)]
        {
            let (dir, assets) = public(&[]);
            let shared = tempfile::tempdir().unwrap();
            std::fs::write(
                shared.path().join("mix-manifest.json"),
                r#"{"/js/app.js": "/shared.js"}"#,
            )
            .unwrap();
            std::os::unix::fs::symlink(shared.path(), dir.path().join("build")).unwrap();
            assert_eq!(assets.mix("/js/app.js", "build").unwrap(), "/build/shared.js");
        }
    }

    #[test]
    fn a_hot_file_points_at_the_development_server() {
        let (_dir, assets) = public(&[("hot", "http://localhost:8080\n")]);
        assert_eq!(
            assets.mix("/js/app.js", "").unwrap(),
            "//localhost:8080/js/app.js"
        );
        let (_dir, assets) = public(&[("hot", "https://cdn.test:443\n")]);
        assert_eq!(assets.mix("/js/app.js", "").unwrap(), "//cdn.test:443/js/app.js");
        // Laravel needs `http://` or `https://`; anything else is its own server.
        for text in ["other", "http:local", "HTTP://localhost:8080", ""] {
            let (_dir, assets) = public(&[("hot", text)]);
            assert_eq!(
                assets.mix("/js/app.js", "").unwrap(),
                "//localhost:8080/js/app.js",
                "{text:?}"
            );
        }
        let (_dir, assets) = public(&[("hot", "http://localhost:8080\n")]);
        let assets = assets.mix_hot_proxy_url("https://proxy.test");
        assert_eq!(
            assets.mix("/js/app.js", "").unwrap(),
            "https://proxy.test/js/app.js"
        );
    }

    #[test]
    fn mix_tag_prints_the_tag_of_the_entry_s_type() {
        let (_dir, assets) = public(&[("mix-manifest.json", MANIFEST)]);
        assert_eq!(
            assets.mix_tag("/css/app.css", "").unwrap(),
            "<link rel=\"stylesheet\" href=\"/css/app.css?id=def456\">"
        );
        assert_eq!(
            assets.mix_tag("/js/app.js", "").unwrap(),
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
            assets.inline("js/app.js").unwrap(),
            assets.inline("/js/app.js").unwrap()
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
        std::fs::create_dir_all(dir.path().join("dir.js/inner")).unwrap();
        let message = |path: &str| assets.inline(path).unwrap_err().message;
        assert_eq!(message("/nope.js"), "@inline cannot read the file: /nope.js");
        assert_eq!(
            message("/readme.txt"),
            "@inline supports .html, .css and .js files only: /readme.txt"
        );
        assert_eq!(message("/dir.js"), "@inline reads regular files only: /dir.js");
        for path in ["../secret.txt", "/../secret.txt", "js/../../secret.js"] {
            assert_eq!(
                message(path),
                format!("@inline reads files inside the public directory only: {path}")
            );
        }
        let outside = tempfile::tempdir().unwrap();
        std::fs::write(outside.path().join("secret.js"), "x").unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(outside.path().join("secret.js"), dir.path().join("link.js")).unwrap();
            assert_eq!(
                message("/link.js"),
                "@inline reads files inside the public directory only: /link.js"
            );
            // A link to a file of another extension, inside the public directory, is refused too.
            std::os::unix::fs::symlink(dir.path().join("readme.txt"), dir.path().join("preview.js")).unwrap();
            assert_eq!(
                message("/preview.js"),
                "@inline supports .html, .css and .js files only: /preview.js"
            );
            std::os::unix::fs::symlink(outside.path(), dir.path().join("linked")).unwrap();
            assert_eq!(
                message("/linked/secret.js"),
                "@inline reads files inside the public directory only: /linked/secret.js"
            );
        }
        let error = Assets::new().inline("/js/app.js").unwrap_err();
        assert_eq!(error.message, "@mix and @inline need a public directory");
    }

    #[test]
    #[cfg(unix)]
    fn inline_refuses_a_fifo_without_waiting_for_a_writer() {
        let (dir, assets) = public(&[]);
        let fifo = dir.path().join("pipe.js");
        if !std::process::Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .is_ok_and(|status| status.success())
        {
            // No `mkfifo` on this machine.
            return;
        }
        let (sent, received) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = sent.send(assets.inline("/pipe.js").map_err(|error| error.message));
        });
        // Opening a FIFO blocks until a writer comes, so the type is checked before the open.
        let result = received
            .recv_timeout(std::time::Duration::from_secs(10))
            .expect("@inline waited on a FIFO");
        assert_eq!(
            result,
            Err("@inline reads regular files only: /pipe.js".to_owned())
        );
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn the_open_file_is_checked_by_its_own_name() {
        use super::{open_regular, opened_path};
        let (dir, _assets) = public(&[("a.js", "x"), ("notes.txt", "x")]);
        let link = dir.path().join("preview.js");
        std::os::unix::fs::symlink(dir.path().join("notes.txt"), &link).unwrap();
        // Through a link, the open file's name is the file the link leads to.
        let followed = open_regular(&link, false).unwrap();
        assert_eq!(opened_path(&followed), Some(dir.path().join("notes.txt")));
        // `@inline` opens without following a link at the path itself.
        assert!(open_regular(&link, true).is_err());
        assert!(open_regular(&dir.path().join("a.js"), true).is_ok());
    }

    #[test]
    fn inline_refuses_content_it_cannot_print_safely() {
        let (dir, assets) = public(&[]);
        std::fs::write(dir.path().join("binary.js"), [0xff, 0xfe, b'\n']).unwrap();
        assert_eq!(
            assets.inline("/binary.js").unwrap_err().message,
            "@inline reads UTF-8 text only: /binary.js"
        );
        assert_eq!(
            assets.inline("/a\0b.js").unwrap_err().message,
            "@inline cannot read the file: /a\u{0}b.js"
        );
        let big = File::create(dir.path().join("big.js")).unwrap();
        big.set_len(MAX_INLINE_BYTES + 1).unwrap();
        assert_eq!(
            assets.inline("/big.js").unwrap_err().message,
            "@inline file is too large: /big.js"
        );
    }

    #[test]
    fn the_comment_holds_a_path_that_can_only_be_a_comment() {
        assert_eq!(super::comment_path("/js/app.js"), "/js/app.js");
        assert_eq!(
            super::comment_path("*/ <script>alert(1)</script> /*\n\u{7f}"),
            "%2A/%20%3Cscript%3Ealert%281%29%3C/script%3E%20/%2A%0A%7F"
        );
        let (dir, assets) = public(&[("odd.js", "1;\n")]);
        std::fs::create_dir_all(dir.path().join("a*b")).unwrap();
        std::fs::write(dir.path().join("a*b/<c>.js"), "1;\n").unwrap();
        assert_eq!(
            assets.inline("/a*b/<c>.js").unwrap(),
            "<script>\n/* /a%2Ab/%3Cc%3E.js */\n1;\n</script>"
        );
    }
}
