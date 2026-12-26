//! Larp-Vannum: save backups the player asks for, in `save-backups` beside the launcher.
//!
//! The automatic ones (`backup.rs`) live inside the data folder and only the newest ten are
//! kept. These are a folder of the player's own: each is a plain copy of the saves folder,
//! named by the date and time it was made, never deleted by the launcher, and still there
//! if the data folder goes. Restoring one first makes an automatic backup of the saves it
//! replaces (`backup::install`).

use super::*;

pub(crate) const FOLDER: &str = "save-backups";
const PREFIX: &str = "Saves ";

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtraBackup {
    name: String,
    path: PathBuf,
    /// Seconds since 1970.
    created: u64,
    slots: usize,
    bytes: u64,
}

impl ExtraBackup {
    pub(super) fn name(&self) -> &str {
        &self.name
    }

    pub(super) fn path(&self) -> &Path {
        &self.path
    }
}

/// A name this module made: `Saves YYYY-MM-DD HH-MM-SS`, maybe with ` (n)`. Never a path.
fn valid(name: &str) -> bool {
    name.starts_with(PREFIX)
        && name.len() <= 40
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b' ' | b'-' | b'(' | b')'))
}

/// Local date and time for a folder name.
fn stamp() -> String {
    #[cfg(windows)]
    {
        // SAFETY: GetLocalTime only fills the returned structure.
        let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
        format!("{:04}-{:02}-{:02} {:02}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
    }
    #[cfg(not(windows))]
    {
        let secs = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        utc_stamp(secs)
    }
}

#[cfg_attr(windows, allow(dead_code))]
fn utc_stamp(secs: u64) -> String {
    // Civil date from days since 1970 (Howard Hinnant's algorithm).
    let days = (secs / 86_400) as i64;
    let rest = secs % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02} {:02}-{:02}-{:02}", rest / 3600, rest / 60 % 60, rest % 60)
}

fn size_of(dir: &Path) -> u64 {
    let mut total = 0;
    let mut pending = vec![dir.to_owned()];
    while let Some(dir) = pending.pop() {
        let Ok(entries) = fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            match entry.metadata() {
                Ok(m) if m.is_dir() && !linked(&m) => pending.push(entry.path()),
                Ok(m) if m.is_file() => total += m.len(),
                _ => {}
            }
        }
    }
    total
}

fn describe(root: &Path, name: &str) -> Result<ExtraBackup> {
    let path = root.join(name);
    ensure!(valid(name) && plain_dir(&path), "No save backup named {name}");
    let meta = fs::metadata(&path)?;
    let created = meta
        .created()
        .or_else(|_| meta.modified())
        .ok()
        .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs());
    Ok(ExtraBackup { name: name.into(), slots: story_slots(&path).0, bytes: size_of(&path), path, created })
}

/// The backups in `base/save-backups`, newest first.
pub(super) fn list(base: &Path) -> Result<Vec<ExtraBackup>> {
    let root = base.join(FOLDER);
    if !root.try_exists()? {
        return Ok(Vec::new());
    }
    let mut found: Vec<ExtraBackup> = fs::read_dir(&root)
        .with_context(|| format!("Reading {}", root.display()))?
        .flatten()
        .filter_map(|e| e.file_name().to_str().map(str::to_owned))
        .filter(|name| valid(name))
        .filter_map(|name| describe(&root, &name).ok())
        .collect();
    found.sort_by(|a, b| b.name.cmp(&a.name));
    Ok(found)
}

/// Copies the saves of `title` into a new dated folder.
pub(super) fn make(base: &Path, title: &Path) -> Result<ExtraBackup> {
    let current = title.join("saves");
    ensure!(regular_directory(&current)?, "No saves to back up yet at {}", current.display());
    let root = base.join(FOLDER);
    fs::create_dir_all(&root).with_context(|| format!("Creating {}", root.display()))?;
    let base_name = format!("{PREFIX}{}", stamp());
    let mut name = base_name.clone();
    let mut n = 2;
    while root.join(&name).try_exists()? {
        name = format!("{base_name} ({n})");
        n += 1;
    }
    // Copied whole into a temporary folder first: a half-made backup never has a name.
    let staging = tempfile::tempdir_in(&root)?;
    copy_tree(&current, &staging.path().join("saves")).with_context(|| format!("Backing up {}", current.display()))?;
    fs::rename(staging.path().join("saves"), root.join(&name))
        .with_context(|| format!("Creating {}", root.join(&name).display()))?;
    describe(&root, &name)
}

/// Puts the backup `name` back as the saves of `title`. Returns the automatic backup of
/// the saves it replaced, if there were any.
pub(super) fn restore(base: &Path, title: &Path, name: &str) -> Result<Option<String>> {
    let root = base.join(FOLDER);
    let backup = describe(&root, name)?;
    fs::create_dir_all(title).with_context(|| format!("Creating {}", title.display()))?;
    let staging = tempfile::tempdir_in(title)?;
    let staged = staging.path().join("saves");
    copy_tree(&backup.path, &staged).with_context(|| format!("Copying {}", backup.path.display()))?;
    validate_staged_saves(&staged)?;
    Ok(backup::install(&staged, title, Reason::Restore)?.map(|b| b.id))
}

/// The folder, made if it is not there yet.
pub(super) fn folder(base: &Path) -> Result<PathBuf> {
    let root = base.join(FOLDER);
    fs::create_dir_all(&root).with_context(|| format!("Creating {}", root.display()))?;
    Ok(root)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_ours_and_never_paths() {
        assert!(valid("Saves 2026-12-26 12-00-00"));
        assert!(valid("Saves 2026-12-26 12-00-00 (2)"));
        for bad in ["..", "Saves ../x", "Saves a\\b", "saves 2026", "Other", "Saves 2026:12"] {
            assert!(!valid(bad), "{bad}");
        }
    }

    #[test]
    fn the_date_is_read_as_a_calendar_date() {
        assert_eq!(utc_stamp(0), "1970-01-01 00-00-00");
        assert_eq!(utc_stamp(1_798_286_400), "2026-12-26 12-00-00");
        assert_eq!(utc_stamp(951_782_400), "2000-02-29 00-00-00");
    }

    #[test]
    fn a_backup_is_a_plain_copy_listed_newest_first_and_restored_over_the_saves() {
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().join("launcher");
        let title = temp.path().join("data").join(TITLE);
        fs::create_dir_all(title.join("saves")).unwrap();
        fs::write(title.join("saves").join("a.txt"), b"first").unwrap();
        assert!(list(&base).unwrap().is_empty());
        let one = make(&base, &title).unwrap();
        let two = make(&base, &title).unwrap();
        assert_ne!(one.name, two.name);
        assert_eq!(fs::read(one.path.join("a.txt")).unwrap(), b"first");
        let listed = list(&base).unwrap();
        assert_eq!(listed.len(), 2);
        assert!(listed[0].name >= listed[1].name);
        fs::write(title.join("saves").join("a.txt"), b"second").unwrap();
        restore(&base, &title, &one.name).unwrap();
        assert_eq!(fs::read(title.join("saves").join("a.txt")).unwrap(), b"first");
        assert!(restore(&base, &title, "../x").is_err());
        assert!(make(&base, &temp.path().join("none")).is_err());
    }
}
