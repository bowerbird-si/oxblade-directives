#![no_main]

use std::{path::Path, sync::LazyLock};

use libfuzzer_sys::fuzz_target;

/// A public directory with a manifest, an `admin` directory with its own manifest and `hot` file,
/// and both of those one level above it too: the result must never show one of those. The
/// temporary directory lives as long as the process, with its path.
static TREE: LazyLock<(tempfile::TempDir, std::path::PathBuf)> = LazyLock::new(|| {
    let dir = tempfile::tempdir().unwrap();
    let public = dir.path().join("public");
    std::fs::create_dir_all(public.join("admin")).unwrap();
    std::fs::write(public.join("mix-manifest.json"), r#"{"/x": "/x?v=1"}"#).unwrap();
    std::fs::write(public.join("admin/mix-manifest.json"), r#"{"/x": "/admin.js"}"#).unwrap();
    std::fs::write(public.join("admin/hot"), "http://admin.test:8080\n").unwrap();
    std::fs::write(dir.path().join("mix-manifest.json"), r#"{"/x": "OUTSIDE"}"#).unwrap();
    std::fs::write(dir.path().join("hot"), "http://outside.test\n").unwrap();
    let public = public.canonicalize().unwrap();
    (dir, public)
});

/// The public directory under test.
fn public() -> &'static Path {
    &TREE.1
}

fuzz_target!(|input: (&str, &str)| {
    let (path, directory) = input;
    let Ok(url) = oxblade_directives::__private::mix(public(), path, directory) else {
        return;
    };
    // Only `/x` is an entry of the manifests and `hot` files outside the public directory.
    if !matches!(path, "x" | "/x") {
        return;
    }
    assert!(!url.contains("OUTSIDE"), "{path:?} in {directory:?} gave {url:?}");
    assert!(!url.contains("outside.test"), "{path:?} in {directory:?} gave {url:?}");
    if directory.is_empty() {
        assert_eq!(url, "/x?v=1");
    }
});
