#![no_main]

use std::path::{Component, Path};

use libfuzzer_sys::fuzz_target;
use serde_json::Value as Json;

// The input is four parts separated by NUL bytes: an entry's path, the manifest directory, the
// manifest and the `hot` file. Whatever the two files hold, `@mix` reads them without a panic
// and prints what Laravel's `Mix` class would: a `hot` file wins over the manifest, and an entry
// is printed after its directory.
fuzz_target!(|input: &[u8]| {
    let parts: Vec<&[u8]> = input.split(|byte| *byte == 0).collect();
    let [path, directory, manifest, hot] = parts[..] else {
        return;
    };
    let (path, directory, manifest, hot) = (text(path), text(directory), text(manifest), text(hot));
    if path.len() > 64 || directory.len() > 32 || manifest.len() > 2048 || hot.len() > 200 {
        return;
    }
    let root = tempfile::tempdir().unwrap();
    let public = root.path().join("public");
    // The input's directory is written under the temporary root, or not at all: a name that
    // isn't plain (`/`, `..`) names a directory of this machine.
    let plain = Path::new(&directory)
        .components()
        .all(|component| matches!(component, Component::Normal(_)));
    if plain {
        let files = public.join(&directory);
        if std::fs::create_dir_all(&files).is_ok() {
            std::fs::write(files.join("mix-manifest.json"), &manifest).unwrap();
            if !hot.is_empty() {
                std::fs::write(files.join("hot"), &hot).unwrap();
            }
        }
    }

    let Ok(url) = oxblade_directives::__private::mix(&public, &path, &directory) else {
        return;
    };
    // Laravel adds the slash only to a path that starts without one.
    let slashes = |path: &str| {
        if path.starts_with('/') {
            path.to_owned()
        } else {
            format!("/{path}")
        }
    };
    if !hot.is_empty() {
        // A `hot` file points every entry at the development server.
        assert!(
            url.starts_with("//") && url.ends_with(&slashes(&path)),
            "{path:?} in {directory:?} with {hot:?} gave {url:?}"
        );
        return;
    }
    let entries: Json = serde_json::from_str(&manifest).unwrap_or(Json::Null);
    let entry = match entries.get(slashes(&path)) {
        Some(Json::String(entry)) => Some(entry.clone()),
        Some(Json::Number(number)) => number.as_i64().map(|number| number.to_string()),
        // PHP prints `1` for true and nothing for false.
        Some(Json::Bool(true)) => Some("1".to_owned()),
        Some(Json::Bool(false)) => Some(String::new()),
        _ => None,
    };
    if let Some(entry) = entry {
        // Laravel prints an empty directory or one that starts with a slash as written, and
        // prefixes any other.
        let prefix = if directory.is_empty() || directory.starts_with('/') {
            directory.clone()
        } else {
            format!("/{directory}")
        };
        assert_eq!(
            url,
            format!("{prefix}{entry}"),
            "{path:?} in {directory:?} with {manifest:?}"
        );
    }
});

/// The input's bytes as text, whatever they hold.
fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}
