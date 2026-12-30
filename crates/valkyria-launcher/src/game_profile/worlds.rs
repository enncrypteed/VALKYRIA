//! Read singleplayer saves and the optional local test world.

use std::fs::{self, File};
use std::io::{BufReader, ErrorKind};
use std::path::Path;

use valkyria_nbt::{NbtCompound, read_gzip_nbt};
use serde::{Deserialize, Serialize};

use super::GameProfileError;

/// Summary metadata for a saved Minecraft 1.8.9 singleplayer world (`level.dat`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedWorldSummary {
    pub folder_name: String,
    /// Display world name from `Data.LevelName` (falls back to `folder_name` when empty).
    pub world_name: String,
    /// Vanilla 1.8.9 game type (`0` = Survival, `1` = Creative, `2` = Adventure, `3` = Spectator).
    pub gamemode: u8,
    /// Unix epoch milliseconds from `Data.LastPlayed`.
    pub last_played: i64,
    /// World generator seed from `Data.RandomSeed`.
    pub seed: i64,
    /// Total on-disk size of the world directory in bytes.
    pub size_bytes: u64,
}

impl SavedWorldSummary {
    pub const fn gamemode_name(&self) -> &'static str {
        match self.gamemode {
            0 => "Survival",
            1 => "Creative",
            2 => "Adventure",
            3 => "Spectator",
            _ => "Unknown",
        }
    }

    pub fn format_size(&self) -> String {
        const KB: f64 = 1024.0;
        const MB: f64 = 1024.0 * 1024.0;
        const GB: f64 = 1024.0 * 1024.0 * 1024.0;

        let b = self.size_bytes as f64;
        if b >= GB {
            format!("{:.2} GB", b / GB)
        } else if b >= MB {
            format!("{:.1} MB", b / MB)
        } else if b >= KB {
            format!("{:.1} KB", b / KB)
        } else {
            format!("{} B", self.size_bytes)
        }
    }
}

fn read_saved_world_summary(world_dir: &Path) -> Result<SavedWorldSummary, GameProfileError> {
    let folder_name = world_dir
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("world")
        .to_owned();

    let primary = world_dir.join("level.dat");
    let backup = world_dir.join("level.dat_old");

    let (level_dat_path, root) = match read_level_dat_file(&primary) {
        Ok(root) => (primary, root),
        // Keep the original error if both copies are unreadable.
        Err(err) if backup.is_file() => {
            let root = read_level_dat_file(&backup).map_err(|_| err)?;
            (backup, root)
        }
        Err(err) => return Err(err),
    };

    let data = root
        .get_compound("Data")
        .ok_or(GameProfileError::InvalidLevelDat {
            path: level_dat_path,
            reason: "missing 'Data' compound",
        })?;

    let raw_world_name = data.get_string("LevelName").unwrap_or("");
    let world_name = if raw_world_name.is_empty() {
        folder_name.clone()
    } else {
        raw_world_name.to_owned()
    };

    let gamemode = data.get_int("GameType").unwrap_or(0).clamp(0, 3) as u8;
    let last_played = data.get_long("LastPlayed").unwrap_or(0);
    let seed = data.get_long("RandomSeed").unwrap_or(0);

    let disk_size = directory_size_bytes(world_dir);
    let size_bytes = if disk_size > 0 {
        disk_size
    } else {
        data.get_long("SizeOnDisk")
            .filter(|&v| v > 0)
            .map_or(0, |v| v as u64)
    };

    Ok(SavedWorldSummary {
        folder_name,
        world_name,
        gamemode,
        last_played,
        seed,
        size_bytes,
    })
}

pub(super) fn scan_saves_directory(
    saves_dir: impl AsRef<Path>,
) -> Result<Vec<SavedWorldSummary>, GameProfileError> {
    scan_saves_directories([saves_dir.as_ref()])
}

pub(super) fn scan_saves_with_local_test_server(
    saves_dir: impl AsRef<Path>,
    workspace_root: impl AsRef<Path>,
) -> Result<Vec<SavedWorldSummary>, GameProfileError> {
    let test_server_dir = workspace_root.as_ref().join(".local").join("test_server");
    scan_saves_directories([saves_dir.as_ref(), test_server_dir.as_path()])
}

fn scan_saves_directories<const N: usize>(
    dirs: [&Path; N],
) -> Result<Vec<SavedWorldSummary>, GameProfileError> {
    let mut worlds = Vec::new();
    for dir in dirs {
        append_worlds(dir, &mut worlds)?;
    }
    worlds.sort_by(|a, b| {
        b.last_played
            .cmp(&a.last_played)
            .then_with(|| a.folder_name.cmp(&b.folder_name))
    });
    Ok(worlds)
}

fn append_worlds(saves_dir: &Path, worlds: &mut Vec<SavedWorldSummary>) -> Result<(), GameProfileError> {
    let read_dir = match fs::read_dir(saves_dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(()),
        Err(source) => {
            return Err(GameProfileError::Io {
                path: saves_dir.to_path_buf(),
                source,
            });
        }
    };

    let start = worlds.len();
    for entry in read_dir.flatten() {
        let path = entry.path();
        if path.is_dir() {
            append_world(&path, worlds);
        }
    }

    // Some server roots contain level.dat directly, without world subdirectories.
    if worlds.len() == start {
        append_world(saves_dir, worlds);
    }
    Ok(())
}

fn append_world(path: &Path, worlds: &mut Vec<SavedWorldSummary>) {
    if (path.join("level.dat").is_file() || path.join("level.dat_old").is_file())
        && let Ok(summary) = read_saved_world_summary(path)
    {
        worlds.push(summary);
    }
}

fn read_level_dat_file(path: &Path) -> Result<NbtCompound, GameProfileError> {
    let file = File::open(path).map_err(|source| GameProfileError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    Ok(read_gzip_nbt(BufReader::new(file))?)
}

fn directory_size_bytes(root: &Path) -> u64 {
    let mut total: u64 = 0;
    let mut stack = vec![root.to_path_buf()];

    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.is_file() {
                total = total.saturating_add(meta.len());
            } else if meta.is_dir() {
                stack.push(entry.path());
            }
        }
    }

    total
}
