// SPDX-License-Identifier: AGPL-3.0-or-later
//! Writing a file so that nothing is lost (docs/design/recovery.md, "Saving"):
//! the new content is complete beside the file before anything that is there
//! is touched, and what was moved goes back when the last step fails.

use kangal_core::file_version::{may_be_text, other_version};
use std::io::{Error, ErrorKind, Read, Result, Write};
use std::path::{Path, PathBuf};

/// Writes `bytes` to `path` so that the file is either the old content or the
/// new, never half of it: to a temporary file beside it, flushed to disk, then
/// renamed over the target. A failure leaves the target untouched and removes
/// the temporary file. For the program's own files: a link at `path` is
/// replaced, not followed ([`write_file`] follows it).
///
/// The temporary file has a fresh random name in the target's own folder and
/// is opened with `create_new`, so it never follows a link planted under a
/// predictable name and two saves of the same file never share one. A target
/// that is a folder (or has no file name, such as a root) is refused before
/// anything is written: its temporary file would land in the folder above.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    Beside::written(path, bytes)?.rename_to(path)
}

/// [`write_atomic`] for a file the user named: a link stays one, and the file
/// it leads to is written. One that must not be written is refused, also
/// where the system would let it be replaced.
pub fn write_file(path: &Path, bytes: &[u8]) -> Result<()> {
    write_atomic(&writable(path)?, bytes)
}

/// The backup copy of `path`: the same name with `.bak` added
/// (`bracket.kpart` -> `bracket.kpart.bak`).
pub fn backup_path(path: &Path) -> PathBuf {
    older_backup(path, 1)
}

/// The `n`th copy back: `.bak`, then `.bak2`, `.bak3`, ... older and older.
pub fn older_backup(path: &Path, n: usize) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".bak");
    if n > 1 {
        name.push(n.to_string());
    }
    PathBuf::from(name)
}

/// Saves `bytes` as the file at `path`: with `backups` above 0, the content
/// the file has now is kept beside it as `<name>.bak`, and the copies there
/// are move one back, so that `backups` earlier versions stay. A link stays
/// one: the file it leads to is saved and has its copies beside it.
///
/// Any failure leaves the file and all its copies as they were: the new
/// content and the new copy are on the disk before the first of them moves.
/// A copy that is a link or a folder is refused rather than replaced or
/// followed.
pub fn save_file(path: &Path, bytes: &[u8], backups: usize) -> Result<()> {
    let path = &writable(path)?;
    if backups == 0 || !path.is_file() {
        return write_atomic(path, bytes);
    }
    let copies: Vec<PathBuf> = (1..=backups).map(|n| older_backup(path, n)).collect();
    for copy in &copies {
        let meta = std::fs::symlink_metadata(copy);
        if meta.is_ok_and(|m| !m.is_file()) {
            let copy = copy.display();
            let why = format!("the backup copy {copy} is a link or a folder; remove it first");
            return Err(Error::new(ErrorKind::InvalidInput, why));
        }
    }
    let new = Beside::written(path, bytes)?;
    let old = Beside::written(&copies[0], &std::fs::read(path)?)?;
    let mut turned = Turned::default();
    let done = turned
        .turn(&copies)
        .and_then(|()| turned.rename(old, &copies[0]))
        .and_then(|()| new.rename_to(path));
    match done {
        Ok(()) => Ok(()),
        Err(e) => match turned.back() {
            Ok(()) => Err(e),
            Err(more) => Err(Error::new(e.kind(), format!("{}; {more}", why(&e)))),
        },
    }
}

/// Why a file could not be written or read, in words for the user.
pub fn why(e: &Error) -> String {
    // Windows: a sharing violation and a locked region.
    const IN_USE: [i32; 2] = [32, 33];
    let held = cfg!(windows) && e.raw_os_error().is_some_and(|c| IN_USE.contains(&c));
    let said = match e.kind() {
        _ if held => "another program has the file open; close it there and try again",
        ErrorKind::PermissionDenied if e.raw_os_error().is_some() => {
            "the file is held by another program, or you may not write in this folder"
        }
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded => {
            "the disk is full; make room or choose another disk"
        }
        ErrorKind::NotFound => "the file or its folder is not there any more",
        ErrorKind::ReadOnlyFilesystem => "nothing can be written to this disk",
        ErrorKind::InvalidData => "the file is no text",
        _ => return e.to_string(),
    };
    said.to_owned()
}

/// The file a save to `path` writes: `path`, or what it leads to when it is a
/// link. Err: it is read-only, the link leads nowhere, or another version of
/// the program made the file there.
fn writable(path: &Path) -> Result<PathBuf> {
    let link = std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink());
    let target = match link {
        true => std::fs::canonicalize(path).map_err(|_| {
            let why = "the file is a link to one that is not there; save under another name";
            Error::new(ErrorKind::InvalidInput, why)
        })?,
        false => path.to_owned(),
    };
    let about = std::fs::metadata(&target);
    if about.is_ok_and(|m| m.is_file() && m.permissions().readonly()) {
        let why = "the file is read-only; save under another name, or make it writable";
        return Err(Error::new(ErrorKind::PermissionDenied, why));
    }
    // Decision: here, where every file a person or an agent names is written,
    // so that no way of saving forgets it.
    match made_by_another_version(&target) {
        Some(why) => Err(Error::new(ErrorKind::InvalidInput, why)),
        None => Ok(target),
    }
}

/// Why the file at `path` is not written over, when another version of the
/// program made it. A file that cannot be ours is not read beyond its start.
fn made_by_another_version(path: &Path) -> Option<String> {
    const START: u64 = 64;
    if !path.is_file() {
        return None;
    }
    let mut file = std::fs::File::open(path).ok()?;
    let mut bytes = Vec::new();
    (&mut file).take(START).read_to_end(&mut bytes).ok()?;
    if may_be_text(&bytes) {
        file.read_to_end(&mut bytes).ok()?;
    }
    other_version(&path.to_string_lossy(), &bytes).map(|other| other.refusal())
}

/// A complete file beside the one it is for, gone when it is not used.
struct Beside(PathBuf);

impl Beside {
    fn written(target: &Path, bytes: &[u8]) -> Result<Beside> {
        let (own, mut file) = Beside::empty(target)?;
        file.write_all(bytes)?;
        file.flush()?;
        file.sync_all()?;
        // A file others may not read stays one.
        #[cfg(unix)]
        if let Ok(old) = std::fs::metadata(target) {
            let _ = file.set_permissions(old.permissions());
        }
        Ok(own)
    }

    fn empty(target: &Path) -> Result<(Beside, std::fs::File)> {
        let Some(name) = target.file_name() else {
            let why = "the path names no file";
            return Err(Error::new(ErrorKind::InvalidInput, why));
        };
        if std::fs::symlink_metadata(target).is_ok_and(|m| m.is_dir()) || target.is_dir() {
            return Err(Error::new(ErrorKind::InvalidInput, "the path is a folder"));
        }
        let parent = match target.parent() {
            Some(p) if !p.as_os_str().is_empty() => p,
            _ => Path::new("."),
        };
        let (path, file) = create_temp(parent, name)?;
        Ok((Beside(path), file))
    }

    fn rename_to(self, target: &Path) -> Result<()> {
        std::fs::rename(&self.0, target)
    }
}

impl Drop for Beside {
    fn drop(&mut self) {
        // Renamed, it is not there any more.
        let _ = std::fs::remove_file(&self.0);
    }
}

/// The backup copies that were moved, to move them back.
#[derive(Default)]
struct Turned {
    /// From where to where, in the order it was done.
    moved: Vec<(PathBuf, PathBuf)>,
    /// The oldest copy, which goes in the end.
    oldest: Option<Beside>,
}

impl Turned {
    /// Moves each copy one back, up to the first that is missing: those
    /// behind it have their place. With none missing the oldest goes.
    fn turn(&mut self, copies: &[PathBuf]) -> Result<()> {
        let there = copies.iter().take_while(|c| c.is_file()).count();
        let mut moving = there;
        if there == copies.len() {
            let last = &copies[there - 1];
            let (aside, file) = Beside::empty(last)?;
            drop(file);
            self.rename_from(last, &aside.0)?;
            self.oldest = Some(aside);
            moving -= 1;
        }
        for k in (0..moving).rev() {
            self.rename_from(&copies[k], &copies[k + 1])?;
        }
        Ok(())
    }

    fn rename(&mut self, file: Beside, to: &Path) -> Result<()> {
        self.rename_from(&file.0, to)
    }

    fn rename_from(&mut self, from: &Path, to: &Path) -> Result<()> {
        std::fs::rename(from, to)?;
        self.moved.push((from.to_owned(), to.to_owned()));
        Ok(())
    }

    /// Everything where it was; what the new copy holds is in the file still.
    /// Err: where a copy is that could not be moved back.
    fn back(mut self) -> std::result::Result<(), String> {
        for (from, to) in self.moved.iter().rev() {
            if std::fs::rename(to, from).is_err() {
                // It stays where it is rather than go with the others.
                if let Some(oldest) = self.oldest.take() {
                    std::mem::forget(oldest);
                }
                let (to, from) = (to.display(), from.display());
                return Err(format!("the backup copy {to} belongs to {from}"));
            }
            // The new copy, back under its temporary name.
            if from.extension().is_some_and(|e| e == "tmp") {
                let _ = std::fs::remove_file(from);
            }
        }
        Ok(())
    }
}

/// A new temporary file in `folder` for a save of `name`:
/// `<name>.<random>.tmp`, created exclusively (an existing file or link of
/// that name is never opened).
pub(super) fn create_temp(
    folder: &Path,
    name: &std::ffi::OsStr,
) -> Result<(PathBuf, std::fs::File)> {
    let mut last = None;
    for _ in 0..8 {
        let mut tmp = name.to_owned();
        tmp.push(format!(".{}.tmp", kangal_core::platform::new_uuid()));
        let tmp = folder.join(tmp);
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
        {
            Ok(file) => return Ok((tmp, file)),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => last = Some(e),
            Err(e) => return Err(e),
        }
    }
    Err(last.unwrap_or_else(|| Error::other("no temporary file name was free")))
}

#[cfg(test)]
#[path = "save_tests.rs"]
mod tests;
