//! Multiplayer server lists. Game profiles use NBT and older launcher clients use JSON.
//! Both use the same entries and the same backup and replacement policy.
mod file;
mod nbt;
#[cfg(test)]
mod persistence_tests;
pub use file::{ServerEdit, ServerListFile, ServerListWarning};
pub use nbt::{ServerEntry, VanillaServerList};

use crate::{LauncherError, game_profile::GameProfileError};
use valkyria_core::storage::atomic_write;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// Default local server display name seeded into a new [`ServerList`].
pub const DEFAULT_SERVER_NAME: &str = "Local 1.8.9 Test Server";

/// Default local server address seeded into a new [`ServerList`].
pub const DEFAULT_SERVER_IP: &str = crate::game_profile::DEFAULT_LOCAL_SERVER_IP;

fn backup_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".bak");
    PathBuf::from(name)
}

fn profile_io(path: &Path, source: std::io::Error) -> GameProfileError {
    GameProfileError::Io { path: path.to_path_buf(), source }
}

fn read_existing(path: &Path) -> std::io::Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

/// A backup must be valid and durable before we replace the primary file.
fn commit<E>(path: &Path, bytes: &[u8], previous: Option<&[u8]>, io: fn(&Path, std::io::Error) -> E) -> Result<(), E> {
    if let Some(old) = previous {
        if old == bytes {
            return Ok(());
        }
        let backup = backup_path(path);
        atomic_write(&backup, old).map_err(|e| io(&backup, e))?;
    }
    atomic_write(path, bytes).map_err(|e| io(path, e))
}

fn save_checked<E>(
    path: &Path,
    bytes: &[u8],
    validate: impl Fn(&[u8]) -> Result<(), E>,
    io: fn(&Path, std::io::Error) -> E,
) -> Result<(), E> {
    let existing = read_existing(path).map_err(|e| io(path, e))?;
    if let Some(old) = existing.as_deref() {
        validate(old)?;
    }
    commit(path, bytes, existing.as_deref(), io)
}

/// Persistent JSON-backed multiplayer server list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerList {
    pub servers: Vec<ServerEntry>,
}

impl Default for ServerList {
    fn default() -> Self {
        Self { servers: vec![ServerEntry::new(DEFAULT_SERVER_NAME, DEFAULT_SERVER_IP)] }
    }
}

impl ServerList {
    /// Seed the list with the local server. Use empty() to start with no entries.
    pub fn new() -> Self {
        Self::default()
    }

    pub fn empty() -> Self {
        Self { servers: Vec::new() }
    }

    pub fn entries(&self) -> &[ServerEntry] {
        &self.servers
    }

    pub fn len(&self) -> usize {
        self.servers.len()
    }

    /// Returns `true` if the server list contains no entries.
    pub fn is_empty(&self) -> bool {
        self.servers.is_empty()
    }

    pub fn add(&mut self, entry: ServerEntry) {
        self.servers.push(entry);
    }

    pub fn remove(&mut self, index: usize) -> Option<ServerEntry> {
        if index < self.servers.len() { Some(self.servers.remove(index)) } else { None }
    }

    /// Removes all entries matching `ip` (case-insensitive). Returns `true` if any entry was removed.
    pub fn remove_by_ip(&mut self, ip: &str) -> bool {
        let before = self.servers.len();
        self.servers.retain(|entry| !entry.ip.eq_ignore_ascii_case(ip));
        self.servers.len() < before
    }

    /// Saves this server list as pretty-printed JSON to `path`, creating parent directories as needed.
    pub fn save(&self, path: impl AsRef<Path>) -> Result<(), LauncherError> {
        let path = path.as_ref();
        let bytes = serde_json::to_vec_pretty(self)?;
        save_checked(
            path,
            &bytes,
            |data| serde_json::from_slice::<Self>(data).map(|_| ()).map_err(LauncherError::from),
            |path, source| LauncherError::Io { path: path.to_path_buf(), source },
        )
    }

    pub fn load(path: impl AsRef<Path>) -> Result<Self, LauncherError> {
        let path = path.as_ref();
        let content =
            fs::read_to_string(path).map_err(|source| LauncherError::Io { path: path.to_path_buf(), source })?;
        let list = serde_json::from_str(&content)?;
        Ok(list)
    }

    /// Only a missing file creates a default list. Invalid files return an error.
    pub fn load_or_default(path: impl AsRef<Path>) -> Result<Self, LauncherError> {
        match Self::load(path) {
            Ok(list) => Ok(list),
            Err(LauncherError::Io { source, .. }) if source.kind() == ErrorKind::NotFound => Ok(Self::default()),
            Err(err) => Err(err),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::test_dir::TestDir;

    use super::*;

    #[test]
    fn default_server_list_is_seeded_with_local_189_server() {
        let list = ServerList::default();
        assert_eq!(list.len(), 1);
        assert_eq!(list.entries()[0].name, "Local 1.8.9 Test Server");
        assert_eq!(list.entries()[0].ip, "127.0.0.1:25565");
        assert_eq!(list.entries()[0].accept_textures, None);
    }

    #[test]
    fn add_remove_save_and_load_server_list() {
        let dir = TestDir::new();
        let temp_path = dir.path().join("servers.json");
        let mut list = ServerList::load_or_default(&temp_path).expect("load_or_default");
        assert_eq!(list.len(), 1);

        list.add(ServerEntry::new("Arena", "arena.example").with_accept_textures(Some(true)));
        list.add(ServerEntry::new("Practice", "practice.example").with_accept_textures(Some(false)));
        assert_eq!(list.len(), 3);

        list.save(&temp_path).expect("save server list");
        let mut reloaded = ServerList::load(&temp_path).expect("load server list");
        assert_eq!(reloaded, list);

        let removed = reloaded.remove(1).expect("remove index 1");
        assert_eq!(removed.name, "Arena");
        assert_eq!(reloaded.remove(99), None);
        assert_eq!(reloaded.len(), 2);

        assert!(reloaded.remove_by_ip("PRACTICE.EXAMPLE"));
        assert!(!reloaded.remove_by_ip("does-not-exist.local"));
        assert_eq!(reloaded.len(), 1);
        assert_eq!(reloaded.entries()[0].ip, "127.0.0.1:25565");
    }
}
