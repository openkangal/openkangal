// SPDX-License-Identifier: AGPL-3.0-or-later
//! Choosing a standard part (docs/design/standard-parts.md section 5): a
//! search and a list with pictures, then size, length and class. The rows are
//! the same in the part and in the product; the dialog around them says where
//! the part goes.
//!
//! What was set stays when another part is chosen, as far as it has it: from
//! a hexagon screw M10 x 40 to a socket head screw M10 x 40.
//!
//! Where the dialog can place them, the user's own part files are rows of the
//! same list (`own.rs`, section 8).

mod facts;
mod keys;
mod own;
pub mod picture;
mod used;

pub use facts::designation;
pub use keys::{DATA, FOLDER, LENGTH, LIST, SEARCH, SIZE};
pub use used::{remember_use, PREFERENCES};

use crate::command::{Field, FieldValue, ListRow, Picture};
use crate::i18n::Lang;
use crate::intern;
use crate::own_parts::{OwnPart, OwnParts};
use crate::params::fields::standard_input_key;
use crate::standard_part::library::{self, Choice, Family, Group, Refusal, ThreadLook};
use crate::units::NumberFormat;
use keys::*;
use std::sync::Arc;

/// The rows about which part it is.
pub struct StandardChooser {
    text: String,
    shown: Shown,
    listed: Vec<Row>,
    choice: Choice,
    /// Those used last, the first first.
    used: Vec<Choice>,
    /// The user's own parts; `None`: the dialog does not place them.
    own_parts: Option<OwnParts>,
    /// The one chosen, in the place of `choice`.
    own: Option<Arc<OwnPart>>,
    /// Written in when the dialog is brought up to date.
    pub format: NumberFormat,
}

/// What the list shows while nothing is searched.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Shown {
    All,
    Group(Group),
    Own,
}

/// A row of the list.
#[derive(Clone)]
enum Row {
    Standard(Choice),
    Own(Arc<OwnPart>),
}

impl StandardChooser {
    /// Starts with `choice`; its group is listed.
    pub fn new(choice: &Choice, format: NumberFormat) -> StandardChooser {
        let choice = filled(choice);
        let mut chooser = StandardChooser {
            text: String::new(),
            shown: library::catalogue::family(&choice.family)
                .map_or(Shown::All, |f| Shown::Group(f.about().group)),
            listed: Vec::new(),
            choice,
            used: Vec::new(),
            own_parts: None,
            own: None,
            format,
        };
        chooser.list_group();
        chooser
    }

    /// Size, length and free values all written out.
    pub fn choice(&self) -> &Choice {
        &self.choice
    }

    /// Why this makes no part.
    pub fn refusal(&self) -> Option<Refusal> {
        library::data(&self.choice).err()
    }

    /// The family of the part, if it is one of the library.
    fn family(&self) -> Option<&'static dyn Family> {
        if self.own.is_some() {
            return None;
        }
        library::catalogue::family(&self.choice.family)
    }

    /// The rows a user sets.
    pub fn rows(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let mut rows = vec![
            row(SEARCH, FieldValue::Edit),
            row(GROUP, self.group_row()),
            row(
                LIST,
                FieldValue::List {
                    rows: self.listed.len(),
                    selected: self.selected(),
                },
            ),
        ];
        if self.shown == Shown::Own {
            rows.push(row(FOLDER, FieldValue::Edit));
        }
        let Some(family) = self.family() else {
            rows.extend(self.own.iter().map(|_| row(DESIGNATION, FieldValue::Text)));
            return rows;
        };
        let sizes = family.sizes();
        if !sizes.is_empty() {
            let at = sizes.iter().position(|s| *s == self.choice.size);
            let sizes = intern::list(sizes);
            rows.push(row(SIZE, choice_of(sizes, at.unwrap_or(0))));
        }
        if let Some(length) = self.choice.length {
            let (names, at) = self.stock(family, length);
            rows.push(row(STOCK, choice_of(names, at)));
            rows.push(row(LENGTH, FieldValue::Length(length)));
        }
        let classes = family.classes();
        if classes.len() > 1 {
            let chosen = self.choice.class.as_deref().unwrap_or(classes[0]);
            let at = classes.iter().position(|c| *c == chosen).unwrap_or(0);
            rows.push(row(CLASS, choice_of(classes, at)));
        }
        rows.extend(family.inputs(&self.choice.size).iter().map(|input| {
            let v = self.choice.value(input);
            let value = if input.length {
                FieldValue::Length(v)
            } else {
                FieldValue::Number(v)
            };
            row(standard_input_key(input), value)
        }));
        rows.push(row(DESIGNATION, FieldValue::Text));
        rows
    }

    /// The rows under More: how the thread is drawn and all that is known
    /// about the part.
    pub fn more(&self) -> Vec<Field> {
        if let Some(part) = &self.own {
            let rows = own::facts(part).len();
            let selected = None;
            let value = FieldValue::List { rows, selected };
            return vec![Field { key: DATA, value }];
        }
        let data = library::data(&self.choice).ok();
        let toothed = self.family().is_some_and(|f| f.has_teeth());
        let threaded = toothed || data.as_ref().is_some_and(|d| d.thread.is_some());
        let thread = threaded.then(|| Field {
            key: THREAD,
            value: choice_of(THREADS, usize::from(self.modelled())),
        });
        let facts = data.map(|d| Field {
            key: DATA,
            value: FieldValue::List {
                rows: facts::rows(&self.choice, &d, &self.format).len(),
                selected: None,
            },
        });
        thread.into_iter().chain(facts).collect()
    }

    /// The thread is cut, not only drawn as lines: not the usual look.
    pub fn modelled(&self) -> bool {
        self.choice.thread == ThreadLook::Modelled
    }

    /// Takes a row of [`Self::rows`] or [`Self::more`]; false: not its own.
    pub fn set(&mut self, key: &str, value: &FieldValue) -> bool {
        match (key, value) {
            (GROUP, FieldValue::Choice { selected, .. }) => {
                self.shown = match selected.checked_sub(1) {
                    None => Shown::All,
                    Some(i) => Group::ALL.get(i).map_or(Shown::Own, |g| Shown::Group(*g)),
                };
                self.text.clear();
                self.list_group();
                return true;
            }
            (LIST, FieldValue::List { selected, .. }) => {
                if let Some(hit) = selected.and_then(|i| self.listed.get(i)).cloned() {
                    self.take(&hit);
                }
                return true;
            }
            _ => {}
        }
        let Some(family) = self.family() else {
            return false;
        };
        match (key, value) {
            (SIZE, FieldValue::Choice { selected, .. }) => {
                if let Some(size) = family.sizes().get(*selected) {
                    self.resize(size);
                }
            }
            (STOCK, FieldValue::Choice { selected, .. }) => {
                let stock = usual_lengths(family, &self.choice);
                if let Some(l) = selected.checked_sub(1).and_then(|i| stock.get(i)) {
                    self.choice.length = Some(*l);
                }
            }
            (LENGTH, FieldValue::Length(l)) => self.choice.length = Some(*l),
            (CLASS, FieldValue::Choice { selected, .. }) => {
                self.choice.class = family.classes().get(*selected).map(|c| (*c).into());
            }
            (THREAD, FieldValue::Choice { selected, .. }) => {
                self.choice.thread = match selected {
                    0 => ThreadLook::Cosmetic,
                    _ => ThreadLook::Modelled,
                };
            }
            (_, FieldValue::Length(v) | FieldValue::Number(v)) => {
                let inputs = family.inputs(&self.choice.size);
                let input = inputs.iter().find(|i| standard_input_key(i) == key);
                let Some(input) = input else {
                    return false;
                };
                self.choice.values.insert(input.key.into(), *v);
            }
            _ => return false,
        }
        true
    }

    /// The search changed: lists what it finds and takes the first, or, if
    /// the part shown is among them, what the text says about it.
    pub fn search(&mut self, text: &str) {
        self.text = text.to_owned();
        if text.trim().is_empty() {
            self.list_group();
            return;
        }
        self.shown = Shown::All;
        self.listed = library::find(text).into_iter().map(Row::Standard).collect();
        self.listed.extend(self.own_rows(|p| p.matches(text)));
        let at = self.selected().unwrap_or(0);
        if let Some(hit) = self.listed.get(at).cloned() {
            self.take(&hit);
        }
    }

    fn take(&mut self, row: &Row) {
        self.own = match row {
            Row::Standard(hit) => {
                self.choice = carried(hit, &self.choice);
                None
            }
            Row::Own(part) => Some(part.clone()),
        };
    }

    /// Takes the size that belongs to a hole or shaft of `diameter` mm, in
    /// the series of the present one if it can;
    /// false if there is none.
    pub fn fit(&mut self, diameter: f64) -> bool {
        let family = self.family();
        let size =
            family.and_then(|f| library::catalogue::size_for(f, &self.choice.size, diameter));
        if let Some(size) = size {
            self.resize(size);
        }
        size.is_some()
    }

    fn resize(&mut self, size: &str) {
        let mut to = library::catalogue::resized(&self.choice, size);
        to.length = None;
        self.choice = carried(&to, &self.choice);
    }

    /// The rows of list `key`, if it is one of these.
    pub fn list(&self, key: &str) -> Option<Vec<ListRow>> {
        match key {
            LIST => Some(self.listed.iter().map(Row::entry).collect()),
            DATA => {
                if let Some(part) = &self.own {
                    return Some(own::facts(part));
                }
                let data = library::data(&self.choice).ok()?;
                Some(facts::rows(&self.choice, &data, &self.format))
            }
            _ => None,
        }
    }

    pub fn columns(&self, key: &str) -> Vec<String> {
        match key {
            DATA => facts::COLUMNS.map(String::from).to_vec(),
            _ => Vec::new(),
        }
    }

    pub fn pictures(&self, key: &str) -> Vec<Arc<Picture>> {
        match key {
            LIST => {
                let mut own = own::Pictures::default();
                let of = |row: &Row| match row {
                    Row::Standard(c) => picture::of_family(&c.family),
                    Row::Own(part) => own.of(part),
                };
                self.listed.iter().map(of).collect()
            }
            _ => Vec::new(),
        }
    }

    /// The text of row `key`, if it is one of these.
    pub fn text(&self, key: &str, lang: Lang) -> Option<String> {
        match key {
            SEARCH => Some(self.text.clone()),
            DESIGNATION if self.own.is_some() => {
                self.own.as_ref().map(|part| part.part_number.clone())
            }
            DESIGNATION => Some(match library::data(&self.choice) {
                Ok(data) => data.designation,
                Err(why) => crate::standard_part::failure(why).text(lang),
            }),
            _ => None,
        }
    }

    fn list_group(&mut self) {
        let families = library::catalogue::all().iter().map(|f| f.about());
        let shown = families.filter(|a| match self.shown {
            Shown::All => true,
            Shown::Group(g) => a.group == g,
            Shown::Own => false,
        });
        let shown = shown.map(|a| Row::Standard(Choice::new(a.id, "")));
        self.listed = self.used_rows();
        self.listed.extend(shown);
        if matches!(self.shown, Shown::All | Shown::Own) {
            self.listed.extend(self.own_rows(|_| true));
        }
    }

    fn selected(&self) -> Option<usize> {
        let is_it = |row: &Row| match (row, &self.own) {
            (Row::Standard(c), None) => c.family == self.choice.family,
            (Row::Own(a), Some(b)) => a.location == b.location,
            _ => false,
        };
        // The very part among those used last, else the row of its kind.
        let exact = |c: &Choice| c.size == self.choice.size && c.length == self.choice.length;
        let find = |wanted: &dyn Fn(&Choice) -> bool| {
            let fits = |row: &Row| match row {
                Row::Standard(c) => is_it(row) && wanted(c),
                Row::Own(_) => is_it(row),
            };
            self.listed.iter().position(fits)
        };
        find(&exact)
            .or_else(|| find(&|c| c.size.is_empty()))
            .or_else(|| find(&|_| true))
    }

    /// The lengths in stock as a list to choose from, and which it is.
    fn stock(&self, family: &dyn Family, length: f64) -> (&'static [&'static str], usize) {
        let usual = usual_lengths(family, &self.choice);
        let at = usual.iter().position(|l| (l - length).abs() < 1e-9);
        let write = |l: &f64| {
            let q = crate::units::Quantity::Length;
            intern::text(&self.format.text(q, *l))
        };
        let names = std::iter::once(OTHER_LENGTH).chain(usual.iter().map(write));
        (intern::list(names.collect()), at.map_or(0, |i| i + 1))
    }
}

impl Row {
    fn entry(&self) -> ListRow {
        match self {
            Row::Standard(hit) => entry(hit),
            Row::Own(part) => own::entry(part),
        }
    }
}

fn place_of(group: Group) -> Option<usize> {
    Group::ALL.iter().position(|g| *g == group)
}

fn choice_of(options: &'static [&'static str], selected: usize) -> FieldValue {
    FieldValue::Choice { options, selected }
}

fn usual_lengths(family: &dyn Family, choice: &Choice) -> Vec<f64> {
    family.lengths(choice).map_or(Vec::new(), |l| l.usual)
}

/// In the place of a standard.
const USUAL_SIZES: &str = "usual sizes";

/// A line of the list: the name, the standard and what a search has found
/// beyond the family.
fn entry(hit: &Choice) -> ListRow {
    let Some(family) = library::catalogue::family(&hit.family) else {
        return ListRow::plain(hit.family.clone());
    };
    let about = family.about();
    let standard = match about.standard {
        "" => USUAL_SIZES,
        standard => standard,
    };
    let mut text = format!("{}, {standard}", about.name);
    if !hit.size.is_empty() {
        text.push_str(&format!(" - {}", hit.size));
    }
    if let Some(length) = hit.length {
        text.push_str(&format!(" x {length}"));
    }
    ListRow::plain(text)
}

/// `to` with what it leaves open taken from `from`, where the family of
/// `to` has it.
fn carried(to: &Choice, from: &Choice) -> Choice {
    let mut full = to.clone();
    full.thread = from.thread;
    let Some(family) = library::catalogue::family(&to.family) else {
        return full;
    };
    if full.size.is_empty() && family.sizes().contains(&from.size.as_str()) {
        full.size = from.size.clone();
    }
    if full.class.is_none() {
        let has = |c: &&String| family.classes().contains(&c.as_str());
        full.class = from.class.as_ref().filter(has).cloned();
    }
    if full.values.is_empty() && to.family == from.family {
        full.values = library::catalogue::resized(from, &full.size).values;
    }
    let sized = filled(&full);
    if full.length.is_none() {
        let range = family.lengths(&sized);
        let fits = |l: &f64| {
            range
                .as_ref()
                .is_some_and(|r| (r.least..=r.most).contains(l))
        };
        full.length = from.length.filter(fits);
    }
    filled(&full)
}

/// The choice with everything written out, so that every number of it is a
/// parameter; as it is if it makes no part.
pub fn filled(choice: &Choice) -> Choice {
    let Ok((family, mut full)) = library::catalogue::complete(choice) else {
        return choice.clone();
    };
    for input in family.inputs(&full.size) {
        let value = full.value(&input);
        full.values.insert(input.key.into(), value);
    }
    full
}

#[cfg(test)]
mod tests;
