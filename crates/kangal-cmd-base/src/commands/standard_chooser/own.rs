// SPDX-License-Identifier: AGPL-3.0-or-later
//! The user's own part files among the standard parts
//! (docs/design/standard-parts.md section 8).

use super::keys::{GROUPS, GROUPS_AND_OWN};
use super::{choice_of, picture, place_of, Row, Shown, StandardChooser};
use crate::command::{FieldValue, ListRow, Picture};
use crate::own_parts::{OwnPart, OwnParts};
use crate::platform::now_ms;
use std::sync::Arc;

/// How long one drawing of the list may go on computing pictures; the
/// others follow with the next. In milliseconds.
const PATIENCE: f64 = 60.0;
/// A file longer than this has no picture: computing it would hold up the
/// dialog.
const LONG: usize = 2_000_000;

impl StandardChooser {
    /// Offers `parts` as well: what the folder holds now.
    pub fn offer(&mut self, parts: &OwnParts) {
        if self
            .own_parts
            .as_ref()
            .is_some_and(|p| Arc::ptr_eq(p, parts))
        {
            return;
        }
        self.own_parts = Some(parts.clone());
        // The one chosen, as its file is now.
        if let Some(own) = &self.own {
            let now = parts.iter().find(|p| p.location == own.location);
            self.own = now.cloned();
        }
        if self.text.trim().is_empty() {
            self.list_group();
        } else {
            let text = self.text.clone();
            self.search(&text);
        }
        if self.shown == Shown::Own && self.own.is_none() {
            if let Some(first) = self.listed.first().cloned() {
                self.take(&first);
            }
        }
    }

    /// The own part chosen; `None`: one of the library.
    pub fn own(&self) -> Option<&Arc<OwnPart>> {
        self.own.as_ref()
    }

    pub(super) fn own_rows(&self, wanted: impl Fn(&OwnPart) -> bool) -> Vec<Row> {
        let parts = self.own_parts.iter().flat_map(|p| p.iter());
        let parts = parts.filter(|p| wanted(p));
        parts.map(|p| Row::Own(p.clone())).collect()
    }

    pub(super) fn group_row(&self) -> FieldValue {
        let at = match self.shown {
            Shown::All => 0,
            Shown::Group(g) => place_of(g).map_or(0, |i| i + 1),
            Shown::Own => GROUPS_AND_OWN.len() - 1,
        };
        let names = match self.own_parts {
            Some(_) => GROUPS_AND_OWN,
            None => GROUPS,
        };
        choice_of(names, at)
    }
}

/// The line of the list.
pub(super) fn entry(part: &OwnPart) -> ListRow {
    let mut text = part.part_number.clone();
    if !part.description.is_empty() {
        text.push_str(&format!(", {}", part.description));
    }
    ListRow::plain(text)
}

/// The table under More.
pub(super) fn facts(part: &OwnPart) -> Vec<ListRow> {
    let of = &part.document().state.properties;
    let text = |t: &Option<String>| t.clone().unwrap_or_default();
    let rows = [
        ("Part number", part.part_number.clone()),
        ("Description", part.description.clone()),
        ("Nomenclature", text(&of.nomenclature)),
        ("Material", text(&of.material)),
        ("Revision", text(&of.revision)),
        ("File", part.location.clone()),
    ];
    let known = rows.into_iter().filter(|(_, value)| !value.is_empty());
    known
        .map(|(name, value)| ListRow::plain(format!("{name}\t{value}\t")))
        .collect()
}

/// The pictures of one drawing of the list, within [`PATIENCE`].
#[derive(Default)]
pub(super) struct Pictures {
    since: Option<f64>,
}

impl Pictures {
    pub fn of(&mut self, part: &OwnPart) -> Arc<Picture> {
        let key = format!("own {:x}", part.stamp);
        if let Some(known) = picture::made(&key) {
            return known;
        }
        // Without a timer it takes the time it takes.
        let now = now_ms().unwrap_or(0.0);
        let since = *self.since.get_or_insert(now);
        if part.text.len() > LONG || now - since > PATIENCE {
            return Arc::default();
        }
        picture::keep(&key, picture::shaded(part.mesh()))
    }
}
