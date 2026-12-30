//! VALKYRIA launcher services for Minecraft 1.8.9.
//!
//! Discovers game files, prepares launch profiles, and manages saved servers.

pub mod discovery;
pub mod game_profile;
pub mod presence;
pub mod profile;
#[cfg(windows)]
pub mod ram;
pub mod servers_dat;
#[cfg(test)]
#[path = "../../../tools/test_dir.rs"]
mod test_dir;

use std::path::PathBuf;

use thiserror::Error;

pub use discovery::{DetectedInstall, InstallSource, discover_189_installs};
pub use profile::LaunchProfile;
pub use servers_dat::{DEFAULT_SERVER_IP, DEFAULT_SERVER_NAME, ServerEntry, ServerList};

/// Errors returned by launcher discovery, profile, and server list operations.
#[derive(Debug, Error)]
pub enum LauncherError {
    /// Failed to read or write a launcher file on disk.
    #[error("I/O error at '{path}': {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    /// Failed to serialize or deserialize launcher JSON data.
    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),
    /// Failed to inspect or verify a Minecraft 1.8.9 client archive.
    #[error("asset inspection error: {0}")]
    Asset(#[from] valkyria_assets::AssetError),
    /// Failed to read or write vanilla `options.txt` settings.
    #[error("settings error: {0}")]
    Settings(#[from] valkyria_settings::SettingsError),
}
