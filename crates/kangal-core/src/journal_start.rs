// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a journal was recorded on (docs/design/journal.md): the names of the
//! objects that were there, the id the next new one got, and the settings
//! that decide what a step does. With it a macro runs on another document:
//! an object that was there is found by its name, one the macro makes itself
//! by its place among the new ones.

use crate::doc::FeatureId;
use crate::journal::Step;
use crate::options::{table, Row};
use crate::session::Session;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

/// The head of a journal beside its version.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Start {
    /// The id the first new object got.
    pub next: u64,
    /// The names of the objects that were there, by id.
    pub objects: BTreeMap<u64, String>,
    pub settings: Settings,
}

/// The settings of the user that decide what a step does: the grid a point
/// snaps to, the constraints a tool makes, the options of [`OPTIONS`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub snap: bool,
    pub snap_3d: bool,
    pub geometrical: bool,
    pub dimensional: bool,
    pub primary: f64,
    pub graduations: u32,
    /// Options by their stored names.
    pub options: Map<String, Value>,
}

/// The options that change what a command makes or asks.
const OPTIONS: [&str; 8] = [
    "new_part_set",
    "keep_link",
    "delete_ask",
    "delete_children",
    "update",
    "import_exact",
    "import_surfaces",
    "import_curves",
];

/// The commands that turn a setting of [`Settings`] on or off: they are
/// steps themselves.
const TOGGLES: [&str; 4] = [
    "snap_to_point",
    "snap_3d",
    "geometrical_constraints",
    "dimensional_constraints",
];

/// Is `step` a change of the settings by itself?
pub(crate) fn changes_settings(step: &Step) -> bool {
    match step {
        Step::Run { command, .. } => TOGGLES.contains(&command.as_str()),
        Step::Settings { .. } => true,
        _ => false,
    }
}

impl Settings {
    pub fn of(s: &Session) -> Settings {
        let g = &s.cx.grid;
        let rows: Vec<&Row> = OPTIONS.iter().filter_map(|n| table::row(n)).collect();
        let values = s.cx.options.values(&rows);
        Settings {
            snap: g.snap,
            snap_3d: g.snap_3d,
            geometrical: g.geometric,
            dimensional: g.dimensional,
            primary: g.primary,
            graduations: g.graduations,
            options: rows
                .iter()
                .zip(&values)
                .filter_map(|(r, v)| Some((r.stored.to_owned(), r.write(v)?)))
                .collect(),
        }
    }

    /// Gives `s` these settings for as long as a macro runs: the user's
    /// stored options are not changed by it.
    pub fn lend(&self, s: &mut Session) {
        let g = &mut s.cx.grid;
        g.snap = self.snap;
        g.snap_3d = self.snap_3d;
        g.geometric = self.geometrical;
        g.dimensional = self.dimensional;
        if self.primary.is_finite() && self.primary > 0.0 && self.graduations > 0 {
            g.primary = self.primary;
            g.graduations = self.graduations;
        }
        for (name, stored) in &self.options {
            let known = OPTIONS.contains(&name.as_str());
            let Some(row) = table::row(name).filter(|_| known) else {
                continue;
            };
            if let Some(value) = row.read(stored) {
                // What the administrator locked stays.
                let _ = s.cx.options.set(row, &value);
                let _ = s.options_applied.set(row, &value);
            }
        }
    }
}

impl Start {
    /// The document and settings of `s` as they are now. A product's journal
    /// names components by their own ids and has no names here.
    pub fn of(s: &Session) -> Start {
        let state = &s.cx.doc.state;
        let named = !s.cx.doc.is_product();
        Start {
            next: if named { state.next_id } else { 0 },
            objects: state
                .features
                .iter()
                .filter(|_| named)
                .map(|f| (f.id.0, f.name.clone()))
                .collect(),
            settings: Settings::of(s),
        }
    }

    /// How the ids of a journal that began here read in `s`; `None` when
    /// they are the same there.
    pub(crate) fn ids_in(&self, s: &Session) -> Option<Ids> {
        let state = &s.cx.doc.state;
        if self.next == 0 || s.cx.doc.is_product() {
            return None;
        }
        let find = |name: &str| state.features.iter().find(|f| f.name == name);
        let there: BTreeMap<u64, Result<u64, String>> = self
            .objects
            .iter()
            .map(|(id, name)| {
                let same = s.cx.doc.feature(FeatureId(*id));
                let found = same.filter(|f| f.name == *name).or_else(|| find(name));
                (*id, found.map(|f| f.id.0).ok_or_else(|| name.clone()))
            })
            .collect();
        let moved = there.iter().any(|(id, to)| to.as_ref() != Ok(id));
        (moved || state.next_id != self.next).then(|| Ids {
            from: self.next,
            to: state.next_id,
            there,
        })
    }
}

/// Ids beyond the first new one by more than this are no objects a macro
/// made but marks of the program.
const MADE: u64 = 1 << 32;

/// The ids of a journal in another document.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Ids {
    from: u64,
    to: u64,
    /// The objects that were there: their id here, or the name missing here.
    there: BTreeMap<u64, Result<u64, String>>,
}

impl Ids {
    /// `step` with the ids of this document; Err: the name of an object it
    /// needs and this document has not.
    pub(crate) fn step(&self, step: &Step) -> Result<Step, String> {
        let missing: Rc<RefCell<Option<String>>> = Rc::default();
        let seen = missing.clone();
        let ids = self.clone();
        let read = move |id: u64| match ids.there.get(&id) {
            Some(Ok(here)) => *here,
            Some(Err(name)) => {
                seen.borrow_mut().get_or_insert_with(|| name.clone());
                id
            }
            None if id >= ids.from && id - ids.from < MADE => id - ids.from + ids.to,
            None => id,
        };
        let text = step.text();
        let out = crate::reading_ids(read, || serde_json::from_str(&text));
        let missing = missing.borrow_mut().take();
        match (missing, out) {
            (Some(name), _) => Err(name),
            (None, Ok(step)) => Ok(step),
            // A step reads back what it wrote; else it goes as it is.
            (None, Err(_)) => Ok(step.clone()),
        }
    }
}
