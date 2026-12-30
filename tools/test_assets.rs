//! Shared path for optional tests that use the local 1.8.9 client archive.
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

pub(crate) fn client_jar() -> &'static Path {
    static JAR: LazyLock<PathBuf> = LazyLock::new(|| {
        if let Some(path) = std::env::var_os("VALK_PREVIEW_GAME_JAR") {
            return path.into();
        }
        let root = std::env::var_os("VALK_TEST_JAR_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."));
        root.join("client.zip")
    });
    &JAR
}
