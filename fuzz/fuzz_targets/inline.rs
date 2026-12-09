#![no_main]

use std::{path::Path, sync::LazyLock};

use libfuzzer_sys::fuzz_target;

/// A public directory next to a secret it must never print, with links from inside it to the
/// secret and to the directory above. The temporary directory lives as long as the process, with
/// its path.
static TREE: LazyLock<(tempfile::TempDir, std::path::PathBuf)> = LazyLock::new(|| {
    let dir = tempfile::tempdir().unwrap();
    let public = dir.path().join("public");
    std::fs::create_dir_all(public.join("dir")).unwrap();
    for file in ["a.js", "dir/b.css", "c.html"] {
        std::fs::write(public.join(file), "PUBLIC\n").unwrap();
    }
    std::fs::write(dir.path().join("secret.js"), "SECRET\n").unwrap();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(dir.path().join("secret.js"), public.join("link.js")).unwrap();
        std::os::unix::fs::symlink(dir.path(), public.join("up")).unwrap();
    }
    let public = public.canonicalize().unwrap();
    (dir, public)
});

/// The public directory under test.
fn public() -> &'static Path {
    &TREE.1
}

fuzz_target!(|path: &str| {
    let Ok(content) = oxblade_directives::__private::inline(public(), path) else {
        return;
    };
    assert!(!content.contains("SECRET"), "{path:?} gave {content:?}");
    assert!(content.contains("PUBLIC"), "{path:?} gave {content:?}");
});
