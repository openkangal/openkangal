// SPDX-License-Identifier: AGPL-3.0-or-later
//! The page of files in the material window: import, export, and the project
//! libraries.

use super::others::Others;
use super::tree::shelf_name;
use crate::command::{Cx, FileRequest, LibraryFile, ListRow};
use crate::material::library::Project;
use crate::material::{Library, Shelf};
use kangal_matdata::library::{export, OnDuplicate, Outcome};
use kangal_matdata::{csv, Library as Data, Material};

/// The ending of a library file.
const EXTENSION: &str = kangal_core::name::ending::MATERIALS;

pub(super) const ON_DUPLICATE: &[&str] = &["matw_skip", "matw_replace", "matw_keep_both"];
const RULES: [OnDuplicate; 3] = [
    OnDuplicate::Skip,
    OnDuplicate::Replace,
    OnDuplicate::KeepBoth,
];

/// The state of the page.
pub(super) struct Files {
    /// The place in [`ON_DUPLICATE`].
    pub on_duplicate: usize,
    /// The library that new, duplicated and imported materials go to.
    pub into: Shelf,
    /// The place of the project library being read.
    pub location: String,
    /// What the last file gave.
    pub report: String,
    /// The project libraries as they are in their files.
    stored: Vec<Project>,
    /// Those whose files somebody else changed.
    pub others: Others,
}

/// The libraries that can be written, in the order of the list.
pub(super) fn writable(library: &Library) -> Vec<Shelf> {
    library.shelves().filter(|s| *s != Shelf::Builtin).collect()
}

pub(super) fn library_rows(library: &Library) -> Vec<ListRow> {
    let text = |s: Shelf| {
        let place = match s {
            Shelf::Project(i) => library.projects()[i].location.as_str(),
            _ => "",
        };
        match place {
            "" => shelf_name(library, s),
            place => format!("{}: {place}", shelf_name(library, s)),
        }
    };
    let rows = writable(library).into_iter().map(text);
    rows.map(ListRow::plain).collect()
}

/// What an import did, in words.
fn report(outcomes: &[(String, Outcome)]) -> String {
    let count = |f: fn(&Outcome) -> bool| outcomes.iter().filter(|o| f(&o.1)).count();
    let added = count(|o| matches!(o, Outcome::Added | Outcome::AddedAs(_)));
    let replaced = count(|o| matches!(o, Outcome::Replaced));
    let left = count(|o| matches!(o, Outcome::Skipped | Outcome::Same));
    let mut lines = vec![format!(
        "{added} added, {replaced} replaced, {left} already there"
    )];
    for (name, outcome) in outcomes {
        match outcome {
            Outcome::AddedAs(new) => lines.push(format!("{name}: added as {new}")),
            Outcome::Refused(why) => lines.push(format!("{name}: not taken, {why}")),
            _ => {}
        }
    }
    lines.join("\n")
}

impl Files {
    pub fn new(library: &Library) -> Files {
        Files {
            on_duplicate: 0,
            into: Shelf::Own,
            location: String::new(),
            report: String::new(),
            stored: library.projects().to_vec(),
            others: Others::default(),
        }
    }

    /// Takes the materials of `text`, a library file or rows of values, into
    /// the chosen library.
    pub fn import(&mut self, library: &mut Library, text: &str) -> Result<(), &'static str> {
        let rule = RULES[self.on_duplicate.min(RULES.len() - 1)];
        let own = library
            .writable(self.into)
            .ok_or("err_material_read_only")?;
        let is_library = text
            .trim_start_matches('\u{feff}')
            .trim_start()
            .starts_with('{');
        let outcomes = if is_library {
            own.import(text, rule).map_err(|_| "err_matw_file")?
        } else {
            let rows = csv::read_materials(text, "Imported").ok_or("err_matw_file")?;
            let mut out = own.take_over(rows.materials, rule);
            let refused = rows.refused.into_iter().map(|(line, why)| {
                let why = kangal_matdata::library::Refused::Unreadable(why);
                (format!("Line {line}"), Outcome::Refused(why))
            });
            out.extend(refused);
            out
        };
        library.changed = true;
        self.report = report(&outcomes);
        Ok(())
    }

    /// Opens the project library `text` that was read at [`Files::location`].
    pub fn open_project(&mut self, library: &mut Library, text: &str) -> Result<(), &'static str> {
        let location = std::mem::take(&mut self.location);
        let at = library
            .attach(&location, text)
            .map_err(|_| "err_matw_file")?;
        self.into = Shelf::Project(at);
        self.stored.retain(|p| p.location != location);
        self.stored.push(library.projects()[at].clone());
        self.report = format!(
            "{}: {} materials",
            shelf_name(library, self.into),
            library.on(self.into).len()
        );
        Ok(())
    }

    /// The project libraries that differ from their files, as files to write.
    pub fn changed_projects(&self, library: &Library) -> Vec<LibraryFile> {
        LibraryFile::changed(&self.stored, library)
    }

    /// The files of the project libraries.
    pub fn places(&self) -> Vec<String> {
        let all = self.stored.iter().map(|p| p.location.clone());
        all.filter(|l| !l.is_empty()).collect()
    }

    /// The file at [`Files::location`] holds `text` now. One that is no
    /// library is left alone.
    pub fn is_now(&mut self, library: &mut Library, text: &str) {
        let location = std::mem::take(&mut self.location);
        let Ok((now, _)) = Data::from_json(text) else {
            return;
        };
        let mut projects = library.projects().iter();
        match projects.find(|p| p.location == location) {
            Some(own) if own.library.materials() != now.materials() => {
                self.others.add(own.name(), location, now)
            }
            Some(_) => library.mark_unwritten(&location, false),
            None => {}
        }
    }

    /// What is in the library is what the files hold, for those that were
    /// read again.
    pub fn read_again(&mut self, library: &Library) {
        for location in self.others.taken() {
            let mut projects = library.projects().iter();
            if let Some(p) = projects.find(|p| p.location == location) {
                self.file_is((location, p.library.clone()));
            }
        }
    }

    /// The file at a place holds this library.
    pub fn file_is(&mut self, (location, library): (String, Data)) {
        for p in self.stored.iter_mut().filter(|p| p.location == location) {
            p.library = library.clone();
        }
    }

    /// Closes the chosen project library.
    pub fn close_project(&mut self, library: &mut Library) -> Result<(), &'static str> {
        let Shelf::Project(i) = self.into else {
            return Err("err_matw_no_project");
        };
        library.detach(i);
        self.into = Shelf::Own;
        Ok(())
    }
}

/// Asks for a file for the row `field`.
pub(super) fn ask_library(cx: &mut Cx, field: &'static str) {
    cx.file_request = Some(FileRequest::Text {
        field,
        extensions: &[EXTENSION, "json", "csv", "txt"],
    });
}

pub(super) fn ask_points(cx: &mut Cx, field: &'static str) {
    cx.file_request = Some(FileRequest::Text {
        field,
        extensions: &["csv", "txt"],
    });
}

fn give(cx: &mut Cx, name: &str, extension: &'static str, text: String) {
    cx.file_request = Some(FileRequest::Export {
        name: name.to_owned(),
        extension,
        bytes: text.into_bytes(),
    });
}

pub(super) fn export_library(cx: &mut Cx, name: &str, materials: &[Material]) {
    give(cx, name, EXTENSION, export(name, materials));
}

pub(super) fn export_rows(cx: &mut Cx, name: &str, materials: &[Material]) {
    give(cx, name, "csv", csv::write_materials(materials));
}

pub(super) fn export_points(cx: &mut Cx, name: &str, text: String) {
    give(cx, name, "csv", text);
}
