//! Find local Minecraft 1.8.9 archives and their associated options and assets.

use std::collections::HashSet;
use std::env;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use valkyria_assets::VanillaAssets;
use valkyria_settings::VanillaOptions;
use serde::{Deserialize, Serialize};

use crate::LauncherError;

/// Installation origin. Keep the original serialized identifiers for saved profiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InstallSource {
    LocalWorkspace,
    OfficialLauncher,
    #[serde(rename = "prism_launcher")]
    InstanceLibrary,
    #[serde(rename = "multi_mc")]
    LegacyInstanceLibrary,
    #[serde(rename = "feather_client")]
    VersionCache,
    #[serde(rename = "lunar_client")]
    OfflineCache,
    CustomDir,
}

const VERSION_JAR: &str = "versions/1.8.9/1.8.9.jar";
const LIBRARY_JAR: &str = "libraries/com/mojang/minecraft/1.8.9/minecraft-1.8.9-client.jar";

impl InstallSource {
    /// Describe the location independently of its on-disk directory name.
    pub const fn label(self) -> &'static str {
        match self {
            Self::LocalWorkspace => "Local workspace",
            Self::OfficialLauncher => "Minecraft installation",
            Self::InstanceLibrary | Self::LegacyInstanceLibrary => "Instance library",
            Self::VersionCache => "Version cache",
            Self::OfflineCache => "Offline cache",
            Self::CustomDir => "Custom path",
        }
    }

    fn archives(self) -> &'static [&'static str] {
        match self {
            Self::LocalWorkspace => &[
                "client.zip",
                "1.8.9.jar",
                VERSION_JAR,
                ".minecraft/versions/1.8.9/1.8.9.jar",
            ],
            Self::CustomDir => &[
                "client.zip",
                "1.8.9.jar",
                "minecraft-1.8.9-client.jar",
                VERSION_JAR,
                LIBRARY_JAR,
                ".minecraft/versions/1.8.9/1.8.9.jar",
            ],
            Self::OfficialLauncher => &[VERSION_JAR],
            Self::InstanceLibrary | Self::LegacyInstanceLibrary => &[LIBRARY_JAR, VERSION_JAR],
            Self::VersionCache => &[
                VERSION_JAR,
                "client/1.8.9/1.8.9.jar",
                "client/1.8.9.jar",
                LIBRARY_JAR,
            ],
            Self::OfflineCache => &[
                "offline/multiver/1.8.9.jar",
                "offline/1.8.9/1.8.9.jar",
                VERSION_JAR,
                LIBRARY_JAR,
            ],
        }
    }

    const fn priority(self) -> u8 {
        match self {
            Self::LocalWorkspace => 0,
            Self::OfficialLauncher => 1,
            Self::InstanceLibrary => 2,
            Self::LegacyInstanceLibrary => 3,
            Self::OfflineCache => 4,
            Self::VersionCache => 5,
            Self::CustomDir => 6,
        }
    }
}

impl fmt::Display for InstallSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// A discovered Minecraft 1.8.9 client installation on disk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetectedInstall {
    pub source: InstallSource,
    /// Path to the `1.8.9.jar` (or `client.zip`) archive.
    pub client_jar: PathBuf,
    /// Optional path to the accompanying `assets` directory (sounds, indexes, objects).
    pub assets_dir: Option<PathBuf>,
    pub options_txt: Option<PathBuf>,
    /// `true` if the jar's SHA-1 matches [`valkyria_assets::VANILLA_189_CLIENT_SHA1`].
    pub sha1_verified: bool,
}

/// Loads vanilla 1.8.9 `options.txt` from a [`DetectedInstall`], if one was found.
pub(crate) fn load_options_from_install(
    install: &DetectedInstall,
) -> Result<Option<VanillaOptions>, LauncherError> {
    match &install.options_txt {
        Some(path) if path.is_file() => Ok(Some(VanillaOptions::load_file(path)?)),
        _ => Ok(None),
    }
}

/// Search local files, caller-supplied paths and known caches, in that order.
/// Keep the first occurrence of each canonical path. Verified archives sort first.
pub fn discover_189_installs(extra_dirs: &[PathBuf]) -> Vec<DetectedInstall> {
    let roots = cache_roots();
    let mut search = Search::default();
    let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    search.directory(InstallSource::LocalWorkspace, &cwd);
    for path in extra_dirs {
        if path.is_file() {
            let parent = path.parent().unwrap_or_else(|| Path::new("."));
            search.file(InstallSource::CustomDir, parent, path.clone());
        } else if path.is_dir() {
            search.directory(InstallSource::CustomDir, path);
        }
    }

    // Some version caches share assets with the standard installation.
    search.shared_assets = roots
        .iter()
        .filter(|(source, _)| *source == InstallSource::OfficialLauncher)
        .find_map(|(_, root)| existing_dir(root.join("assets")));
    for (source, root) in roots {
        search.directory(source, &root);
    }
    search
        .installs
        .sort_by_key(|i| (!i.sha1_verified, i.source.priority()));
    search.installs
}

#[derive(Default)]
struct Search {
    seen: HashSet<PathBuf>,
    installs: Vec<DetectedInstall>,
    shared_assets: Option<PathBuf>,
}

impl Search {
    fn directory(&mut self, source: InstallSource, root: &Path) {
        for name in source.archives() {
            let jar = root.join(name);
            if jar.is_file() {
                self.file(source, root, jar);
            }
        }
    }

    fn file(&mut self, source: InstallSource, root: &Path, client_jar: PathBuf) {
        let canonical = fs::canonicalize(&client_jar).unwrap_or_else(|_| client_jar.clone());
        if !self.seen.insert(canonical) {
            return;
        }
        let Ok(summary) = VanillaAssets::inspect(&client_jar) else {
            return;
        };
        if !summary.matches_vanilla_189
            && summary.block_textures == 0
            && summary.blockstates == 0
            && summary.block_models == 0
        {
            return;
        }

        // Scan instance directories only for usable, distinct archives.
        let (assets_dir, options_txt) = self.metadata(source, root, &client_jar);
        self.installs.push(DetectedInstall {
            source,
            client_jar,
            assets_dir,
            options_txt,
            sha1_verified: summary.matches_vanilla_189,
        });
    }

    fn metadata(
        &self,
        source: InstallSource,
        root: &Path,
        client_jar: &Path,
    ) -> (Option<PathBuf>, Option<PathBuf>) {
        use InstallSource::*;
        let base = match source {
            LocalWorkspace | CustomDir => infer_minecraft_root(client_jar).unwrap_or(root),
            _ => root,
        };
        let assets = existing_dir(base.join("assets")).or_else(|| match source {
            LocalWorkspace | CustomDir if base != root => existing_dir(root.join("assets")),
            VersionCache => self.shared_assets.clone(),
            OfflineCache => existing_dir(root.join("textures")).or_else(|| self.shared_assets.clone()),
            _ => None,
        });
        let options = match source {
            InstanceLibrary | LegacyInstanceLibrary => find_instance_options(&root.join("instances")),
            _ => existing_file(base.join("options.txt")).or_else(|| {
                if base != root {
                    existing_file(root.join("options.txt"))
                } else {
                    None
                }
            }),
        };
        (assets, options)
    }
}

fn cache_roots() -> Vec<(InstallSource, PathBuf)> {
    use InstallSource::*;
    let home = env_path("HOME").or_else(|| env_path("USERPROFILE"));
    let roaming = env_path("APPDATA");
    let local = env_path("LOCALAPPDATA");
    let xdg = env_path("XDG_DATA_HOME");
    [
        (OfficialLauncher, &roaming, ".minecraft"),
        (OfficialLauncher, &home, ".minecraft"),
        (OfficialLauncher, &home, "Library/Application Support/minecraft"),
        (InstanceLibrary, &roaming, "PrismLauncher"),
        (InstanceLibrary, &xdg, "PrismLauncher"),
        (InstanceLibrary, &home, ".local/share/PrismLauncher"),
        (
            InstanceLibrary,
            &home,
            ".var/app/org.prismlauncher.PrismLauncher/data/PrismLauncher",
        ),
        (
            InstanceLibrary,
            &home,
            "Library/Application Support/PrismLauncher",
        ),
        (LegacyInstanceLibrary, &roaming, "MultiMC"),
        (LegacyInstanceLibrary, &local, "MultiMC"),
        (LegacyInstanceLibrary, &xdg, "MultiMC"),
        (LegacyInstanceLibrary, &home, ".local/share/MultiMC"),
        (
            LegacyInstanceLibrary,
            &home,
            "Library/Application Support/MultiMC",
        ),
        (VersionCache, &roaming, ".feather"),
        (VersionCache, &roaming, "Feather"),
        (VersionCache, &local, "Feather"),
        (VersionCache, &home, ".feather"),
        (VersionCache, &home, "Library/Application Support/feather"),
        (OfflineCache, &home, ".lunarclient"),
        (OfflineCache, &roaming, ".lunarclient"),
    ]
    .into_iter()
    .filter_map(|(source, parent, name)| parent.as_ref().map(|root| (source, root.join(name))))
    .collect()
}

fn find_instance_options(instances_dir: &Path) -> Option<PathBuf> {
    let entries = fs::read_dir(instances_dir).ok()?;
    for entry in entries.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        for rel in [".minecraft/options.txt", "minecraft/options.txt", "options.txt"] {
            let candidate = dir.join(rel);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn infer_minecraft_root(jar_path: &Path) -> Option<&Path> {
    let parent = jar_path.parent()?;
    if parent.file_name().is_some_and(|n| n == "1.8.9")
        && let Some(grandparent) = parent.parent()
    {
        if grandparent.file_name().is_some_and(|n| n == "versions") {
            return grandparent.parent();
        }
        if grandparent.file_name().is_some_and(|n| n == "minecraft") {
            // libraries/com/mojang/minecraft/1.8.9/<jar>
            return grandparent
                .parent()
                .and_then(Path::parent)
                .and_then(Path::parent)
                .and_then(Path::parent);
        }
    }
    Some(parent)
}

fn env_path(var: &str) -> Option<PathBuf> {
    env::var_os(var).filter(|v| !v.is_empty()).map(PathBuf::from)
}

fn existing_dir(path: PathBuf) -> Option<PathBuf> {
    path.is_dir().then_some(path)
}

fn existing_file(path: PathBuf) -> Option<PathBuf> {
    path.is_file().then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_dir::TestDir;
    use valkyria_assets::VANILLA_189_CLIENT_SHA1;

    fn fixture_dir() -> PathBuf {
        env_path("VALK_TEST_JAR_DIR")
            .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."))
    }

    #[test]
    fn discovers_and_sha1_verifies_local_client_zip() {
        let workspace_dir = fixture_dir();
        let client_zip = workspace_dir.join("client.zip");
        assert!(
            client_zip.is_file(),
            "expected official 1.8.9 client.zip at {}",
            client_zip.display()
        );

        let summary = VanillaAssets::inspect(&client_zip).expect("inspect client.zip");
        assert_eq!(summary.sha1, VANILLA_189_CLIENT_SHA1);
        assert!(summary.matches_vanilla_189);

        let installs = discover_189_installs(std::slice::from_ref(&workspace_dir));
        let canonical_target = fs::canonicalize(&client_zip).unwrap();

        let matched = installs
            .iter()
            .find(|inst| {
                fs::canonicalize(&inst.client_jar)
                    .map(|p| p == canonical_target)
                    .unwrap_or(false)
            })
            .expect("client.zip should be discovered");

        assert!(
            matched.sha1_verified,
            "local client.zip must pass official 1.8.9 SHA-1 verification"
        );
    }

    #[test]
    fn discovers_direct_jar_path_and_deduplicates() {
        let client_zip = fixture_dir().join("client.zip");
        let installs = discover_189_installs(&[client_zip.clone(), client_zip.clone()]);
        let canonical_target = fs::canonicalize(&client_zip).unwrap();

        let match_count = installs
            .iter()
            .filter(|inst| {
                fs::canonicalize(&inst.client_jar)
                    .map(|p| p == canonical_target)
                    .unwrap_or(false)
            })
            .count();

        assert_eq!(match_count, 1, "duplicate jar paths must be deduplicated");
    }

    #[test]
    fn metadata_follows_layout_and_fallback_order() {
        use InstallSource::*;
        let fixture = TestDir::new();
        let root = fixture.path();
        let shared = root.join("shared");
        let search = Search {
            shared_assets: Some(shared.clone()),
            ..Default::default()
        };
        let client = root.join(VERSION_JAR);
        let options = root.join("options.txt");
        fs::write(&options, "").unwrap();
        let instance = root.join("instances/private/.minecraft/options.txt");
        fs::create_dir_all(instance.parent().unwrap()).unwrap();
        fs::write(&instance, "").unwrap();
        for source in [InstanceLibrary, LegacyInstanceLibrary] {
            assert_eq!(
                search.metadata(source, root, &client),
                (None, Some(instance.clone()))
            );
        }
        for source in [OfflineCache, VersionCache] {
            assert_eq!(
                search.metadata(source, root, &client),
                (Some(shared.clone()), Some(options.clone()))
            );
        }
        let textures = root.join("textures");
        fs::create_dir(&textures).unwrap();
        assert_eq!(search.metadata(OfflineCache, root, &client).0, Some(textures));
        let assets = root.join("assets");
        fs::create_dir(&assets).unwrap();
        for source in [OfflineCache, VersionCache, OfficialLauncher] {
            assert_eq!(
                search.metadata(source, root, &client),
                (Some(assets.clone()), Some(options.clone()))
            );
        }
        let nested = root.join(".minecraft");
        let nested_client = nested.join(VERSION_JAR);
        assert_eq!(
            search.metadata(CustomDir, root, &nested_client),
            (Some(assets), Some(options))
        );
        fs::create_dir_all(nested.join("assets")).unwrap();
        fs::write(nested.join("options.txt"), "").unwrap();
        assert_eq!(
            search.metadata(LocalWorkspace, root, &nested_client),
            (Some(nested.join("assets")), Some(nested.join("options.txt")))
        );
        assert_eq!(infer_minecraft_root(&root.join(LIBRARY_JAR)), Some(root));
    }

    #[test]
    fn source_labels_are_independent_of_serialized_identifiers() {
        use InstallSource::*;
        for (source, label, identifier) in [
            (InstanceLibrary, "Instance library", "prism_launcher"),
            (LegacyInstanceLibrary, "Instance library", "multi_mc"),
            (OfflineCache, "Offline cache", "lunar_client"),
            (VersionCache, "Version cache", "feather_client"),
        ] {
            assert_eq!(source.to_string(), label);
            let saved = serde_json::to_string(&source).unwrap();
            assert_eq!(saved, serde_json::to_string(identifier).unwrap());
            assert_eq!(serde_json::from_str::<InstallSource>(&saved).unwrap(), source);
        }
    }

    #[test]
    fn ignores_non_jar_files_in_extra_dirs() {
        let fixture = TestDir::new();
        let temp_dir = fixture.path();
        let bogus = temp_dir.join("1.8.9.jar");
        fs::write(&bogus, b"not a zip archive").unwrap();

        let installs = discover_189_installs(&[temp_dir.to_owned()]);
        let canonical_bogus = fs::canonicalize(&bogus).unwrap();
        assert!(
            !installs.iter().any(|inst| {
                fs::canonicalize(&inst.client_jar)
                    .map(|p| p == canonical_bogus)
                    .unwrap_or(false)
            }),
            "invalid jar file must not be returned as a detected install"
        );
    }
}
