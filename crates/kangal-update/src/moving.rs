// SPDX-License-Identifier: AGPL-3.0-or-later
//! What an exchange is about to move, written down before the first move. When it was
//! cut off, by a power cut say, the list tells how to go back; without it nobody could
//! tell a new file that belongs to a half exchange from one that stays.

use crate::place::{is_there, NEW, OLD};
use crate::swap::patiently;
use std::fs::File;
use std::io::{self, ErrorKind, Write};
use std::path::Path;

/// The list, in the folder beside the program.
pub const MOVING: &str = "moving";
/// It is written under this name first, so that there is never half a list.
const WRITTEN: &str = "moving.written";
/// The sign before the name of a file that was there before, and of one that is new.
const WAS_THERE: char = '=';
const IS_NEW: char = '+';

/// The entries of `folder` are on the disk, not only the contents of the files.
/// Windows keeps them in order by itself and has no such call.
pub(crate) fn keep_entries(folder: &Path) {
    #[cfg(unix)]
    if let Err(e) = File::open(folder).and_then(|f| f.sync_all()) {
        log::warn!("{} is not known to be on the disk: {e}", folder.display());
    }
    #[cfg(not(unix))]
    let _ = folder;
}

/// Writes down that `names` are to be exchanged in `folder`.
pub fn begin<'a>(
    folder: &Path,
    beside: &Path,
    names: impl Iterator<Item = &'a str>,
) -> io::Result<()> {
    let line = |name: &str| match is_there(&folder.join(name)) {
        true => format!("{WAS_THERE}{name}\n"),
        false => format!("{IS_NEW}{name}\n"),
    };
    let text: String = names.map(line).collect();
    let written = beside.join(WRITTEN);
    let mut out = File::create(&written)?;
    out.write_all(text.as_bytes())?;
    out.sync_all()?;
    drop(out);
    patiently(&written, &beside.join(MOVING))?;
    keep_entries(beside);
    Ok(())
}

/// The names, and whether each was there before. Empty without a list.
fn read(beside: &Path) -> io::Result<Vec<(String, bool)>> {
    let text = match std::fs::read_to_string(beside.join(MOVING)) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let name = |line: &str| match line.strip_prefix(WAS_THERE) {
        Some(name) => Some((name.to_owned(), true)),
        None => Some((line.strip_prefix(IS_NEW)?.to_owned(), false)),
    };
    Ok(text.lines().filter_map(name).collect())
}

/// Was every file moved? Then the new version stands there whole, each file checked
/// before its move.
fn is_whole(folder: &Path, beside: &Path, names: &[(String, bool)]) -> bool {
    let moved = |(name, _): &(String, bool)| {
        is_there(&folder.join(name)) && !is_there(&beside.join(NEW).join(name))
    };
    !names.is_empty() && names.iter().all(moved)
}

/// Undoes an exchange that was cut off: every old file goes back, also over a new
/// one, and what was not there before goes. It may be cut off itself and begun again.
///
/// Decision: one that was cut off after its last move stays. The program of the
/// window is moved last, so whoever runs then is the new version, and it calls this
/// only when it has drawn; the version before was not proven any better.
pub fn put_back(folder: &Path, beside: &Path) -> io::Result<()> {
    let names = read(beside)?;
    if is_whole(folder, beside, &names) {
        return Ok(());
    }
    for (name, was_there) in &names {
        let [new, old] = [NEW, OLD].map(|part| beside.join(part).join(name));
        let place = folder.join(name);
        let returns = is_there(&old);
        if *was_there && !returns {
            // Not touched yet, or back already.
            continue;
        }
        // Moved away and not written over: it may be a program that runs.
        if is_there(&place) && !is_there(&new) {
            new.parent().map_or(Ok(()), std::fs::create_dir_all)?;
            patiently(&place, &new)?;
        }
        if returns {
            patiently(&old, &place)?;
        }
    }
    keep_entries(folder);
    Ok(())
}

/// From here on nothing is put back.
pub fn end(beside: &Path) -> io::Result<()> {
    match std::fs::remove_file(beside.join(MOVING)) {
        Err(e) if e.kind() != ErrorKind::NotFound => Err(e),
        _ => {
            keep_entries(beside);
            Ok(())
        }
    }
}
