//! Launcher screens, server addresses and game settings.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use valkyria_nbt::NbtError;
use valkyria_settings::{SettingsError, SoundCategory, VanillaOptions};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Default local server display name seeded into a fresh [`VanillaServerList`].
pub const DEFAULT_LOCAL_SERVER_NAME: &str = "Local 1.8.9 Server";

/// Default local server address seeded into a fresh [`VanillaServerList`].
pub const DEFAULT_LOCAL_SERVER_IP: &str = "127.0.0.1:25565";

/// Default Minecraft 1.8.9 server port when omitted from an address string.
pub const DEFAULT_MINECRAFT_PORT: u16 = 25565;

/// Vanilla 1.8.9 minimum FOV in degrees (`GameSettings.Options.FOV`).
pub const FOV_MIN_DEGREES: f32 = 30.0;

/// Vanilla 1.8.9 maximum FOV in degrees (`GameSettings.Options.FOV`, Quake Pro).
pub const FOV_MAX_DEGREES: f32 = 110.0;

/// Vanilla 1.8.9 minimum render distance in chunks.
pub const RENDER_DISTANCE_MIN: u8 = 2;

/// Vanilla 1.8.9 maximum render distance in chunks.
pub const RENDER_DISTANCE_MAX: u8 = 32;

/// Gamma written to `options.txt` when Fullbright is enabled.
pub const FULLBRIGHT_GAMMA: f32 = 10.0;

/// Gamma threshold above which `options.txt` is treated as Fullbright enabled.
pub const FULLBRIGHT_GAMMA_THRESHOLD: f32 = 1.5;

/// Errors returned by `servers.dat` NBT persistence, saved world scanning, and
/// client startup screen transitions.
#[derive(Debug, Error)]
pub enum GameProfileError {
    #[error("I/O error at '{path}': {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("NBT error: {0}")]
    Nbt(#[from] NbtError),
    #[error("settings error: {0}")]
    Settings(#[from] SettingsError),
    #[error("invalid server address: '{0}'")]
    InvalidServerAddress(String),
    #[error("invalid servers.dat NBT: {0}")]
    InvalidServersDat(&'static str),
    #[error("invalid level.dat at '{path}': {reason}")]
    InvalidLevelDat { path: PathBuf, reason: &'static str },
    #[error("no multiplayer server is selected")]
    NoServerSelected,
    #[error("servers.dat changed since loading. Refresh before editing")]
    ServerListChanged,
    #[error("servers.dat could not be loaded. Restore the file before editing")]
    ServerListReadOnly,
    #[error("saved server index {0} is no longer available")]
    InvalidServerIndex(usize),
}

// Keep established public paths while both disk formats share one server model.
pub use crate::servers_dat::{ServerEntry as VanillaServerEntry, VanillaServerList};

mod worlds;

pub use worlds::SavedWorldSummary;
use worlds::{scan_saves_directory, scan_saves_with_local_test_server};

/// High-level button actions available from the Minecraft 1.8.9 Main Menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MainMenuAction {
    Singleplayer,
    Multiplayer,
    Options,
    Quit,
}

/// Parses a Minecraft 1.8.9 server address (`"host"`, `"host:port"`, `"[ipv6]"`, or
/// `"[ipv6]:port"`) into `(host, port)`, defaulting to port `25565`.
pub fn parse_server_address(address: &str) -> Result<(String, u16), GameProfileError> {
    let trimmed = address.trim();
    if trimmed.is_empty() {
        return Err(GameProfileError::InvalidServerAddress(address.to_owned()));
    }

    if let Some(rest) = trimmed.strip_prefix('[') {
        let Some(end_bracket) = rest.find(']') else {
            return Err(GameProfileError::InvalidServerAddress(address.to_owned()));
        };
        let host = rest[..end_bracket].trim();
        if host.is_empty() {
            return Err(GameProfileError::InvalidServerAddress(address.to_owned()));
        }
        let tail = rest[end_bracket + 1..].trim();
        let port = if tail.is_empty() {
            DEFAULT_MINECRAFT_PORT
        } else if let Some(port_str) = tail.strip_prefix(':') {
            parse_port(port_str, address)?
        } else {
            return Err(GameProfileError::InvalidServerAddress(address.to_owned()));
        };
        return Ok((host.to_owned(), port));
    }

    if let Some((host_part, port_part)) = trimmed.rsplit_once(':') {
        // Reject unbracketed IPv6 literals containing multiple colons.
        if host_part.contains(':') {
            return Err(GameProfileError::InvalidServerAddress(address.to_owned()));
        }
        let host = host_part.trim();
        if host.is_empty() {
            return Err(GameProfileError::InvalidServerAddress(address.to_owned()));
        }
        let port = parse_port(port_part, address)?;
        return Ok((host.to_owned(), port));
    }

    Ok((trimmed.to_owned(), DEFAULT_MINECRAFT_PORT))
}

fn parse_port(port_str: &str, original: &str) -> Result<u16, GameProfileError> {
    let trimmed = port_str.trim();
    let port = trimmed
        .parse::<u16>()
        .map_err(|_| GameProfileError::InvalidServerAddress(original.to_owned()))?;
    if port == 0 {
        return Err(GameProfileError::InvalidServerAddress(original.to_owned()));
    }
    Ok(port)
}

/// Active screen and its state. Opening a new screen replaces the previous selection.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub enum AppScreenFlow {
    #[default]
    MainMenu,
    Singleplayer {
        worlds: Vec<SavedWorldSummary>,
        selected: Option<usize>,
    },
    Multiplayer {
        servers: VanillaServerList,
        selected: Option<usize>,
        direct_connect_ip: String,
        adding_server: bool,
    },
    Options {
        /// Vertical field of view in degrees (`30.0..=110.0`, default `70.0`).
        fov: f32,
        /// Raw mouse sensitivity (`0.0..=1.0`, default `0.5` = 100%).
        sensitivity: f32,
        /// Render distance in chunks (`2..=32`, default `12`).
        render_distance: u8,
        /// Master sound volume (`0.0..=1.0`, default `1.0`).
        master_volume: f32,
        /// Vanilla GUI scale (`0` = Auto, `1` = Small, `2` = Normal, `3` = Large).
        gui_scale: u8,
        /// Camera view bobbing toggle (`bobView`).
        view_bobbing: bool,
        /// Smooth lighting / ambient occlusion (`ao > 0`).
        smooth_lighting: bool,
        /// Enabled when gamma exceeds [`FULLBRIGHT_GAMMA_THRESHOLD`].
        fullbright: bool,
    },
    Connecting {
        host: String,
        port: u16,
        username: String,
        status_text: String,
    },
    Disconnected {
        reason: String,
    },
    InGame,
}

impl AppScreenFlow {
    pub const fn new() -> Self {
        Self::MainMenu
    }

    pub const fn screen_title(&self) -> &'static str {
        match self {
            Self::MainMenu => "Main Menu",
            Self::Singleplayer { .. } => "Select World",
            Self::Multiplayer {
                adding_server: true, ..
            } => "Edit Server Info",
            Self::Multiplayer { .. } => "Play Multiplayer",
            Self::Options { .. } => "Options",
            Self::Connecting { .. } => "Connecting to the server...",
            Self::Disconnected { .. } => "Connection Lost",
            Self::InGame => "In Game",
        }
    }

    pub const fn is_main_menu(&self) -> bool {
        matches!(self, Self::MainMenu)
    }

    pub const fn is_in_game(&self) -> bool {
        matches!(self, Self::InGame)
    }

    pub const fn is_connecting(&self) -> bool {
        matches!(self, Self::Connecting { .. })
    }

    pub const fn is_disconnected(&self) -> bool {
        matches!(self, Self::Disconnected { .. })
    }

    /// Load the requested screen from disk. Only Quit returns true.
    pub fn handle_main_menu_action(
        &mut self,
        action: MainMenuAction,
        saves_dir: impl AsRef<Path>,
        servers_dat: impl AsRef<Path>,
        options_txt: impl AsRef<Path>,
    ) -> Result<bool, GameProfileError> {
        match action {
            MainMenuAction::Singleplayer => {
                self.open_singleplayer_from_dir(saves_dir)?;
                Ok(false)
            }
            MainMenuAction::Multiplayer => {
                self.open_multiplayer_from_file(servers_dat)?;
                Ok(false)
            }
            MainMenuAction::Options => {
                self.open_options_from_file(options_txt)?;
                Ok(false)
            }
            MainMenuAction::Quit => Ok(true),
        }
    }

    pub fn open_singleplayer(&mut self, worlds: Vec<SavedWorldSummary>) {
        let selected = (!worlds.is_empty()).then_some(0);
        *self = Self::Singleplayer { worlds, selected };
    }

    pub fn open_singleplayer_from_dir(
        &mut self,
        saves_dir: impl AsRef<Path>,
    ) -> Result<(), GameProfileError> {
        let worlds = scan_saves_directory(saves_dir)?;
        self.open_singleplayer(worlds);
        Ok(())
    }

    /// Include worlds from the local test server in the singleplayer picker.
    pub fn open_singleplayer_with_local_test_server(
        &mut self,
        saves_dir: impl AsRef<Path>,
        workspace_root: impl AsRef<Path>,
    ) -> Result<(), GameProfileError> {
        let worlds = scan_saves_with_local_test_server(saves_dir, workspace_root)?;
        self.open_singleplayer(worlds);
        Ok(())
    }

    pub fn select_world(&mut self, idx: usize) -> bool {
        if let Self::Singleplayer { worlds, selected } = self
            && idx < worlds.len()
        {
            *selected = Some(idx);
            true
        } else {
            false
        }
    }

    pub fn selected_world(&self) -> Option<&SavedWorldSummary> {
        if let Self::Singleplayer { worlds, selected } = self {
            selected.and_then(|idx| worlds.get(idx))
        } else {
            None
        }
    }

    /// Enter the selected world, leaving the picker open on an invalid selection.
    pub fn launch_selected_world(&mut self) -> Option<SavedWorldSummary> {
        let Self::Singleplayer {
            worlds,
            selected: Some(index),
        } = self
        else {
            return None;
        };
        if *index >= worlds.len() {
            return None;
        }
        let world = worlds.swap_remove(*index);
        *self = Self::InGame;
        Some(world)
    }

    pub fn open_multiplayer(&mut self, servers: VanillaServerList) {
        let selected = (!servers.is_empty()).then_some(0);
        *self = Self::Multiplayer {
            servers,
            selected,
            direct_connect_ip: String::new(),
            adding_server: false,
        };
    }

    /// Use the default local server when the file is missing.
    pub fn open_multiplayer_from_file(
        &mut self,
        servers_dat: impl AsRef<Path>,
    ) -> Result<(), GameProfileError> {
        let servers = VanillaServerList::load_or_default(servers_dat)?;
        self.open_multiplayer(servers);
        Ok(())
    }

    /// Return false outside the server browser.
    pub fn save_multiplayer_servers(
        &self,
        servers_dat: impl AsRef<Path>,
    ) -> Result<bool, GameProfileError> {
        if let Self::Multiplayer { servers, .. } = self {
            servers.save(servers_dat)?;
            Ok(true)
        } else {
            Ok(false)
        }
    }

    pub fn select_server(&mut self, idx: usize) -> bool {
        if let Self::Multiplayer {
            servers, selected, ..
        } = self
            && idx < servers.len()
        {
            *selected = Some(idx);
            true
        } else {
            false
        }
    }

    pub fn selected_server(&self) -> Option<&VanillaServerEntry> {
        if let Self::Multiplayer {
            servers, selected, ..
        } = self
        {
            selected.and_then(|idx| servers.get(idx))
        } else {
            None
        }
    }

    pub fn begin_add_server(&mut self) -> bool {
        if let Self::Multiplayer { adding_server, .. } = self {
            *adding_server = true;
            true
        } else {
            false
        }
    }

    pub fn cancel_add_server(&mut self) -> bool {
        if let Self::Multiplayer { adding_server, .. } = self {
            *adding_server = false;
            true
        } else {
            false
        }
    }

    /// Select the new entry, close the dialog and return the new index.
    pub fn confirm_add_server(&mut self, name: impl Into<String>, ip: impl Into<String>) -> Option<usize> {
        if let Self::Multiplayer {
            servers,
            selected,
            adding_server,
            ..
        } = self
        {
            let idx = servers.add_server(name, ip);
            *selected = Some(idx);
            *adding_server = false;
            Some(idx)
        } else {
            None
        }
    }

    /// Select the next entry, or the preceding one when removing the last row.
    pub fn remove_selected_server(&mut self) -> Option<VanillaServerEntry> {
        if let Self::Multiplayer {
            servers, selected, ..
        } = self
        {
            let idx = (*selected)?;
            let removed = servers.remove_server(idx)?;
            if servers.is_empty() {
                *selected = None;
            } else {
                *selected = Some(idx.min(servers.len() - 1));
            }
            Some(removed)
        } else {
            None
        }
    }

    /// Keep the moved server selected.
    pub fn move_selected_server_up(&mut self) -> bool {
        if let Self::Multiplayer {
            servers, selected, ..
        } = self
            && let Some(idx) = *selected
            && servers.move_up(idx)
        {
            *selected = Some(idx - 1);
            true
        } else {
            false
        }
    }

    /// Keep the moved server selected.
    pub fn move_selected_server_down(&mut self) -> bool {
        if let Self::Multiplayer {
            servers, selected, ..
        } = self
            && let Some(idx) = *selected
            && servers.move_down(idx)
        {
            *selected = Some(idx + 1);
            true
        } else {
            false
        }
    }

    pub fn set_direct_connect_ip(&mut self, ip: impl Into<String>) -> bool {
        if let Self::Multiplayer {
            direct_connect_ip, ..
        } = self
        {
            *direct_connect_ip = ip.into();
            true
        } else {
            false
        }
    }

    pub fn connect_to_selected_server(
        &mut self,
        username: impl Into<String>,
    ) -> Result<(), GameProfileError> {
        let server = self.selected_server().ok_or(GameProfileError::NoServerSelected)?;
        let (host, port) = parse_server_address(&server.ip)?;
        self.connect(host, port, username);
        Ok(())
    }

    /// Use the current contents of the direct connect field.
    pub fn connect_direct_current(&mut self, username: impl Into<String>) -> Result<(), GameProfileError> {
        let Self::Multiplayer {
            direct_connect_ip, ..
        } = self
        else {
            return Err(GameProfileError::NoServerSelected);
        };
        let (host, port) = parse_server_address(direct_connect_ip)?;
        self.connect(host, port, username);
        Ok(())
    }

    pub fn connect_direct(
        &mut self,
        address: &str,
        username: impl Into<String>,
    ) -> Result<(), GameProfileError> {
        let (host, port) = parse_server_address(address)?;
        self.connect(host, port, username);
        Ok(())
    }

    pub fn connect(&mut self, host: impl Into<String>, port: u16, username: impl Into<String>) {
        let host = host.into();
        let status_text = format!("Connecting to {host}:{port}...");
        *self = Self::Connecting {
            host,
            port,
            username: username.into(),
            status_text,
        };
    }

    pub fn update_connecting_status(&mut self, status_text: impl Into<String>) -> bool {
        if let Self::Connecting {
            status_text: current, ..
        } = self
        {
            *current = status_text.into();
            true
        } else {
            false
        }
    }

    pub fn enter_game(&mut self) {
        *self = Self::InGame;
    }

    pub fn disconnect(&mut self, reason: impl Into<String>) {
        *self = Self::Disconnected {
            reason: reason.into(),
        };
    }

    pub fn back_to_main_menu(&mut self) {
        *self = Self::MainMenu;
    }

    pub fn options_from_vanilla(options: &VanillaOptions) -> Self {
        Self::Options {
            fov: options.fov_degrees().clamp(FOV_MIN_DEGREES, FOV_MAX_DEGREES),
            sensitivity: options.mouse_sensitivity.clamp(0.0, 1.0),
            render_distance: options
                .render_distance
                .clamp(RENDER_DISTANCE_MIN, RENDER_DISTANCE_MAX),
            master_volume: options.sound_level(SoundCategory::Master).clamp(0.0, 1.0),
            gui_scale: options.gui_scale.min(3),
            view_bobbing: options.bob_view,
            smooth_lighting: options.ao > 0,
            fullbright: options.gamma > FULLBRIGHT_GAMMA_THRESHOLD,
        }
    }

    pub fn open_options(&mut self, options: &VanillaOptions) {
        *self = Self::options_from_vanilla(options);
    }

    /// Use defaults if the file is missing.
    pub fn open_options_from_file(
        &mut self,
        options_txt: impl AsRef<Path>,
    ) -> Result<(), GameProfileError> {
        let options = load_vanilla_options_or_default(options_txt)?;
        self.open_options(&options);
        Ok(())
    }

    /// Update only the displayed settings, preserving other options and unknown keys.
    pub fn apply_options_to(&self, options: &mut VanillaOptions) -> bool {
        let Self::Options {
            fov,
            sensitivity,
            render_distance,
            master_volume,
            gui_scale,
            view_bobbing,
            smooth_lighting,
            fullbright,
        } = *self
        else {
            return false;
        };

        options.set_fov_degrees(fov.clamp(FOV_MIN_DEGREES, FOV_MAX_DEGREES));
        options.mouse_sensitivity = sensitivity.clamp(0.0, 1.0);
        options.render_distance = render_distance.clamp(RENDER_DISTANCE_MIN, RENDER_DISTANCE_MAX);
        options.set_sound_level(SoundCategory::Master, master_volume.clamp(0.0, 1.0));
        options.gui_scale = gui_scale.min(3);
        options.bob_view = view_bobbing;
        options.ao = if smooth_lighting { 2 } else { 0 };
        if fullbright {
            options.gamma = FULLBRIGHT_GAMMA;
        } else if options.gamma > FULLBRIGHT_GAMMA_THRESHOLD {
            options.gamma = 0.0;
        }
        true
    }

    /// Merge edits into the existing file. Return false outside the options screen.
    pub fn save_options_to_file(&self, options_txt: impl AsRef<Path>) -> Result<bool, GameProfileError> {
        if !matches!(self, Self::Options { .. }) {
            return Ok(false);
        }
        let path = options_txt.as_ref();
        let mut vanilla = load_vanilla_options_or_default(path)?;
        self.apply_options_to(&mut vanilla);
        vanilla.save_file(path)?;
        Ok(true)
    }

    pub fn save_options_and_return_to_menu(
        &mut self,
        options_txt: impl AsRef<Path>,
    ) -> Result<bool, GameProfileError> {
        let saved = self.save_options_to_file(options_txt)?;
        if saved {
            self.back_to_main_menu();
        }
        Ok(saved)
    }

    pub fn set_fov(&mut self, fov_degrees: f32) -> bool {
        if let Self::Options { fov, .. } = self {
            *fov = fov_degrees.clamp(FOV_MIN_DEGREES, FOV_MAX_DEGREES);
            true
        } else {
            false
        }
    }

    pub fn set_sensitivity(&mut self, value: f32) -> bool {
        if let Self::Options { sensitivity, .. } = self {
            *sensitivity = value.clamp(0.0, 1.0);
            true
        } else {
            false
        }
    }

    pub fn set_render_distance(&mut self, chunks: u8) -> bool {
        if let Self::Options { render_distance, .. } = self {
            *render_distance = chunks.clamp(RENDER_DISTANCE_MIN, RENDER_DISTANCE_MAX);
            true
        } else {
            false
        }
    }

    pub fn set_master_volume(&mut self, volume: f32) -> bool {
        if let Self::Options { master_volume, .. } = self {
            *master_volume = volume.clamp(0.0, 1.0);
            true
        } else {
            false
        }
    }

    /// Cycle through Auto, Small, Normal and Large.
    pub fn cycle_gui_scale(&mut self) -> Option<u8> {
        if let Self::Options { gui_scale, .. } = self {
            *gui_scale = (*gui_scale + 1) % 4;
            Some(*gui_scale)
        } else {
            None
        }
    }

    pub fn toggle_view_bobbing(&mut self) -> Option<bool> {
        if let Self::Options { view_bobbing, .. } = self {
            *view_bobbing = !*view_bobbing;
            Some(*view_bobbing)
        } else {
            None
        }
    }

    pub fn toggle_smooth_lighting(&mut self) -> Option<bool> {
        if let Self::Options { smooth_lighting, .. } = self {
            *smooth_lighting = !*smooth_lighting;
            Some(*smooth_lighting)
        } else {
            None
        }
    }

    pub fn toggle_fullbright(&mut self) -> Option<bool> {
        if let Self::Options { fullbright, .. } = self {
            *fullbright = !*fullbright;
            Some(*fullbright)
        } else {
            None
        }
    }
}

fn load_vanilla_options_or_default(path: impl AsRef<Path>) -> Result<VanillaOptions, GameProfileError> {
    match VanillaOptions::load_file(path) {
        Ok(opts) => Ok(opts),
        Err(SettingsError::ReadFile { source, .. }) if source.kind() == ErrorKind::NotFound => {
            Ok(VanillaOptions::default())
        }
        Err(err) => Err(GameProfileError::Settings(err)),
    }
}

#[cfg(test)]
mod tests;
