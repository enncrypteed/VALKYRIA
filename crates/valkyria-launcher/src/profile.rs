//! Launch profiles and their command-line and game settings.
use std::path::{Path, PathBuf};

use valkyria_auth::AccountSession;
use valkyria_settings::{ClientConfig, VanillaOptions};
use serde::{Deserialize, Serialize};

use crate::discovery::{DetectedInstall, load_options_from_install};

const DEFAULT_GAME_DIR: &str = ".valkyria";

/// Named client settings and an optional direct connection target.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LaunchProfile {
    pub name: String,
    pub username: String,
    /// Optional server address (`host` or `host:port`) passed via `--connect`.
    pub server_address: Option<String>,
    /// Path to the Minecraft 1.8.9 client jar (`--client-jar`).
    pub client_jar: PathBuf,
    /// Game data directory for saves, screenshots, and `options.txt`.
    pub game_dir: PathBuf,
    /// Vanilla 1.8.9 GUI scale (`0` = Auto, `1` = Small, `2` = Normal, `3` = Large).
    pub gui_scale: i32,
    /// Vertical field of view in degrees (`70.0` = Normal, `110.0` = Quake Pro).
    pub fov: f32,
    /// Enable optional PvP overlays for this launch.
    pub pvp_overlays: bool,
}

impl Default for LaunchProfile {
    fn default() -> Self {
        Self {
            name: "Muninn".to_owned(),
            // Changing the fallback username would change existing offline UUIDs.
            username: "Player".to_owned(),
            server_address: None,
            client_jar: PathBuf::from("client.zip"),
            game_dir: PathBuf::from(DEFAULT_GAME_DIR),
            gui_scale: 0,
            fov: 70.0,
            pvp_overlays: false,
        }
    }
}

impl LaunchProfile {
    /// Import GUI scale and FOV when the installation has readable settings.
    pub fn from_install(
        name: impl Into<String>,
        username: impl Into<String>,
        install: &DetectedInstall,
    ) -> Self {
        let mut profile = Self {
            name: name.into(),
            username: username.into(),
            client_jar: install.client_jar.clone(),
            game_dir: install
                .options_txt
                .as_ref()
                .and_then(|p| p.parent())
                .map(Path::to_path_buf)
                .unwrap_or_else(|| PathBuf::from(DEFAULT_GAME_DIR)),
            ..Self::default()
        };

        if let Ok(Some(opts)) = load_options_from_install(install) {
            profile.gui_scale = i32::from(opts.gui_scale);
            profile.fov = opts.fov_degrees();
        }

        profile
    }

    /// Omit the direct connection arguments for a blank address.
    pub fn to_client_args(&self) -> Vec<String> {
        let mut args = vec![
            "--client-jar".to_owned(),
            self.client_jar.to_string_lossy().into_owned(),
            "--user".to_owned(),
            self.username.clone(),
        ];

        if let Some(addr) = self
            .server_address
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            args.push("--connect".to_owned());
            args.push(addr.to_owned());
        }

        args
    }

    /// Builds an offline [`AccountSession`] matching vanilla 1.8.9 UUID v3 rules.
    pub fn offline_session(&self) -> AccountSession {
        AccountSession::offline(&self.username)
    }

    pub fn to_client_config(&self) -> ClientConfig {
        let mut cfg = ClientConfig::default();
        cfg.graphics.pvp_overlays_enabled = self.pvp_overlays;
        cfg
    }

    pub fn apply_to_vanilla_options(&self, options: &mut VanillaOptions) {
        options.gui_scale = self.gui_scale.clamp(0, 3) as u8;
        options.set_fov_degrees(self.fov);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_dir::TestDir;
    use std::fs;

    #[test]
    fn to_client_args_with_and_without_server() {
        let mut profile = LaunchProfile {
            name: "Local PvP".to_owned(),
            username: "Steve".to_owned(),
            server_address: Some("127.0.0.1:25565".to_owned()),
            client_jar: PathBuf::from("C:/mc/1.8.9.jar"),
            game_dir: PathBuf::from("C:/mc"),
            gui_scale: 2,
            fov: 90.0,
            pvp_overlays: true,
        };

        assert_eq!(
            profile.to_client_args(),
            vec![
                "--client-jar",
                "C:/mc/1.8.9.jar",
                "--user",
                "Steve",
                "--connect",
                "127.0.0.1:25565",
            ]
        );

        profile.server_address = None;
        assert_eq!(
            profile.to_client_args(),
            vec!["--client-jar", "C:/mc/1.8.9.jar", "--user", "Steve"]
        );

        profile.server_address = Some("   ".to_owned());
        assert_eq!(
            profile.to_client_args(),
            vec!["--client-jar", "C:/mc/1.8.9.jar", "--user", "Steve"]
        );
    }

    #[test]
    fn save_and_load_profiles_roundtrip() {
        let dir = TestDir::new();
        let temp_path = dir.path().join("profiles.json");

        let profiles = vec![
            LaunchProfile::default(),
            LaunchProfile {
                name: "Private server".to_owned(),
                username: "Notch".to_owned(),
                server_address: Some("play.example.org:25565".to_owned()),
                client_jar: PathBuf::from("client.zip"),
                game_dir: PathBuf::from("profiles/private"),
                gui_scale: 3,
                fov: 95.0,
                pvp_overlays: true,
            },
        ];

        fs::write(&temp_path, serde_json::to_vec_pretty(&profiles).unwrap()).unwrap();
        let loaded: Vec<LaunchProfile> = serde_json::from_slice(&fs::read(&temp_path).unwrap()).unwrap();
        assert_eq!(loaded, profiles);

        let session = loaded[1].offline_session();
        assert_eq!(session.username, "Notch");
        assert_eq!(session.uuid, "b50ad385-829d-3141-a216-7e7d7539ba7f");

        let mut opts = VanillaOptions::default();
        loaded[1].apply_to_vanilla_options(&mut opts);
        assert_eq!(opts.gui_scale, 3);
        assert!((opts.fov_degrees() - 95.0).abs() < 1e-4);

        let cfg = loaded[1].to_client_config();
        assert!(cfg.graphics.pvp_overlays_enabled);
    }

    #[test]
    fn from_install_imports_vanilla_options_txt() {
        let dir = TestDir::new();
        let temp_dir = dir.path();
        let options_path = temp_dir.join("options.txt");
        fs::write(&options_path, "fov:0.5\nguiScale:2\n").unwrap();

        let install = DetectedInstall {
            source: crate::discovery::InstallSource::OfficialLauncher,
            client_jar: PathBuf::from("C:/mc/versions/1.8.9/1.8.9.jar"),
            assets_dir: None,
            options_txt: Some(options_path),
            sha1_verified: true,
        };

        let profile = LaunchProfile::from_install("Imported", "Alex", &install);
        assert_eq!(profile.name, "Imported");
        assert_eq!(profile.username, "Alex");
        assert_eq!(profile.client_jar, install.client_jar);
        assert_eq!(profile.game_dir, temp_dir);
        assert_eq!(profile.gui_scale, 2);
        assert!((profile.fov - 90.0).abs() < 1e-4);
        assert!(!profile.pvp_overlays);
    }
}
