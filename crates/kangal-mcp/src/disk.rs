// SPDX-License-Identifier: AGPL-3.0-or-later
//! Files that are not lost (docs/design/recovery.md): the per-user folder,
//! atomic saves with a backup copy, and the recovery records as files.
//! Desktop only (a browser has no file system; `lib.rs` leaves this module out
//! on wasm). Shared by the `openkangal-mcp` binary and the window. Writing a
//! file and keeping its earlier versions is in [`save`].

use kangal_core::name::{variable, FOLDER, WORD};
use kangal_core::recovery::{RecoveryStore, StoreError, RUN_TIMEOUT};
use std::path::{Path, PathBuf};

mod save;

use save::create_temp;
pub use save::{backup_path, older_backup, save_file, why, write_atomic, write_file};

/// The per-user folder of the program: `%APPDATA%\OpenKangal` on Windows,
/// `~/Library/Application Support/OpenKangal` on macOS, `$XDG_CONFIG_HOME` or
/// `~/.config` + `/openkangal` elsewhere; `None` when the platform names none.
/// Holds the preferences, the log file and the recovery records.
pub fn user_dir() -> Option<PathBuf> {
    let var = |name: &str| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    if cfg!(windows) {
        var("APPDATA").map(|d| d.join(FOLDER))
    } else if cfg!(target_os = "macos") {
        var("HOME").map(|h| h.join("Library/Application Support").join(FOLDER))
    } else {
        var("XDG_CONFIG_HOME")
            .or_else(|| var("HOME").map(|h| h.join(".config")))
            .map(|d| d.join(WORD))
    }
}

/// Reads the plugins of the user ([`kangal_plugin::folder::start`]): once at the
/// start of a program, and of the worker of a study.
pub fn start_plugins() {
    if let Some(user) = user_dir() {
        kangal_plugin::folder::start(&user);
    }
}

/// The variable that names the administrator's settings file.
pub const ADMIN_SETTINGS_VARIABLE: &str = variable!("ADMIN_SETTINGS");

/// The text of the settings an administrator gives to every user of this
/// computer (docs/design/options.md): the file [`ADMIN_SETTINGS_VARIABLE`]
/// names, else `admin-settings.json` in `%PROGRAMDATA%\\OpenKangal` on
/// Windows, `/Library/Application Support/OpenKangal` on macOS and
/// `/etc/openkangal` elsewhere. `None` when there is none to read.
pub fn admin_settings() -> Option<String> {
    let file = match std::env::var_os(ADMIN_SETTINGS_VARIABLE) {
        Some(file) => PathBuf::from(file),
        None => {
            let folder = if cfg!(windows) {
                PathBuf::from(std::env::var_os("PROGRAMDATA")?).join(FOLDER)
            } else if cfg!(target_os = "macos") {
                PathBuf::from("/Library/Application Support").join(FOLDER)
            } else {
                PathBuf::from("/etc").join(WORD)
            };
            folder.join("admin-settings.json")
        }
    };
    std::fs::read_to_string(file).ok()
}

/// The variable that puts the recovery records in another folder (tests of
/// the binaries set it so that they never touch the user's own folder).
pub const RECOVERY_DIR_VARIABLE: &str = variable!("RECOVERY_DIR");

/// Where the recovery records are kept: `recovery` in [`user_dir`], or the
/// folder [`RECOVERY_DIR_VARIABLE`] names.
pub fn recovery_dir() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os(RECOVERY_DIR_VARIABLE)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
    {
        return Some(dir);
    }
    user_dir().map(|d| d.join("recovery"))
}

/// Is `entry`, found in `folder` or below it, a link (or a junction) whose
/// target lies outside `folder`? One that leads nowhere counts as such.
pub fn leads_outside(folder: &Path, entry: &Path) -> bool {
    let link = std::fs::symlink_metadata(entry).is_ok_and(|m| m.file_type().is_symlink());
    link && match (folder.canonicalize(), entry.canonicalize()) {
        (Ok(folder), Ok(target)) => !target.starts_with(folder),
        _ => true,
    }
}

/// Makes sure files can be written into `folder`: makes it with what is
/// missing above it, and tries with an empty file, which it takes away.
pub fn prepare_folder(folder: &Path) -> Result<(), String> {
    let why = |e: std::io::Error| format!("{}: {e}", folder.display());
    std::fs::create_dir_all(folder).map_err(why)?;
    let (tmp, file) = create_temp(folder, std::ffi::OsStr::new("folder")).map_err(why)?;
    drop(file);
    std::fs::remove_file(tmp).map_err(why)
}

/// Recovery records as files, one per document, in a folder:
/// `<key>.krecovery`. Whole records are written atomically; steps are
/// appended to the file.
///
/// Several program runs share the folder (G-06): each holds a lock file
/// `<run>.lock` while it runs; on Windows it is opened without sharing, so
/// another run cannot open it until the process ends (crash included) and
/// asking is exact. Elsewhere the run's heartbeat decides
/// (`kangal_core::recovery::Keeper`).
#[derive(Debug, Clone)]
pub struct FileRecoveryStore {
    dir: PathBuf,
    /// The lock files this run holds open; clones share them.
    held: std::sync::Arc<std::sync::Mutex<Vec<(String, std::fs::File)>>>,
}

impl FileRecoveryStore {
    pub const EXTENSION: &'static str = kangal_core::name::ending::RECOVERY;

    /// A store in `dir` (made when something is first written).
    pub fn new(dir: PathBuf) -> Self {
        FileRecoveryStore {
            dir,
            held: Default::default(),
        }
    }

    /// The store of the user's own folder; `None` when the platform names none.
    pub fn user() -> Option<Self> {
        recovery_dir().map(Self::new)
    }

    fn path(&self, key: &str) -> Option<PathBuf> {
        let plain = !key.is_empty()
            && key
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        plain.then(|| self.dir.join(format!("{key}.{}", Self::EXTENSION)))
    }

    fn lock_path(&self, run: &str) -> Option<PathBuf> {
        self.path(run).map(|p| p.with_extension("lock"))
    }

    /// Opens the lock file of a run: without sharing on Windows.
    fn open_lock(path: &Path, create: bool) -> std::io::Result<std::fs::File> {
        let mut options = std::fs::OpenOptions::new();
        options.read(true).write(true).create(create);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            options.share_mode(0);
        }
        options.open(path)
    }
}

/// How long ago the file at `path` was written.
fn age(path: &Path) -> Option<std::time::Duration> {
    let written = std::fs::metadata(path).ok()?.modified().ok()?;
    written.elapsed().ok()
}

impl RecoveryStore for FileRecoveryStore {
    fn list(&self) -> Vec<String> {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut keys: Vec<String> = entries
            .filter_map(Result::ok)
            .filter_map(|e| {
                let path = e.path();
                if path.extension()?.to_str()? != Self::EXTENSION {
                    return None;
                }
                path.file_stem()?.to_str().map(str::to_owned)
            })
            .collect();
        keys.sort();
        keys
    }

    fn read(&self, key: &str) -> Option<String> {
        std::fs::read_to_string(self.path(key)?).ok()
    }

    fn write(&mut self, key: &str, text: &str) -> Result<(), StoreError> {
        let path = self.path(key).ok_or(StoreError::Failed("bad key".into()))?;
        std::fs::create_dir_all(&self.dir).map_err(|e| StoreError::Failed(e.to_string()))?;
        write_atomic(&path, text.as_bytes()).map_err(|e| StoreError::Failed(e.to_string()))
    }

    fn append(&mut self, key: &str, text: &str) -> Result<(), StoreError> {
        use std::io::Write;
        let path = self.path(key).ok_or(StoreError::Failed("bad key".into()))?;
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .open(path)
            .map_err(|e| StoreError::Failed(e.to_string()))?;
        file.write_all(text.as_bytes())
            .and_then(|()| file.flush())
            .map_err(|e| StoreError::Failed(e.to_string()))
    }

    fn remove(&mut self, key: &str) {
        if let Some(path) = self.path(key) {
            let _ = std::fs::remove_file(path);
        }
    }

    fn written_at(&self, key: &str) -> Option<u64> {
        let written = std::fs::metadata(self.path(key)?).ok()?.modified().ok()?;
        let since = written.duration_since(std::time::UNIX_EPOCH).ok()?;
        Some(since.as_secs())
    }

    /// The temporary files of writes that never ended, and the locks of runs
    /// that ended before they wrote their mark. A young one may belong to a
    /// run that is at it now.
    fn remove_leftovers(&mut self) {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return;
        };
        let unfinished = format!(".{}.", Self::EXTENSION);
        for path in entries.filter_map(Result::ok).map(|e| e.path()) {
            let name = path.file_name().and_then(|n| n.to_str());
            let left = match path.extension().and_then(|e| e.to_str()) {
                Some("tmp") => name.is_some_and(|n| n.contains(&unfinished)),
                Some("lock") => !path.with_extension(Self::EXTENSION).exists(),
                _ => false,
            };
            if left && age(&path).is_some_and(|a| a.as_secs() > RUN_TIMEOUT) {
                // A lock that is held stays where it is.
                let _ = std::fs::remove_file(&path);
            }
        }
    }

    fn tracks_runs(&self) -> bool {
        true
    }

    fn hold_run(&mut self, run: &str) {
        let Some(path) = self.lock_path(run) else {
            return;
        };
        if std::fs::create_dir_all(&self.dir).is_err() {
            return;
        }
        if let (Ok(file), Ok(mut held)) = (Self::open_lock(&path, true), self.held.lock()) {
            held.push((run.to_owned(), file));
        }
    }

    fn release_run(&mut self, run: &str) {
        if let Ok(mut held) = self.held.lock() {
            held.retain(|(r, _)| r != run);
        }
        if let Some(path) = self.lock_path(run) {
            let _ = std::fs::remove_file(path);
        }
    }

    fn run_held(&self, run: &str) -> Option<bool> {
        if !cfg!(windows) {
            return None;
        }
        let path = self.lock_path(run)?;
        if !path.exists() {
            // No lock was taken (or it is gone): the heartbeat decides.
            return None;
        }
        match Self::open_lock(&path, false) {
            // Opened: nobody holds it, so the run has ended; its lock goes.
            Ok(file) => {
                drop(file);
                let _ = std::fs::remove_file(&path);
                Some(false)
            }
            // A sharing violation: the run that holds it is alive.
            Err(e) if e.raw_os_error() == Some(32) => Some(true),
            Err(_) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fresh folder under the system's temp folder, removed at the end.
    pub(super) struct Temp(pub(super) PathBuf);

    impl Temp {
        pub(super) fn new(name: &str) -> Temp {
            let dir = std::env::temp_dir().join(format!(
                "openkangal-test-{name}-{}-{}",
                std::process::id(),
                kangal_core::platform::new_uuid()
            ));
            std::fs::create_dir_all(&dir).unwrap();
            Temp(dir)
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_record_is_written_whole_then_appended_and_listed_and_removed() {
        let temp = Temp::new("records");
        let mut store = FileRecoveryStore::new(temp.0.join("recovery"));
        assert!(store.list().is_empty());
        store.write("abc-1", "header\n").unwrap();
        store.append("abc-1", "step 1\n").unwrap();
        store.append("abc-1", "step 2\n").unwrap();
        assert_eq!(store.read("abc-1").unwrap(), "header\nstep 1\nstep 2\n");
        store.write("abc-2", "other\n").unwrap();
        assert_eq!(store.list(), ["abc-1", "abc-2"]);
        // A whole write replaces the record; no temporary file is left.
        store.write("abc-1", "new header\n").unwrap();
        assert_eq!(store.read("abc-1").unwrap(), "new header\n");
        let names: Vec<String> = std::fs::read_dir(temp.0.join("recovery"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert!(names.iter().all(|n| n.ends_with(".krecovery")), "{names:?}");
        store.remove("abc-1");
        store.remove("abc-1");
        assert_eq!(store.list(), ["abc-2"]);
        // A key that could leave the folder is refused.
        assert!(store.write("../evil", "x").is_err());
        assert_eq!(store.read("../evil"), None);
        // Appending to nothing is an error, not a record without a header.
        assert!(store.append("missing", "x").is_err());
    }

    #[test]
    fn what_a_stopped_write_left_goes_and_a_fresh_one_stays() {
        let temp = Temp::new("leftovers");
        let old = std::time::Duration::from_secs(2 * RUN_TIMEOUT);
        let old = std::time::SystemTime::now() - old;
        let put = |name: &str, at: Option<std::time::SystemTime>| {
            let file = std::fs::File::create(temp.0.join(name)).unwrap();
            if let Some(at) = at {
                file.set_modified(at).unwrap();
            }
        };
        put("run-1.krecovery.a.tmp", Some(old));
        put("run-2.krecovery.b.tmp", None);
        put("run-3.lock", Some(old));
        put("run-4.lock", Some(old));
        put("run-4.krecovery", Some(old));
        put("mine.tmp", Some(old));
        let mut store = FileRecoveryStore::new(temp.0.clone());
        store.remove_leftovers();
        let left = std::fs::read_dir(&temp.0).unwrap();
        let mut left: Vec<String> = left
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        let kept = [
            "mine.tmp",
            "run-2.krecovery.b.tmp",
            "run-4.krecovery",
            "run-4.lock",
        ];
        assert_eq!(left, kept);
        assert!(store
            .written_at("run-4")
            .is_some_and(|at| at > 1_700_000_000));
    }

    #[test]
    fn a_cut_record_is_read_up_to_the_cut() {
        use kangal_core::recovery::Record;
        let temp = Temp::new("cut");
        let mut store = FileRecoveryStore::new(temp.0.clone());
        let mut record = Record::parse(
            "{\"openkangal_recovery\":1,\"kind\":\"part\",\"document\":\"d\",\"name\":\"P\",\"location\":null,\"snapshot\":null}\n",
        )
        .unwrap();
        record.steps.push(kangal_core::journal::Step::Ok);
        let mut text = record.text();
        text.push_str("{\"s\":{\"step\":\"ru");
        store.write("d", &text).unwrap();
        let all = kangal_core::recovery::records(&store);
        assert_eq!(all.len(), 1);
        assert!(all[0].damaged);
        assert_eq!(all[0].steps, [kangal_core::journal::Step::Ok]);
    }

    #[test]
    fn a_folder_is_made_with_those_above_it_and_left_empty() {
        let temp = Temp::new("prepare");
        let folder = temp.0.join("a").join("b");
        prepare_folder(&folder).unwrap();
        assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 0);
        // A file in its place.
        let file = folder.join("file");
        std::fs::write(&file, b"x").unwrap();
        assert!(prepare_folder(&file).is_err());
        assert!(prepare_folder(&file.join("below")).is_err());
    }

    /// Two runs of the app on one recovery folder: the second does not offer
    /// what the first, still running, keeps; once the first ends without a
    /// word, its record is offered.
    #[test]
    fn a_second_run_on_the_same_folder_leaves_the_records_of_a_live_run_alone() {
        use kangal_core::recovery::Keeper;
        use kangal_core::DVec2;
        let temp = Temp::new("runs");
        let dir = temp.0.join("recovery");
        // The first run pads a plate and keeps its record.
        let mut ws = kangal_core::workspace::Workspace::new();
        assert!(ws.run("sketch"));
        let xy = ws.cx.doc.state.features[0].id;
        ws.click(xy, false);
        assert!(ws.run("rectangle"));
        ws.point(DVec2::new(0.0, 0.0), 0.0);
        ws.point(DVec2::new(80.0, 50.0), 0.0);
        assert!(ws.run("exit_sketch"));
        assert!(ws.run("pad"));
        ws.ok();
        let mut first = Keeper::new(Box::new(FileRecoveryStore::new(dir.clone())));
        assert!(first.sync(&ws).problems.is_empty());
        first.beat_at(Some(1_000));
        let store = FileRecoveryStore::new(dir.clone());
        let kept: Vec<String> = kangal_core::recovery::records(&store)
            .into_iter()
            .map(|r| r.key)
            .collect();
        assert_eq!(kept.len(), 1);

        // The second run starts while the first is alive.
        let mut second = Keeper::new(Box::new(FileRecoveryStore::new(dir.clone())));
        assert!(second.pending_at(Some(1_010)).is_empty());
        assert!(!second.discard(&kept[0]));
        assert_eq!(kangal_core::recovery::records(&store).len(), 1);

        // The first run stops without a word: on Windows its lock is free
        // at once; elsewhere its heartbeat grows old.
        drop(first);
        let now = if cfg!(windows) {
            Some(1_020)
        } else {
            Some(1_000 + RUN_TIMEOUT + 1)
        };
        let offered = second.pending_at(now);
        assert_eq!(offered.len(), 1);
        assert_eq!(offered[0].key, kept[0]);
        assert!(second.discard(&kept[0]));
        second.exit();
        let left: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert!(left.is_empty(), "{left:?}");
    }
}
