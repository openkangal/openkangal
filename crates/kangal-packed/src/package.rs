// SPDX-License-Identifier: AGPL-3.0-or-later
//! A package: its files, what it says of itself, and whether it can be run
//! here. Nothing of it is unpacked or run by looking at it.

use crate::archive::{self, Archive};
use crate::description::{self, Description, Kind};
use crate::{platform, PackedError};
use kangal_base::sha256::sha256;

/// Bytes a description may have. One of a hundred thousand variables has some 30 MB.
const MOST_TEXT: u64 = 256 << 20;

pub struct Package {
    pub archive: Archive,
    pub description: Description,
    /// SHA-256 of the file in hex: what a person allows is this file and no
    /// other of its name.
    pub hash: String,
}

impl Package {
    pub fn read(bytes: Vec<u8>) -> Result<Package, PackedError> {
        let hash = sha256(&bytes).iter().map(|b| format!("{b:02x}")).collect();
        let archive = Archive::read(bytes)?;
        let text = archive.content(description::FILE, MOST_TEXT)?;
        let text = String::from_utf8(text)
            .map_err(|_| PackedError::Description("it is no text in UTF-8".into()))?;
        Ok(Package {
            description: description::read(&text)?,
            archive,
            hash,
        })
    }

    /// The systems it has a library for, by the names of the standard.
    pub fn platforms(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for e in self.archive.files() {
            let mut parts = e.name.split('/');
            let (first, folder, file) = (parts.next(), parts.next(), parts.next());
            if let (Some("binaries"), Some(folder), Some(_)) = (first, folder, file) {
                if !out.iter().any(|p| p == folder) {
                    out.push(folder.to_owned());
                }
            }
        }
        out.sort();
        out
    }

    /// The library that runs it in step on this computer, by its name in the
    /// package; else why there is none.
    pub fn library(&self) -> Result<String, PackedError> {
        let unfit = |why: String| Err(PackedError::Unfit(why));
        let Some(kind) = &self.description.in_step else {
            return unfit("it has no solver of its own, only slopes for one".into());
        };
        let folder = platform::here(self.description.version);
        let name = folder.map(|f| library_name(f, kind));
        if let Some(name) = name.filter(|n| self.archive.has(n)) {
            return Ok(name);
        }
        let there = self.platforms();
        match there.is_empty() {
            true => unfit("it has only sources, and they are not compiled here".into()),
            false => unfit(format!(
                "it has no library for this computer, only for {}",
                there.join(", ")
            )),
        }
    }
}

fn library_name(folder: &str, kind: &Kind) -> String {
    let ending = platform::ending(folder);
    format!("binaries/{folder}/{}{ending}", kind.identifier)
}

/// A package of `description` with a library for each platform, by the name of
/// its folder, and the files below `resources/`.
pub fn pack(
    description: &Description,
    libraries: &[(&str, Vec<u8>)],
    resources: &[(String, Vec<u8>)],
) -> Result<Vec<u8>, PackedError> {
    pack_with(description, libraries, resources, &[])
}

/// The same with the files below `documentation/`.
pub fn pack_with(
    description: &Description,
    libraries: &[(&str, Vec<u8>)],
    resources: &[(String, Vec<u8>)],
    documents: &[(String, Vec<u8>)],
) -> Result<Vec<u8>, PackedError> {
    let text = description::write(description)?;
    let mut files = vec![(description::FILE.to_owned(), text.into_bytes())];
    let mut kinds: Vec<&Kind> = Vec::new();
    for kind in description.in_step.iter().chain(&description.by_slopes) {
        // Both kinds can be in one library.
        if !kinds.iter().any(|k| k.identifier == kind.identifier) {
            kinds.push(kind);
        }
    }
    for (folder, library) in libraries {
        for kind in &kinds {
            files.push((library_name(folder, kind), library.clone()));
        }
    }
    for (folder, all) in [("resources", resources), ("documentation", documents)] {
        for (name, content) in all {
            files.push((format!("{folder}/{name}"), content.clone()));
        }
    }
    archive::write(&files)
}
