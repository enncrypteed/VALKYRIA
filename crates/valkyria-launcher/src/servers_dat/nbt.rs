//! The canonical saved server and the 1.8.9 uncompressed NBT codec.
use crate::game_profile::{DEFAULT_LOCAL_SERVER_IP, DEFAULT_LOCAL_SERVER_NAME, GameProfileError};
use valkyria_nbt::{NbtCompound, NbtTag, read_named_root_nbt, write_root_nbt};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{Cursor, ErrorKind};
use std::path::Path;

/// A server entry shared by the launcher JSON and the game NBT formats.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerEntry {
    pub name: String,
    /// Hostname or `host:port` address (`"ip"`).
    pub ip: String,
    /// Optional base64-encoded 64x64 server favicon (`"icon"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// An absent acceptTextures tag asks before downloading a pack.
    pub accept_textures: Option<bool>,
    /// Preserve the distinction between an omitted tag and an explicit false.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hide_address: Option<bool>,
}

impl ServerEntry {
    pub fn new(name: impl Into<String>, ip: impl Into<String>) -> Self {
        Self { name: name.into(), ip: ip.into(), icon: None, accept_textures: None, hide_address: None }
    }

    pub fn with_icon(mut self, icon: impl Into<String>) -> Self {
        self.icon = Some(icon.into());
        self
    }

    pub fn with_accept_textures(mut self, accept: Option<bool>) -> Self {
        self.accept_textures = accept;
        self
    }

    pub fn with_hide_address(mut self, hide: Option<bool>) -> Self {
        self.hide_address = hide;
        self
    }

    pub const fn is_address_hidden(&self) -> bool {
        matches!(self.hide_address, Some(true))
    }

    pub fn to_nbt(&self) -> NbtCompound {
        let mut compound = NbtCompound::new();
        compound.set_string("name", self.name.clone());
        compound.set_string("ip", self.ip.clone());
        if let Some(icon) = &self.icon {
            compound.set_string("icon", icon.clone());
        }
        if let Some(accept) = self.accept_textures {
            compound.set_bool("acceptTextures", accept);
        }
        if let Some(hide) = self.hide_address {
            compound.set_bool("hideAddress", hide);
        }
        compound
    }

    pub fn from_nbt(compound: &NbtCompound) -> Self {
        Self {
            name: compound.get_string("name").unwrap_or("").to_owned(),
            ip: compound.get_string("ip").unwrap_or("").to_owned(),
            icon: compound.get_string("icon").map(str::to_owned),
            accept_textures: compound.get_bool("acceptTextures"),
            hide_address: compound.get_bool("hideAddress"),
        }
    }
}

/// Uncompressed NBT with a list of server compounds under an unnamed root.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VanillaServerList {
    pub servers: Vec<ServerEntry>,
}

impl Default for VanillaServerList {
    fn default() -> Self {
        Self { servers: vec![ServerEntry::new(DEFAULT_LOCAL_SERVER_NAME, DEFAULT_LOCAL_SERVER_IP)] }
    }
}

impl VanillaServerList {
    /// Seed the list with the local server. Use empty() to start with no entries.
    pub fn new() -> Self {
        Self::default()
    }

    pub fn empty() -> Self {
        Self { servers: Vec::new() }
    }

    /// Entries in the order shown in Multiplayer.
    pub fn entries(&self) -> &[ServerEntry] {
        &self.servers
    }

    pub fn len(&self) -> usize {
        self.servers.len()
    }

    pub fn is_empty(&self) -> bool {
        self.servers.is_empty()
    }

    pub fn get(&self, idx: usize) -> Option<&ServerEntry> {
        self.servers.get(idx)
    }

    pub fn get_mut(&mut self, idx: usize) -> Option<&mut ServerEntry> {
        self.servers.get_mut(idx)
    }

    /// Appends a new server entry with `name` and `ip` and returns its index.
    pub fn add_server(&mut self, name: impl Into<String>, ip: impl Into<String>) -> usize {
        self.add_entry(ServerEntry::new(name, ip))
    }

    /// Appends a [`ServerEntry`] and returns its index.
    pub fn add_entry(&mut self, entry: ServerEntry) -> usize {
        let idx = self.servers.len();
        self.servers.push(entry);
        idx
    }

    pub fn remove_server(&mut self, idx: usize) -> Option<ServerEntry> {
        if idx < self.servers.len() { Some(self.servers.remove(idx)) } else { None }
    }

    pub fn move_up(&mut self, idx: usize) -> bool {
        if idx > 0 && idx < self.servers.len() {
            self.servers.swap(idx, idx - 1);
            true
        } else {
            false
        }
    }

    pub fn move_down(&mut self, idx: usize) -> bool {
        if idx < self.servers.len().saturating_sub(1) {
            self.servers.swap(idx, idx + 1);
            true
        } else {
            false
        }
    }

    pub fn to_nbt(&self) -> NbtCompound {
        let mut root = NbtCompound::new();
        let entries = self.servers.iter().map(|entry| NbtTag::Compound(entry.to_nbt())).collect();
        root.set_list("servers", entries);
        root
    }

    pub fn from_nbt(root: &NbtCompound) -> Result<Self, GameProfileError> {
        let tag = root.get("servers").ok_or(GameProfileError::InvalidServersDat("missing servers list"))?;
        let NbtTag::List(items) = tag else {
            return Err(GameProfileError::InvalidServersDat("expected 'servers' to be a TAG_List"));
        };

        let mut servers = Vec::with_capacity(items.len());
        for item in items {
            let NbtTag::Compound(entry_compound) = item else {
                return Err(GameProfileError::InvalidServersDat("expected TAG_Compound entries inside 'servers' list"));
            };

            validate_entry(entry_compound)?;
            servers.push(ServerEntry::from_nbt(entry_compound));
        }

        Ok(Self { servers })
    }

    pub fn to_nbt_bytes(&self) -> Result<Vec<u8>, GameProfileError> {
        let mut buf = Vec::new();
        write_root_nbt(&mut buf, &self.to_nbt())?;
        Ok(buf)
    }

    pub fn from_nbt_bytes(bytes: &[u8]) -> Result<Self, GameProfileError> {
        let (_, root) = decode_root(bytes)?;
        Self::from_nbt(&root)
    }

    pub fn load(path: impl AsRef<Path>) -> Result<Self, GameProfileError> {
        let path = path.as_ref();
        let bytes = fs::read(path).map_err(|source| super::profile_io(path, source))?;
        Self::from_nbt_bytes(&bytes)
    }

    /// Only a missing file creates a default list. Invalid files return an error.
    pub fn load_or_default(path: impl AsRef<Path>) -> Result<Self, GameProfileError> {
        match Self::load(path) {
            Ok(list) => Ok(list),
            Err(GameProfileError::Io { source, .. }) if source.kind() == ErrorKind::NotFound => Ok(Self::default()),
            Err(err) => Err(err),
        }
    }

    /// Replace the complete list. In-place client edits use ServerListFile to retain nonstandard NBT.
    pub fn save(&self, path: impl AsRef<Path>) -> Result<(), GameProfileError> {
        let path = path.as_ref();
        let bytes = self.to_nbt_bytes()?;
        super::save_checked(path, &bytes, |data| Self::from_nbt_bytes(data).map(|_| ()), super::profile_io)
    }
}

fn validate_entry(c: &NbtCompound) -> Result<(), GameProfileError> {
    if c.get_string("name").is_none() || c.get_string("ip").is_none() {
        return Err(GameProfileError::InvalidServersDat("each entry must have a string name and ip"));
    }
    if c.get("icon").is_some() && c.get_string("icon").is_none() {
        return Err(GameProfileError::InvalidServersDat("expected a string icon"));
    }
    for key in ["acceptTextures", "hideAddress"] {
        if c.get(key).is_some() && c.get_byte(key).is_none() {
            return Err(GameProfileError::InvalidServersDat("expected a byte for server flags"));
        }
    }
    Ok(())
}

pub(super) fn decode_root(bytes: &[u8]) -> Result<(String, NbtCompound), GameProfileError> {
    let mut cursor = Cursor::new(bytes);
    let root = read_named_root_nbt(&mut cursor)?;
    if cursor.position() != bytes.len() as u64 {
        return Err(GameProfileError::InvalidServersDat("unexpected data after the servers list"));
    }
    Ok(root)
}
