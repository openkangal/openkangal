// SPDX-License-Identifier: AGPL-3.0-or-later
//! Plugins on a disk: a folder with a folder for each. Only the files a
//! description names are read, and none outside the plugin's own folder.

use crate::describe;
use crate::loaded::{Files, Found};
use crate::manifest::FILE;
use std::io::Read;
use std::path::{Path, PathBuf};

/// The longest file that is read.
const LONGEST: u64 = 4_000_000;

/// The folder of the plugins in the user's folder of the program.
pub fn plugins(user: &Path) -> PathBuf {
    user.join("plugins")
}

/// Reads the plugins of the user whose folder of the program is `user`, and
/// which of them are on. Called once at the start of the program, after its
/// commands were installed.
pub fn start(user: &Path) {
    let stored = std::fs::read_to_string(user.join("preferences.json")).ok();
    let stored = stored.and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok());
    let state = stored
        .as_ref()
        .and_then(|v| v.get(crate::STATE_KEY)?.as_str());
    crate::start(find(&plugins(user)), state);
}

/// Every plugin in `folder`, by name; none when there is no such folder.
pub fn find(folder: &Path) -> Vec<Found> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut folders: Vec<PathBuf> = entries
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.join(FILE).is_file())
        .collect();
    folders.sort();
    folders.iter().map(|p| read(p)).collect()
}

fn read(folder: &Path) -> Found {
    let name = folder.file_name().unwrap_or_default();
    let mut found = Found {
        folder: name.to_string_lossy().into_owned(),
        place: folder.display().to_string(),
        ..Found::default()
    };
    match files(folder) {
        Ok(files) => found.files = files,
        Err(e) => found.problem = Some(e),
    }
    found
}

fn files(folder: &Path) -> Result<Files, String> {
    let description = text(folder, FILE)?;
    let manifest = describe::read(&description)?;
    let mut out = Files::new();
    for name in manifest.files() {
        out.insert(name.to_owned(), text(folder, name)?);
    }
    out.insert(FILE.to_owned(), description);
    Ok(out)
}

fn text(folder: &Path, name: &str) -> Result<String, String> {
    let wrong = |e: std::io::Error| format!("{name}: {e}");
    let own = folder.canonicalize().map_err(wrong)?;
    // A link may lead out of the folder.
    let file = own.join(name).canonicalize().map_err(wrong)?;
    if !file.starts_with(&own) {
        return Err(format!("{name} lies outside the plugin's folder"));
    }
    // A device or a pipe has no length and no end.
    if !file.is_file() {
        return Err(format!("{name} is no file"));
    }
    let mut text = String::new();
    let opened = std::fs::File::open(&file).map_err(wrong)?;
    // One byte more than allowed tells a file that is too long, also one
    // that grows meanwhile.
    let mut opened = opened.take(LONGEST + 1);
    let read = opened.read_to_string(&mut text);
    // Cut in the middle of a letter it is no text: its length counts first.
    if opened.limit() == 0 {
        return Err(format!("{name} is longer than {LONGEST} bytes"));
    }
    read.map_err(wrong)?;
    Ok(text)
}

/// Takes a plugin out of the folder of the plugins. Nothing is deleted: it
/// goes to `removed-plugins` beside it.
pub fn remove(place: &Path) -> Result<PathBuf, String> {
    let wrong = |e: std::io::Error| e.to_string();
    let parts = place.file_name().zip(place.parent().and_then(Path::parent));
    let (name, user) = parts.ok_or("this is no folder of a plugin")?;
    let to = user.join("removed-plugins");
    std::fs::create_dir_all(&to).map_err(wrong)?;
    let name = name.to_string_lossy();
    let free = (0..1000).map(|i| match i {
        0 => to.join(&*name),
        i => to.join(format!("{name}-{i}")),
    });
    let target = free.into_iter().find(|p| !p.exists());
    let target = target.ok_or("there is no free name for it")?;
    std::fs::rename(place, &target).map_err(wrong)?;
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_files_of_a_bounded_length_are_read() {
        let name = format!("openkangal-plugin-folder-{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        std::fs::create_dir_all(folder.join("inner")).expect("a folder");
        let longest = LONGEST as usize;
        std::fs::write(folder.join("fits"), "a".repeat(longest)).expect("written");
        std::fs::write(folder.join("long"), "\u{e9}".repeat(longest)).expect("written");
        let read = |name| text(&folder, name);
        assert_eq!(read("fits").map(|t| t.len()), Ok(longest));
        let long = read("long").expect_err("too long");
        assert!(long.contains("longer than"), "{long}");
        let inner = read("inner").expect_err("a folder");
        assert!(inner.contains("no file"), "{inner}");
        assert!(read("missing").is_err());
        let _ = std::fs::remove_dir_all(&folder);
    }
}
