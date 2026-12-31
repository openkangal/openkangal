// SPDX-License-Identifier: AGPL-3.0-or-later
//! The user's material libraries: versioned JSON files, import, export and
//! what happens when a name exists already (docs/design/material-data.md).
//!
//! This module reads and writes texts; files and the browser's store are the
//! front end's.

use crate::builtin;
use crate::check::Finding;
use crate::material::{same_name, Material};
use serde::{Deserialize, Serialize};
use std::fmt;

/// The mark of the file, so another JSON file is not taken for a library.
pub const FORMAT: &str = concat!(kangal_base::name::word!(), "-materials");
/// The version written and read.
pub const VERSION: u64 = 1;

/// Why a text is not a library.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LibraryError {
    NotJson(String),
    NotALibrary,
    /// Written by a newer program.
    Newer {
        version: u64,
    },
}

impl fmt::Display for LibraryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LibraryError::NotJson(e) => write!(f, "not a readable file: {e}"),
            LibraryError::NotALibrary => write!(f, "not a material library"),
            LibraryError::Newer { version } => write!(
                f,
                "the library has version {version}, this program reads up to {VERSION}"
            ),
        }
    }
}

impl std::error::Error for LibraryError {}

/// Why a material does not come into a library.
#[derive(Clone, Debug, PartialEq)]
pub enum Refused {
    /// The built-in library has this name.
    BuiltinName,
    /// Another material of this library has this name.
    NameTaken,
    Wrong(Finding),
    /// The entry of the file does not have the shape of a material.
    Unreadable(String),
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refused::BuiltinName => write!(f, "the built-in library has a material of this name"),
            Refused::NameTaken => write!(f, "another material has this name"),
            Refused::Wrong(finding) => finding.fmt(f),
            Refused::Unreadable(e) => write!(f, "not readable: {e}"),
        }
    }
}

/// What an import does with a name the library has already. A material that
/// is equal to the one there is never added again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnDuplicate {
    Skip,
    /// The imported one takes the place; a built-in one is kept and the
    /// imported one gets a new name.
    Replace,
    /// Both stay, the imported one as "Name (2)".
    KeepBoth,
}

/// What happened to one imported material.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Added,
    AddedAs(String),
    Replaced,
    Skipped,
    /// The library has exactly this material.
    Same,
    Refused(Refused),
}

/// The user's materials.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Library {
    pub name: String,
    materials: Vec<Material>,
    /// Entries that could not be read, kept and written back so that saving
    /// never loses them.
    unread: Vec<serde_json::Value>,
    /// Changed since it was read or last stored.
    pub changed: bool,
}

#[derive(Serialize)]
struct Stored<'a> {
    format: &'a str,
    version: u64,
    name: &'a str,
    materials: Vec<serde_json::Value>,
}

/// The entries of a file: readable materials, and the others with the reason.
struct Read {
    name: String,
    materials: Vec<Material>,
    unread: Vec<(serde_json::Value, String)>,
}

fn read(text: &str) -> Result<Read, LibraryError> {
    let text = text.trim_start_matches('\u{feff}');
    let file: serde_json::Value =
        serde_json::from_str(text).map_err(|e| LibraryError::NotJson(e.to_string()))?;
    if file.get("format").and_then(|f| f.as_str()) != Some(FORMAT) {
        return Err(LibraryError::NotALibrary);
    }
    let version = file
        .get("version")
        .and_then(|v| v.as_u64())
        .filter(|v| *v > 0)
        .ok_or(LibraryError::NotALibrary)?;
    if version > VERSION {
        return Err(LibraryError::Newer { version });
    }
    let entries = file
        .get("materials")
        .and_then(|m| m.as_array())
        .ok_or(LibraryError::NotALibrary)?;
    let mut out = Read {
        name: file
            .get("name")
            .and_then(|n| n.as_str())
            .unwrap_or_default()
            .into(),
        materials: Vec::new(),
        unread: Vec::new(),
    };
    for entry in entries {
        match Material::deserialize(entry) {
            Ok(m) => out.materials.push(m),
            Err(e) => out.unread.push((entry.clone(), e.to_string())),
        }
    }
    Ok(out)
}

fn write(name: &str, materials: &[Material], unread: &[serde_json::Value]) -> String {
    let stored = Stored {
        format: FORMAT,
        version: VERSION,
        name,
        // Cannot fail: plain structs with text keys.
        materials: materials
            .iter()
            .filter_map(|m| serde_json::to_value(m).ok())
            .chain(unread.iter().cloned())
            .collect(),
    };
    serde_json::to_string_pretty(&stored).unwrap_or_default()
}

/// The materials as a library file to give away, built-in ones included.
pub fn export(name: &str, materials: &[Material]) -> String {
    write(name, materials, &[])
}

fn entry_name(entry: &serde_json::Value) -> String {
    let name = entry.get("name").and_then(|n| n.as_str());
    name.unwrap_or_default().into()
}

impl Library {
    pub fn new(name: &str) -> Library {
        Library {
            name: name.into(),
            ..Library::default()
        }
    }

    /// Reads the user's own library. Every material that is not taken over is
    /// named with the reason; it stays in the file when the library is saved.
    pub fn from_json(text: &str) -> Result<(Library, Vec<(String, Refused)>), LibraryError> {
        let file = read(text)?;
        let mut library = Library::new(&file.name);
        let mut refused = Vec::new();
        for (entry, reason) in file.unread {
            refused.push((entry_name(&entry), Refused::Unreadable(reason)));
            library.unread.push(entry);
        }
        for mut m in file.materials {
            // A later program may bring a built-in material of this name: the
            // user's one stays, under another name.
            if builtin::find(&m.name).is_some() {
                m.name = library.free_name(&m.name);
            }
            let reason = match library.refusal(&m) {
                None if library.own(&m.name).is_none() => {
                    library.materials.push(m);
                    continue;
                }
                None => Refused::Unreadable("the name stands in the file twice".into()),
                Some(reason) => reason,
            };
            refused.push((m.name.clone(), reason));
            library.unread.extend(serde_json::to_value(&m).ok());
        }
        Ok((library, refused))
    }

    pub fn to_json(&self) -> String {
        write(&self.name, &self.materials, &self.unread)
    }

    /// The user's materials.
    pub fn materials(&self) -> &[Material] {
        &self.materials
    }

    /// The user's material of this name.
    pub fn own(&self, name: &str) -> Option<&Material> {
        self.materials.iter().find(|m| same_name(&m.name, name))
    }

    /// Any material by name, the built-in ones first.
    pub fn find(&self, name: &str) -> Option<Material> {
        builtin::find(name).or_else(|| self.own(name).cloned())
    }

    fn refusal(&self, m: &Material) -> Option<Refused> {
        if let Some(finding) = m.first_error() {
            return Some(Refused::Wrong(finding));
        }
        builtin::find(&m.name).map(|_| Refused::BuiltinName)
    }

    /// Adds a material or replaces the user's one of that name.
    pub fn put(&mut self, mut m: Material) -> Result<(), Refused> {
        m.name = m.name.trim().to_owned();
        if let Some(reason) = self.refusal(&m) {
            return Err(reason);
        }
        match self
            .materials
            .iter_mut()
            .find(|o| same_name(&o.name, &m.name))
        {
            Some(o) => *o = m,
            None => self.materials.push(m),
        }
        self.changed = true;
        Ok(())
    }

    /// Gives the user's material `old` the name `new`; nothing happens when
    /// there is none.
    pub fn rename(&mut self, old: &str, new: &str) -> Result<(), Refused> {
        let new = new.trim();
        if !same_name(old, new) && self.own(new).is_some() {
            return Err(Refused::NameTaken);
        }
        let Some(at) = self.materials.iter().position(|m| same_name(&m.name, old)) else {
            return Ok(());
        };
        let mut m = self.materials[at].clone();
        m.name = new.to_owned();
        if let Some(reason) = self.refusal(&m) {
            return Err(reason);
        }
        self.materials[at] = m;
        self.changed = true;
        Ok(())
    }

    /// Removes the user's material; false when there is none.
    pub fn remove(&mut self, name: &str) -> bool {
        let before = self.materials.len();
        self.materials.retain(|m| !same_name(&m.name, name));
        let removed = self.materials.len() != before;
        self.changed |= removed;
        removed
    }

    /// A name no material has: `name`, else "name (2)", "name (3)" ...
    pub fn free_name(&self, name: &str) -> String {
        let name = name.trim();
        if self.find(name).is_none() {
            return name.to_owned();
        }
        (2..)
            .map(|i| format!("{name} ({i})"))
            .find(|n| self.find(n).is_none())
            .unwrap_or_default()
    }

    /// The names in `text` that this library or the built-in one has with
    /// other values: what a dialog asks about before the import.
    pub fn conflicts(&self, text: &str) -> Result<Vec<String>, LibraryError> {
        let file = read(text)?;
        let differs = |m: &&Material| self.find(&m.name).is_some_and(|o| o != **m);
        let names = file.materials.iter().filter(differs);
        Ok(names.map(|m| m.name.clone()).collect())
    }

    /// Takes the materials of a library file over, one outcome for each.
    /// Unreadable entries are reported and not taken.
    pub fn import(
        &mut self,
        text: &str,
        on_duplicate: OnDuplicate,
    ) -> Result<Vec<(String, Outcome)>, LibraryError> {
        let file = read(text)?;
        let mut out = self.take_over(file.materials, on_duplicate);
        for (entry, reason) in file.unread {
            let refused = Refused::Unreadable(reason);
            out.push((entry_name(&entry), Outcome::Refused(refused)));
        }
        Ok(out)
    }

    /// Takes materials over, one outcome for each.
    pub fn take_over(
        &mut self,
        materials: Vec<Material>,
        on_duplicate: OnDuplicate,
    ) -> Vec<(String, Outcome)> {
        let one = |m: Material| (m.name.clone(), self.import_one(m, on_duplicate));
        materials.into_iter().map(one).collect()
    }

    fn import_one(&mut self, mut m: Material, on_duplicate: OnDuplicate) -> Outcome {
        m.name = m.name.trim().to_owned();
        let done = |r: Result<(), Refused>, outcome| match r {
            Ok(()) => outcome,
            Err(reason) => Outcome::Refused(reason),
        };
        let Some(present) = self.find(&m.name) else {
            return done(self.put(m), Outcome::Added);
        };
        if present == m {
            return Outcome::Same;
        }
        let is_builtin = builtin::find(&m.name).is_some();
        match on_duplicate {
            OnDuplicate::Skip => Outcome::Skipped,
            OnDuplicate::Replace if !is_builtin => done(self.put(m), Outcome::Replaced),
            OnDuplicate::Replace | OnDuplicate::KeepBoth => {
                m.name = self.free_name(&m.name);
                let name = m.name.clone();
                done(self.put(m), Outcome::AddedAs(name))
            }
        }
    }
}
