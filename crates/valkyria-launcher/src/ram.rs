//! Shared game-directory preference. Only the game changes its working set.
use std::{fs, io, mem::size_of, path::Path, sync::OnceLock};
use windows_sys::Win32::System::{
    Memory::{
        GetProcessWorkingSetSizeEx, QUOTA_LIMITS_HARDWS_MAX_DISABLE, QUOTA_LIMITS_HARDWS_MAX_ENABLE,
        QUOTA_LIMITS_HARDWS_MIN_ENABLE, SetProcessWorkingSetSizeEx,
    },
    SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
    Threading::GetCurrentProcess,
};

const FILE: &str = "ram-limit.txt";
const GB: u64 = 1 << 30;

/// A blank input is Auto. Store hundredths of a GiB to avoid float round-trip errors.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Limit(u32);

pub fn physical_bytes() -> Option<u64> {
    let mut status = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    // SAFETY: the initialized structure is writable and advertises its exact size.
    (unsafe { GlobalMemoryStatusEx(&mut status) } != 0).then_some(status.ullTotalPhys)
}

impl Limit {
    pub fn parse(raw: &str) -> Result<Self, String> {
        let value = raw.trim();
        if value.is_empty() || value.eq_ignore_ascii_case("auto") {
            return Ok(Self::default());
        }
        let invalid = "Enter a number in GB, e.g. 4 or 6.5.";
        let (whole, fraction) = value.split_once(['.', ',']).unwrap_or((value, ""));
        if whole.is_empty()
            || !whole.bytes().all(|b| b.is_ascii_digit())
            || fraction.len() > 2
            || !fraction.bytes().all(|b| b.is_ascii_digit())
        {
            return Err(invalid.into());
        }
        let part = fraction.parse::<u32>().unwrap_or(0) * if fraction.len() == 1 { 10 } else { 1 };
        let n = whole
            .parse::<u32>()
            .ok()
            .and_then(|v| v.checked_mul(100))
            .and_then(|v| v.checked_add(part))
            .ok_or(invalid)?;
        if n < 100 {
            return Err("Use at least 1 GB or choose Auto.".into());
        }
        let bytes = u64::from(n) * GB / 100;
        if bytes > usize::MAX as u64 || physical_bytes().is_some_and(|total| bytes >= total) {
            return Err("Choose less than your installed RAM.".into());
        }
        Ok(Self(n))
    }

    pub fn input(self) -> String {
        if self.0 == 0 {
            return String::new();
        }
        format!("{}.{:02}", self.0 / 100, self.0 % 100).trim_end_matches('0').trim_end_matches('.').into()
    }

    /// Settings can preview a fresh install without creating any files.
    pub fn load(dir: &Path) -> Result<Self, String> {
        Self::read(dir, false)
    }

    /// Keep the first-launch choice after the overlay saves its first profile.
    pub fn load_for_game(dir: &Path) -> Result<Self, String> {
        Self::read(dir, true)
    }

    fn read(dir: &Path, initialize: bool) -> Result<Self, String> {
        let path = dir.join(FILE);
        match fs::read_to_string(&path) {
            Ok(text) => return Self::parse(&text),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("Cannot read RAM limit: {e}")),
        }
        // A pre-existing profile without a limit has always meant Auto.
        if ["overlay_profiles.json", "overlay_profiles.json.bak"].iter()
            .any(|file| dir.join(file).try_exists().unwrap_or(true))
        {
            return Ok(Self::default());
        }
        let limit = Self::parse("4").unwrap_or_default();
        if initialize && limit != Self::default() {
            use io::Write;
            fs::create_dir_all(dir).map_err(|e| format!("Cannot create settings directory: {e}"))?;
            match fs::File::create_new(path) {
                Ok(mut file) => file.write_all(limit.input().as_bytes())
                    .map_err(|e| format!("Cannot save RAM limit: {e}"))?,
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => return Self::load(dir),
                Err(e) => return Err(format!("Cannot initialize RAM limit: {e}")),
            }
        }
        Ok(limit)
    }

    pub fn save(self, dir: &Path) -> Result<(), String> {
        let value = if self.0 == 0 { "auto".to_owned() } else { self.input() };
        valkyria_core::storage::atomic_write(&dir.join(FILE), value.as_bytes())
            .map_err(|e| format!("Cannot save RAM limit: {e}"))
    }

    fn bytes(self) -> usize {
        // Windows reports working-set sizes in whole pages.
        ((u64::from(self.0) * GB / 100) & !4095) as usize
    }

    /// Limit resident memory, leaving virtual reservations and GPU allocations alone.
    /// Never change privileges or require an elevated launcher.
    pub fn apply_to_game(self) -> Result<(), String> {
        static ORIGINAL: OnceLock<WorkingSet> = OnceLock::new();
        if self.0 == 0 && ORIGINAL.get().is_none() {
            return Ok(());
        }
        let old = WorkingSet::read().map_err(|e| e.to_string())?;
        let original = *ORIGINAL.get_or_init(|| old);
        let requested = if self.0 == 0 {
            original
        } else {
            let max = self.bytes();
            if original.flags & QUOTA_LIMITS_HARDWS_MAX_ENABLE != 0 && max > original.max {
                return Err("The requested limit exceeds the system policy.".into());
            }
            WorkingSet { min: original.min, max, flags: QUOTA_LIMITS_HARDWS_MAX_ENABLE }
        };
        requested.set().map_err(|e| format!("Windows could not set the RAM limit: {e}"))?;
        let check = WorkingSet::read();
        let hard = QUOTA_LIMITS_HARDWS_MAX_ENABLE;
        if !matches!(check, Ok(actual) if actual.max == requested.max && actual.flags & hard == requested.flags & hard)
        {
            old.set().map_err(|e| format!("Windows could not restore the RAM limit: {e}"))?;
            return Err("Windows did not accept this RAM limit.".into());
        }
        Ok(())
    }
}

/// Query the running game's enforced limit rather than a draft or next-launch setting.
pub fn active_limit_mib() -> Option<u64> {
    let set = WorkingSet::read().ok()?;
    (set.flags & QUOTA_LIMITS_HARDWS_MAX_ENABLE != 0)
        .then(|| (set.max as u64 + (1 << 19)) >> 20)
        .filter(|&mib| mib != 0)
}

#[derive(Clone, Copy)]
struct WorkingSet {
    min: usize,
    max: usize,
    flags: u32,
}

impl WorkingSet {
    fn read() -> io::Result<Self> {
        let (mut min, mut max, mut flags) = (0, 0, 0);
        // SAFETY: only use the current process pseudo-handle and live output pointers.
        if unsafe { GetProcessWorkingSetSizeEx(GetCurrentProcess(), &mut min, &mut max, &mut flags) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self { min, max, flags })
    }

    fn set(self) -> io::Result<()> {
        let maximum = if self.flags & QUOTA_LIMITS_HARDWS_MAX_ENABLE != 0 {
            QUOTA_LIMITS_HARDWS_MAX_ENABLE
        } else {
            QUOTA_LIMITS_HARDWS_MAX_DISABLE
        };
        let flags = maximum | (self.flags & QUOTA_LIMITS_HARDWS_MIN_ENABLE);
        // SAFETY: changes only this process and never requests a working-set purge.
        if unsafe { SetProcessWorkingSetSizeEx(GetCurrentProcess(), self.min, self.max, flags) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_gb_and_rejects_bad_limits() {
        assert_eq!(Limit::parse("1,50").unwrap().input(), "1.5");
        assert_eq!(Limit::parse("1.5").unwrap().bytes(), 1536 * 1024 * 1024);
        assert_eq!(Limit::parse(" Auto ").unwrap(), Limit::default());
        for value in ["-3", "0", "0.5", "2..2", "1.333", "nan", "7e3", "999999999999"] {
            assert!(Limit::parse(value).is_err(), "{value}");
        }
    }

    #[test]
    fn preference_roundtrips_in_an_isolated_directory() {
        let dir = std::env::temp_dir().join(format!("valk-ram-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let starter = Limit::parse("4").unwrap_or_default();
        assert_eq!(Limit::load(&dir).unwrap(), starter);
        assert!(!dir.join(FILE).exists());
        for existing in ["overlay_profiles.json", "overlay_profiles.json.bak"] {
            fs::write(dir.join(existing), "{}").unwrap();
            assert_eq!(Limit::load_for_game(&dir).unwrap(), Limit::default());
            assert!(!dir.join(FILE).exists());
            fs::remove_file(dir.join(existing)).unwrap();
        }
        assert_eq!(Limit::load_for_game(&dir).unwrap(), starter);
        fs::write(dir.join("overlay_profiles.json"), "{}").unwrap();
        assert_eq!(Limit::load(&dir).unwrap(), starter);
        fs::remove_file(dir.join("overlay_profiles.json")).unwrap();
        let limit = Limit::parse("1.25").unwrap();
        limit.save(&dir).unwrap();
        assert_eq!(Limit::load(&dir).unwrap(), limit);
        Limit::default().save(&dir).unwrap();
        assert_eq!(Limit::load_for_game(&dir).unwrap(), Limit::default());
        fs::remove_file(dir.join(FILE)).unwrap();
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn windows_limit_and_auto_are_verified_in_a_child_process() {
        const CHILD: &str = "VALK_TEST_RAM_CHILD";
        if std::env::var_os(CHILD).is_none() {
            let result = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "ram::tests::windows_limit_and_auto_are_verified_in_a_child_process"])
                .env(CHILD, "1")
                .status()
                .unwrap();
            assert!(result.success());
            return;
        }
        let initial = WorkingSet::read().unwrap();
        let initial_limit = active_limit_mib();
        for value in ["1.5", "1"] {
            let limit = Limit::parse(value).unwrap();
            limit.apply_to_game().unwrap();
            let live = WorkingSet::read().unwrap();
            assert_eq!(live.max, limit.bytes());
            assert_eq!(active_limit_mib(), Some((limit.bytes() >> 20) as u64));
            assert_ne!(live.flags & QUOTA_LIMITS_HARDWS_MAX_ENABLE, 0);
        }
        Limit::default().apply_to_game().unwrap();
        let restored = WorkingSet::read().unwrap();
        assert_eq!(active_limit_mib(), initial_limit);
        assert_eq!((restored.min, restored.max), (initial.min, initial.max));
    }
}
