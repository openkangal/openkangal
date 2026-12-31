// SPDX-License-Identifier: AGPL-3.0-or-later
//! The computed geometry of parts as files in the user's cache folder
//! (docs/design/kept-geometry.md): `<document>-<variant>.kgeom`, and as
//! files beside the parts. All of them may be deleted at any time. Shared by
//! the `openkangal-mcp` binary and the window; desktop only.

use crate::disk::leads_outside;
use kangal_core::kept_geometry::state::EXTENSION;
use kangal_core::kept_geometry::{KeptGeometry, Store};
use kangal_core::name::{variable, FOLDER, WORD};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The variable that puts the files in another folder (tests of the
/// binaries set it so that they never touch the user's own folder).
pub const GEOMETRY_DIR_VARIABLE: &str = variable!("GEOMETRY_DIR");

/// How many states of one document are kept: the one of now, and those of
/// an earlier revision or another copy.
const STATES: usize = 3;

/// The folder of the files: `geometry` in the program's cache folder
/// (`%LOCALAPPDATA%\OpenKangal` on Windows, `~/Library/Caches/OpenKangal` on
/// macOS, `$XDG_CACHE_HOME` or `~/.cache` + `/openkangal` elsewhere), or the
/// folder [`GEOMETRY_DIR_VARIABLE`] names.
pub fn geometry_dir() -> Option<PathBuf> {
    let var = |name: &str| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    if let Some(dir) = var(GEOMETRY_DIR_VARIABLE) {
        return Some(dir);
    }
    let cache = if cfg!(windows) {
        var("LOCALAPPDATA")?.join(FOLDER)
    } else if cfg!(target_os = "macos") {
        var("HOME")?.join("Library/Caches").join(FOLDER)
    } else {
        var("XDG_CACHE_HOME")
            .or_else(|| var("HOME").map(|h| h.join(".cache")))?
            .join(WORD)
    };
    Some(cache.join("geometry"))
}

/// The store of the user, for a workspace.
pub fn user() -> Option<KeptGeometry> {
    geometry_dir().map(|dir| KeptGeometry::new(FileGeometryStore::new(dir)))
}

/// [`user`] for a server that keeps to the canonical folder `root`, where it
/// does: beside a document outside of it nothing is read or written.
pub fn user_within(root: Option<&Path>) -> Option<KeptGeometry> {
    let mut store = FileGeometryStore::new(geometry_dir()?);
    store.root = root.map(Path::to_owned);
    Some(KeptGeometry::new(store))
}

pub struct FileGeometryStore {
    dir: PathBuf,
    /// The folder the documents lie in, when kept to one.
    root: Option<PathBuf>,
}

/// A file of the folder.
struct Found {
    path: PathBuf,
    size: u64,
    used: SystemTime,
}

impl FileGeometryStore {
    pub fn new(dir: PathBuf) -> Self {
        FileGeometryStore { dir, root: None }
    }

    fn path(&self, document: &str, variant: &str) -> PathBuf {
        self.dir.join(format!("{document}-{variant}.{EXTENSION}"))
    }

    /// Where the results named `location` lie: a place that is not absolute
    /// counts from the folder the documents are named from. A client may give
    /// a text any name, so there the part itself has to be stored.
    fn place(&self, location: &str) -> Option<PathBuf> {
        let given = Path::new(location);
        let path = if given.is_absolute() {
            given.to_owned()
        } else {
            let base = self.root.clone().or_else(|| std::env::current_dir().ok());
            let path = base?.join(given);
            let part = path.with_extension(kangal_core::format::EXTENSION);
            part.is_file().then_some(path)?
        };
        self.is_place(&path).then_some(path)
    }

    /// Whether results may lie at `location`, beside a document: a place of
    /// the file system, and one below the root whatever links lead there.
    fn is_place(&self, location: &Path) -> bool {
        let within = |root: &PathBuf| {
            let folder = location.parent().and_then(|p| p.canonicalize().ok());
            folder.is_some_and(|f| f.starts_with(root))
        };
        location.is_absolute()
            && location.extension().is_some_and(|x| x == EXTENSION)
            && self.root.as_ref().is_none_or(within)
    }

    /// The files whose name starts with `prefix`, used last first.
    fn files(&self, prefix: &str) -> Vec<Found> {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return Vec::new();
        };
        let mut files: Vec<Found> = entries
            .filter_map(|e| {
                let e = e.ok()?;
                let name = e.file_name();
                let ours = name.to_string_lossy().starts_with(prefix)
                    && Path::new(&name).extension().is_some_and(|x| x == EXTENSION);
                let data = e.metadata().ok().filter(|m| ours && m.is_file())?;
                Some(Found {
                    path: e.path(),
                    size: data.len(),
                    used: data.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                })
            })
            .collect();
        files.sort_by(|a, b| b.used.cmp(&a.used).then_with(|| a.path.cmp(&b.path)));
        files
    }

    /// Drops the files used longest ago: of `document` beyond [`STATES`], of
    /// all beyond `limit` bytes.
    fn tidy(&self, document: &str, limit: u64) {
        for old in self.files(document).into_iter().skip(STATES) {
            let _ = std::fs::remove_file(old.path);
        }
        let mut total = 0;
        for file in self.files("") {
            total += file.size;
            if total > limit {
                let _ = std::fs::remove_file(file.path);
            }
        }
    }
}

/// What the file at `path` holds; `None` when it is no file, and when it has
/// more than `largest` bytes: such a one this program did not write.
fn contents(path: &Path, largest: u64) -> Option<Vec<u8>> {
    let sound = |data: std::fs::Metadata| data.is_file() && data.len() <= largest;
    // Asked before it is opened: to open a pipe waits for its other end.
    if !std::fs::metadata(path).is_ok_and(sound) {
        return None;
    }
    let file = std::fs::File::open(path).ok()?;
    let mut bytes = Vec::new();
    // It may have grown since.
    let most = largest.saturating_add(1);
    file.take(most).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= largest).then_some(bytes)
}

/// [`contents`], and notes that the file was used.
fn read(path: &Path, largest: u64) -> Option<Vec<u8>> {
    let bytes = contents(path, largest)?;
    if let Ok(file) = std::fs::OpenOptions::new().write(true).open(path) {
        let _ = file.set_modified(SystemTime::now());
    }
    Some(bytes)
}

impl Store for FileGeometryStore {
    fn read(&self, document: &str, variant: &str, largest: u64) -> Option<Vec<u8>> {
        read(&self.path(document, variant), largest).or_else(|| {
            let newest = self.files(document).into_iter().next()?;
            read(&newest.path, largest)
        })
    }

    fn write(
        &self,
        document: &str,
        variant: &str,
        bytes: &[u8],
        limit: u64,
    ) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        let written = crate::disk::write_atomic(&self.path(document, variant), bytes);
        self.tidy(document, limit);
        written
    }

    fn read_beside(&self, location: &str, largest: u64) -> Option<Vec<u8>> {
        let path = self.place(location)?;
        // A link in a folder of others may lead anywhere.
        let own = path.parent().is_some_and(|f| !leads_outside(f, &path));
        // Not `read`: opening a part does not touch the files of its folder.
        own.then(|| contents(&path, largest)).flatten()
    }

    fn write_beside(&self, location: &str, bytes: &[u8]) -> std::io::Result<()> {
        let Some(path) = self.place(location) else {
            return Ok(());
        };
        // Beside a part that is there, nowhere else.
        let part = path.with_extension(kangal_core::format::EXTENSION);
        if !part.is_file() {
            return Ok(());
        }
        crate::disk::write_atomic(&path, bytes)
    }

    fn write_at(&self, location: &str, bytes: &[u8]) -> std::io::Result<()> {
        let path = Path::new(location);
        if !self.is_place(path) || !path.parent().is_some_and(Path::is_dir) {
            return Ok(());
        }
        crate::disk::write_atomic(path, bytes)
    }

    fn remove(&self, document: &str) {
        for file in self.files(document) {
            let _ = std::fs::remove_file(file.path);
        }
    }

    fn clear(&self) {
        self.remove("");
    }
}

#[cfg(test)]
#[path = "geometry_store_tests.rs"]
mod tests;
