// SPDX-License-Identifier: AGPL-3.0-or-later
//! The material libraries of the program (docs/design/materials.md, "The
//! libraries"): the built-in one, the user's own, and project libraries that
//! are files; favourites and the materials used last. Kept in the preferences
//! store under [`LIBRARY_KEY`], shared by every document of the workspace.
//!
//! A project library is kept there as it was last read, so it is there while
//! its file is not; the front end reads the file again when it starts.

use super::Material;
use kangal_matdata::library::{LibraryError, Refused};
use kangal_matdata::{builtin, Family, Library as Data, Material as Full};
use serde::{Deserialize, Serialize};

/// The key of the material libraries in the preferences store.
pub const LIBRARY_KEY: &str = "material_library";

/// The version of the stored text. It holds libraries, so it rises with them:
/// an older program then knows that it cannot read what is inside.
const VERSION: u32 = kangal_matdata::library::VERSION as u32;

/// How many materials are remembered as used last.
const RECENT: usize = 12;

/// A library a material stands in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Shelf {
    /// Comes with the program; read only.
    Builtin,
    /// The user's own.
    Own,
    /// The project library of this place in [`Library::projects`].
    Project(usize),
}

/// A library that is a file, for the people of a project.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Project {
    /// Where the file is, as the front end names it; empty where files have
    /// no name (a browser).
    pub location: String,
    pub library: Data,
    /// Changes here did not get into the file, because somebody else had
    /// changed it: reading it again would lose them.
    pub unwritten: bool,
}

impl Project {
    /// Its name: the one it was given, else that of its file.
    pub fn name(&self) -> String {
        if !self.library.name.trim().is_empty() {
            return self.library.name.clone();
        }
        let file = self.location.rsplit(['/', '\\']).next().unwrap_or_default();
        let stem = file.split('.').next().unwrap_or_default();
        stem.to_owned()
    }
}

/// Every library the user has.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Library {
    own: Data,
    projects: Vec<Project>,
    /// Names, in the order they were marked.
    favourites: Vec<String>,
    /// Names, the last one used first.
    recent: Vec<String>,
    /// Changed since it was loaded or last stored.
    pub changed: bool,
}

#[derive(Serialize, Deserialize)]
struct StoredProject {
    location: String,
    library: serde_json::Value,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    unwritten: bool,
}

/// What the stored text holds.
#[derive(Serialize, Deserialize)]
struct Stored {
    version: u32,
    #[serde(default)]
    own: serde_json::Value,
    #[serde(default)]
    projects: Vec<StoredProject>,
    #[serde(default)]
    favourites: Vec<String>,
    #[serde(default)]
    recent: Vec<String>,
}

/// The reason of a refusal, as a dialog shows it.
fn refusal(reason: Refused) -> &'static str {
    match reason {
        Refused::BuiltinName => "err_material_name_builtin",
        Refused::NameTaken => "err_material_name_taken",
        Refused::Wrong(_) | Refused::Unreadable(_) => "err_material_values",
    }
}

fn library_value(library: &Data) -> serde_json::Value {
    // Cannot fail: the text was written by the library itself.
    serde_json::from_str(&library.to_json()).unwrap_or_default()
}

fn library_of(value: &serde_json::Value) -> Option<Data> {
    Data::from_json(&value.to_string()).ok().map(|read| read.0)
}

impl Library {
    /// Reads the stored text; anything unreadable is an empty library.
    pub fn from_json(text: &str) -> Library {
        let Ok(stored) = serde_json::from_str::<Stored>(text) else {
            return Library::default();
        };
        let project = |p: StoredProject| {
            Some(Project {
                library: library_of(&p.library)?,
                location: p.location,
                unwritten: p.unwritten,
            })
        };
        Library {
            own: library_of(&stored.own).unwrap_or_default(),
            projects: stored.projects.into_iter().filter_map(project).collect(),
            favourites: stored.favourites,
            recent: stored.recent,
            changed: false,
        }
    }

    pub fn to_json(&self) -> String {
        let project = |p: &Project| StoredProject {
            location: p.location.clone(),
            library: library_value(&p.library),
            unwritten: p.unwritten,
        };
        serde_json::to_string_pretty(&Stored {
            version: VERSION,
            own: library_value(&self.own),
            projects: self.projects.iter().map(project).collect(),
            favourites: self.favourites.clone(),
            recent: self.recent.clone(),
        })
        .unwrap_or_default()
    }

    /// The materials of the user's own library.
    pub fn user(&self) -> Vec<Material> {
        self.own
            .materials()
            .iter()
            .map(Material::from_data)
            .collect()
    }

    /// The user's own library.
    pub fn own(&self) -> &Data {
        &self.own
    }

    pub fn projects(&self) -> &[Project] {
        &self.projects
    }

    /// Every library, the built-in one first.
    pub fn shelves(&self) -> impl Iterator<Item = Shelf> {
        let projects = (0..self.projects.len()).map(Shelf::Project);
        [Shelf::Builtin, Shelf::Own].into_iter().chain(projects)
    }

    /// The materials of one library.
    pub fn on(&self, shelf: Shelf) -> &[Full] {
        match shelf {
            Shelf::Builtin => builtin::materials(),
            Shelf::Own => self.own.materials(),
            Shelf::Project(i) => self.projects.get(i).map_or(&[], |p| p.library.materials()),
        }
    }

    /// Every material with its library.
    pub fn all(&self) -> impl Iterator<Item = (Shelf, &Full)> {
        self.shelves()
            .flat_map(|shelf| self.on(shelf).iter().map(move |m| (shelf, m)))
    }

    /// The materials of `family`: the catalogue's, then the user's.
    pub fn of_family(&self, family: Family) -> Vec<Material> {
        let of = self.all().filter(|(_, m)| m.family == family);
        of.map(|(_, m)| Material::from_data(m)).collect()
    }

    /// Any material by name, the catalogue first, then the user's own.
    pub fn find(&self, name: &str) -> Option<Material> {
        let (shelf, name) = self.place_of(name)?;
        let found = self.on(shelf).iter().find(|m| m.name == name);
        found.map(Material::from_data)
    }

    /// The library that holds `name` first, and the name as written there.
    pub fn place_of(&self, name: &str) -> Option<(Shelf, String)> {
        let name = name.trim().to_lowercase();
        let mut all = self.all();
        all.find(|(_, m)| m.name.to_lowercase() == name)
            .map(|(shelf, m)| (shelf, m.name.clone()))
    }

    /// A library that can be changed.
    pub fn writable(&mut self, shelf: Shelf) -> Option<&mut Data> {
        match shelf {
            Shelf::Builtin => None,
            Shelf::Own => Some(&mut self.own),
            Shelf::Project(i) => self.projects.get_mut(i).map(|p| &mut p.library),
        }
    }

    /// Adds a user material, or replaces the user material of that name.
    /// A catalogue name is refused (`err_material_name_builtin`), as are
    /// values that do not make a material (`err_material_values`).
    pub fn put(&mut self, m: Material) -> Result<(), &'static str> {
        if !m.is_valid() {
            return Err("err_material_values");
        }
        self.put_on(Shelf::Own, m.edited_data())
    }

    /// Adds a material to one library, or replaces the one of that name.
    pub fn put_on(&mut self, shelf: Shelf, m: Full) -> Result<(), &'static str> {
        let library = self.writable(shelf).ok_or("err_material_read_only")?;
        library.put(m).map_err(refusal)?;
        self.changed = true;
        Ok(())
    }

    /// Gives a material of one library another name.
    pub fn rename(&mut self, shelf: Shelf, old: &str, new: &str) -> Result<(), &'static str> {
        let library = self.writable(shelf).ok_or("err_material_read_only")?;
        library.rename(old, new).map_err(refusal)?;
        for list in [&mut self.favourites, &mut self.recent] {
            for name in list.iter_mut().filter(|n| *n == old) {
                *name = new.trim().to_owned();
            }
        }
        self.changed = true;
        Ok(())
    }

    /// Removes the user material `name`; false when there is none.
    pub fn remove(&mut self, name: &str) -> bool {
        self.remove_from(Shelf::Own, name)
    }

    /// Removes a material from one library; false when it has none or is read
    /// only.
    pub fn remove_from(&mut self, shelf: Shelf, name: &str) -> bool {
        let removed = self.writable(shelf).is_some_and(|l| l.remove(name));
        self.changed |= removed;
        removed
    }

    pub fn is_favourite(&self, name: &str) -> bool {
        self.favourites.iter().any(|n| n == name)
    }

    /// Marks a favourite, or takes the mark away.
    pub fn toggle_favourite(&mut self, name: &str) {
        match self.favourites.iter().position(|n| n == name) {
            Some(i) => drop(self.favourites.remove(i)),
            None => self.favourites.push(name.to_owned()),
        }
        self.changed = true;
    }

    pub fn favourites(&self) -> &[String] {
        &self.favourites
    }

    /// The materials used last, the latest first.
    pub fn recent(&self) -> &[String] {
        &self.recent
    }

    /// A material was applied.
    pub fn note_used(&mut self, name: &str) {
        if self.recent.first().is_some_and(|n| n == name) {
            return;
        }
        self.recent.retain(|n| n != name);
        self.recent.insert(0, name.to_owned());
        self.recent.truncate(RECENT);
        self.changed = true;
    }

    /// Takes the project library `text` read at `location`: a new one, or the
    /// one of that place read again. Returns its place in the list.
    pub fn attach(&mut self, location: &str, text: &str) -> Result<usize, LibraryError> {
        let (library, _) = Data::from_json(text)?;
        let known =
            (self.projects.iter()).position(|p| !location.is_empty() && p.location == location);
        let at = match known {
            Some(i) => {
                self.changed |= self.projects[i].library != library;
                self.projects[i].library = library;
                self.projects[i].unwritten = false;
                i
            }
            None => {
                self.changed = true;
                self.projects.push(Project {
                    location: location.to_owned(),
                    library,
                    unwritten: false,
                });
                self.projects.len() - 1
            }
        };
        Ok(at)
    }

    /// Forgets a project library; its file stays.
    pub fn detach(&mut self, project: usize) {
        if project < self.projects.len() {
            self.projects.remove(project);
            self.changed = true;
        }
    }

    /// Says whether what is here of the project library at `location` still
    /// has to get into its file.
    pub fn mark_unwritten(&mut self, location: &str, unwritten: bool) {
        for p in self.projects.iter_mut().filter(|p| p.location == location) {
            self.changed |= p.unwritten != unwritten;
            p.unwritten = unwritten;
        }
    }

    /// Reads the files of the project libraries again; one that cannot be
    /// read, or holds changes its file has not, stays as it was.
    pub fn refresh(&mut self, read: impl Fn(&str) -> Option<String>) {
        let own = self.projects.iter().filter(|p| !p.unwritten);
        let places: Vec<String> = own.map(|p| p.location.clone()).collect();
        for place in places.iter().filter(|p| !p.is_empty()) {
            if let Some(text) = read(place) {
                if let Err(e) = self.attach(place, &text) {
                    log::warn!("a project's material library was not read: {e}");
                }
            }
        }
    }
}
