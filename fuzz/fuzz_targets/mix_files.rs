#![no_main]

use std::path::{Component, Path};

use libfuzzer_sys::fuzz_target;
use serde_json::Value as Json;

// Whatever the manifest and the `hot` file hold, `@mix` reads them without a panic and prints
// what Laravel's `Mix` class would: a `hot` file wins over the manifest, and an entry is printed
// after its directory.
fuzz_target!(|input: (&str, &str, &str, &str)| {
    let (path, directory, manifest, hot) = input;
    if path.len() > 64 || directory.len() > 32 || manifest.len() > 2048 || hot.len() > 200 {
        return;
    }
    let root = tempfile::tempdir().unwrap();
    let public = root.path().join("public");
    // The input's directory is written under the temporary root, or not at all: a name that
    // isn't plain (`/`, `..`) names a directory of this machine.
    let plain = Path::new(directory)
        .components()
        .all(|component| matches!(component, Component::Normal(_)));
    if plain {
        let files = public.join(directory);
        if std::fs::create_dir_all(&files).is_ok() {
            std::fs::write(files.join("mix-manifest.json"), manifest).unwrap();
            if !hot.is_empty() {
                std::fs::write(files.join("hot"), hot).unwrap();
            }
        }
    }

    let Ok(url) = oxblade_directives::__private::mix(&public, path, directory) else {
        return;
    };
    let slashes = |path: &str| format!("/{}", path.trim_start_matches('/'));
    if !hot.is_empty() {
        // A `hot` file points every entry at the development server.
        assert!(
            url.starts_with("//") && url.ends_with(&slashes(path)),
            "{path:?} in {directory:?} with {hot:?} gave {url:?}"
        );
        return;
    }
    let entries: Json = serde_json::from_str(manifest).unwrap_or(Json::Null);
    let entry = match entries.get(slashes(path)) {
        Some(Json::String(entry)) => Some(entry.clone()),
        Some(Json::Number(number)) => number.as_i64().map(|number| number.to_string()),
        // PHP prints `1` for true and nothing for false.
        Some(Json::Bool(true)) => Some("1".to_owned()),
        Some(Json::Bool(false)) => Some(String::new()),
        _ => None,
    };
    if let Some(entry) = entry {
        assert_eq!(
            url,
            format!("{directory}{entry}"),
            "{path:?} in {directory:?} with {manifest:?}"
        );
    }
});
