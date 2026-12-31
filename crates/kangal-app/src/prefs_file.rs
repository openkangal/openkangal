// SPDX-License-Identifier: AGPL-3.0-or-later
//! The preferences on a desktop: `preferences.json` in the user's
//! configuration folder. A file that cannot be read is never written over: it
//! holds the options, the toolbars and the user's own materials.

use serde_json::{Map, Value};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

const FILE: &str = "preferences.json";
/// The name a damaged file is kept under.
const DAMAGED: &str = "preferences.damaged.json";

/// Why the file was not read.
#[derive(Debug, PartialEq, Eq)]
pub enum Unread {
    /// Not now: another program holds it, or it may not be read.
    Held(String),
    /// What is in it are no preferences.
    Damaged,
}

/// `preferences.json` in the user's configuration folder ([`dir`]).
fn file() -> Option<PathBuf> {
    dir().map(|d| d.join(FILE))
}

/// The application's folder in the user's configuration folder:
/// %APPDATA% on Windows, ~/Library/Application Support on macOS,
/// $XDG_CONFIG_HOME or ~/.config elsewhere. `None` when the platform
/// names none. It holds the preferences, the log file (logger.rs) and the recovery records.
pub fn dir() -> Option<PathBuf> {
    // One place for it, shared with the recovery records (kangal-mcp).
    kangal_mcp::disk::user_dir()
}

pub fn get(key: &str) -> Option<String> {
    let all = read(&file()?).ok()?;
    all.get(key)?.as_str().map(str::to_owned)
}

/// Best effort: a preference that cannot be written is simply not kept.
pub fn set(key: &str, value: String) {
    let Some(file) = file() else { return };
    if let Err(e) = write(&file, key, value) {
        log::warn!("the setting {key} was not stored: {e}");
    }
}

/// Moves a damaged file to a name of its own beside it, and says where it is.
pub fn set_damaged_aside() -> Option<String> {
    let kept = set_aside(&file()?)?;
    Some(kept.display().to_string())
}

/// The preferences in `file`; none when there is no file or nothing in it.
fn read(file: &Path) -> Result<Map<String, Value>, Unread> {
    let bytes = match std::fs::read(file) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Map::new()),
        Err(e) => return Err(Unread::Held(kangal_mcp::disk::why(&e))),
    };
    let text = std::str::from_utf8(&bytes).map_err(|_| Unread::Damaged)?;
    match kangal_core::format::without_bom(text).trim() {
        "" => Ok(Map::new()),
        text => serde_json::from_str(text).map_err(|_| Unread::Damaged),
    }
}

/// Stores one value beside the others. Nothing is written when those cannot
/// be read: they would be lost.
fn write(file: &Path, key: &str, value: String) -> Result<(), String> {
    let mut all = read(file).map_err(|e| match e {
        Unread::Held(why) => why,
        Unread::Damaged => format!("{FILE} is damaged; it is set aside at the next start"),
    })?;
    all.insert(key.to_owned(), Value::String(value));
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    // In one step: a crash while it is written leaves the ones there are.
    let text = Value::Object(all).to_string();
    kangal_mcp::disk::write_atomic(file, text.as_bytes()).map_err(|e| e.to_string())
}

/// Where a damaged `file` is kept from now on; `None`: it is not damaged, or
/// could not be moved and stays as it is.
fn set_aside(file: &Path) -> Option<PathBuf> {
    if read(file) != Err(Unread::Damaged) {
        return None;
    }
    let folder = file.parent()?;
    // One that was kept before stays too.
    let name = kangal_core::product::free_location(DAMAGED, |n| folder.join(n).exists());
    let kept = folder.join(name);
    match std::fs::rename(file, &kept) {
        Ok(()) => Some(kept),
        Err(e) => {
            log::warn!("the damaged {FILE} was not set aside: {e}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(PathBuf);

    impl Folder {
        fn new() -> Folder {
            let name = format!("openkangal-prefs-{}", kangal_core::platform::new_uuid());
            let dir = std::env::temp_dir().join(name);
            std::fs::create_dir_all(&dir).unwrap();
            Folder(dir)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_damaged_file_is_kept_and_never_written_over() {
        let folder = Folder::new();
        let file = folder.0.join(FILE);
        let cut = r#"{"options": "{\"version\": 1}", "material_lib"#;
        for (n, damaged) in [cut.as_bytes(), &[0u8; 40], b"[1]", b"\xff\xfe"]
            .into_iter()
            .enumerate()
        {
            std::fs::write(&file, damaged).unwrap();
            assert!(write(&file, "options", "new".into()).is_err());
            assert_eq!(std::fs::read(&file).unwrap(), damaged);
            let kept = set_aside(&file).unwrap();
            assert_eq!(std::fs::read(&kept).unwrap(), damaged);
            assert!(!file.exists());
            // Those before it are there still.
            let there = std::fs::read_dir(&folder.0).unwrap().count();
            assert_eq!(there, n + 1);
        }
        assert!(folder.0.join(DAMAGED).exists());
        // From then on it stores as ever, and is asked for once.
        write(&file, "options", "new".into()).unwrap();
        assert_eq!(set_aside(&file), None);
        assert_eq!(read(&file).unwrap()["options"], "new");
    }

    #[test]
    fn a_file_that_is_missing_or_empty_is_not_damaged() {
        let folder = Folder::new();
        let file = folder.0.join(FILE);
        assert_eq!(set_aside(&file), None);
        std::fs::write(&file, "\u{feff}\n").unwrap();
        assert_eq!(set_aside(&file), None);
        write(&file, "a", "1".into()).unwrap();
        write(&file, "b", "2".into()).unwrap();
        assert_eq!(read(&file).unwrap().len(), 2);
    }
}
