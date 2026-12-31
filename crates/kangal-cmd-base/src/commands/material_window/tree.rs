// SPDX-License-Identifier: AGPL-3.0-or-later
//! The left column of the material window: the libraries as a tree, what is
//! shown of them, and the search.

use crate::command::{Level, ListRow};
use crate::material::{Library, Shelf};
use kangal_matdata::Material;
use std::collections::BTreeSet;

/// What the tree shows, in the order of [`Show::KEYS`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Show {
    #[default]
    All,
    Builtin,
    Own,
    Projects,
    Favourites,
    Recent,
}

impl Show {
    const ALL: [Show; 6] = [
        Show::All,
        Show::Builtin,
        Show::Own,
        Show::Projects,
        Show::Favourites,
        Show::Recent,
    ];
    pub const KEYS: &'static [&'static str] = &[
        "matw_show_all",
        "matw_show_builtin",
        "matw_show_own",
        "matw_show_projects",
        "matw_show_favourites",
        "matw_show_recent",
    ];

    pub fn index(self) -> usize {
        Show::ALL.iter().position(|s| *s == self).unwrap_or(0)
    }

    pub fn at(index: usize) -> Show {
        Show::ALL.get(index).copied().unwrap_or_default()
    }
}

/// A material of a library: where it stands and its name there.
pub(super) type Place = (Shelf, String);

/// One row of the tree.
#[derive(Clone, Debug, PartialEq)]
enum Row {
    /// A library, or a group in it: what it is called and its path.
    Branch {
        depth: usize,
        path: String,
        name: String,
    },
    Leaf {
        depth: usize,
        place: Place,
        text: String,
    },
}

/// The tree with what the user opened and searches for.
#[derive(Default)]
pub(super) struct Tree {
    pub show: Show,
    pub search: String,
    /// The paths of the branches the user opened.
    open: BTreeSet<String>,
    rows: Vec<Row>,
}

/// The name of a library.
pub(super) fn shelf_name(library: &Library, shelf: Shelf) -> String {
    match shelf {
        Shelf::Builtin => "Built-in".into(),
        Shelf::Own => "My library".into(),
        Shelf::Project(i) => (library.projects().get(i)).map_or_else(String::new, |p| p.name()),
    }
}

/// The branch a material stands in.
fn group_of(m: &Material) -> &str {
    match m.group.trim() {
        "" => m.family.label(),
        group => group,
    }
}

/// Does `m` have every word of the search in its name, group, family or
/// description?
fn found(m: &Material, words: &[String]) -> bool {
    let text = [&m.name, &m.group, m.family.label(), &m.description].join(" ");
    let text = text.to_lowercase();
    words.iter().all(|w| text.contains(w))
}

impl Tree {
    /// Is a branch at `path` open? Every one while the user searches.
    fn is_open(&self, path: &str) -> bool {
        !self.search.trim().is_empty() || self.open.contains(path)
    }

    /// Opens the branches above `place`.
    pub fn reveal(&mut self, library: &Library, place: &Place) {
        let found = library.on(place.0).iter().find(|m| m.name == place.1);
        if let Some(m) = found {
            let shelf = shelf_name(library, place.0);
            self.open.insert(format!("{shelf}/{}", group_of(m)));
            self.open.insert(shelf);
        }
    }

    /// Lists the materials again.
    pub fn list(&mut self, library: &Library) {
        let search = self.search.to_lowercase();
        let words: Vec<String> = search.split_whitespace().map(str::to_owned).collect();
        self.rows = match self.show {
            Show::Favourites => named(library, library.favourites(), &words),
            Show::Recent => named(library, library.recent(), &words),
            _ => self.branches(library, &words),
        };
    }

    fn branches(&self, library: &Library, words: &[String]) -> Vec<Row> {
        let mut rows = Vec::new();
        for shelf in library.shelves().filter(|s| self.shows(*s)) {
            let materials: Vec<&Material> = (library.on(shelf).iter())
                .filter(|m| found(m, words))
                .collect();
            // The user's own library is there also while it is empty.
            if materials.is_empty() && (shelf == Shelf::Builtin || !words.is_empty()) {
                continue;
            }
            let name = shelf_name(library, shelf);
            rows.push(Row::Branch {
                depth: 0,
                path: name.clone(),
                name: format!("{name} ({})", materials.len()),
            });
            if self.is_open(&name) {
                self.groups(library, (shelf, &name), &materials, &mut rows);
            }
        }
        rows
    }

    /// The groups of one library, each with its materials while it is open.
    fn groups(
        &self,
        library: &Library,
        (shelf, name): (Shelf, &str),
        materials: &[&Material],
        rows: &mut Vec<Row>,
    ) {
        let mut groups: Vec<&str> = Vec::new();
        for m in materials {
            if !groups.contains(&group_of(m)) {
                groups.push(group_of(m));
            }
        }
        for group in groups {
            let path = format!("{name}/{group}");
            let open = self.is_open(&path);
            rows.push(Row::Branch {
                depth: 1,
                path,
                name: group.to_owned(),
            });
            let of_group = materials.iter().filter(|m| open && group_of(m) == group);
            rows.extend(of_group.map(|m| leaf(library, 2, (shelf, m.name.clone()))));
        }
    }

    fn shows(&self, shelf: Shelf) -> bool {
        match self.show {
            Show::Builtin => shelf == Shelf::Builtin,
            Show::Own => shelf == Shelf::Own,
            Show::Projects => matches!(shelf, Shelf::Project(_)),
            _ => true,
        }
    }

    /// Row `at` was clicked: a branch opens or closes, a material is the
    /// answer.
    pub fn click(&mut self, library: &Library, at: usize) -> Option<Place> {
        match self.rows.get(at)?.clone() {
            Row::Leaf { place, .. } => Some(place),
            Row::Branch { path, .. } => {
                if !self.open.remove(&path) {
                    self.open.insert(path);
                }
                self.list(library);
                None
            }
        }
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    /// The row of `place`, when it is shown.
    pub fn row_of(&self, place: Option<&Place>) -> Option<usize> {
        let place = place?;
        let is = |r: &Row| matches!(r, Row::Leaf { place: p, .. } if p == place);
        self.rows.iter().position(is)
    }

    pub fn list_rows(&self) -> Vec<ListRow> {
        let text = |r: &Row| match r {
            Row::Branch { name, .. } => name.clone(),
            Row::Leaf { text, .. } => text.clone(),
        };
        self.rows.iter().map(|r| ListRow::plain(text(r))).collect()
    }

    pub fn levels(&self) -> Vec<Level> {
        let level = |r: &Row| match r {
            Row::Branch { depth, path, .. } => Level {
                depth: *depth,
                open: Some(self.is_open(path)),
            },
            Row::Leaf { depth, .. } => Level {
                depth: *depth,
                open: None,
            },
        };
        self.rows.iter().map(level).collect()
    }
}

fn leaf(library: &Library, depth: usize, place: Place) -> Row {
    let star = if library.is_favourite(&place.1) {
        " *"
    } else {
        ""
    };
    Row::Leaf {
        depth,
        text: format!("{}{star}", place.1),
        place,
    }
}

/// The materials of a list of names, those that are still in a library.
fn named(library: &Library, names: &[String], words: &[String]) -> Vec<Row> {
    let of = |name: &String| {
        let place = library.place_of(name)?;
        let m = library.on(place.0).iter().find(|m| m.name == place.1)?;
        found(m, words).then(|| leaf(library, 0, place))
    };
    names.iter().filter_map(of).collect()
}
