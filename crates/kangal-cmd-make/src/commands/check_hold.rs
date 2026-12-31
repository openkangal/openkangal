// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of the machining check about what holds the part: the choice, the
//! faces that stay free, and the list of the clampings.

use super::judge::{Facts, Judged};
use super::words;
use crate::build::Shape;
use crate::command::{Field, FieldValue, Pick};
use crate::i18n::{tr, Lang};
use crate::naming::{SubName, SubRef};
use crate::table::{Cell, Table};
use glam::DVec3;
use kangal_make::machining::{Hold, Kind, Setup};

pub(super) const HOLD: &str = "f_make_hold";
pub(super) const FREE: &str = "f_make_hold_free";
pub(super) const LONGER: &str = "f_make_hold_longer";
pub(super) const CLAMPINGS: &str = "f_make_clampings";

/// Not looked at, with anything, then [`Kind::ALL`].
const HOLDS: &[&str] = &[
    "make_hold_off",
    "make_hold_any",
    "make_hold_vice",
    "make_hold_clamps",
    "make_hold_screws",
    "make_hold_sucker",
    "make_hold_chuck",
];

#[derive(Default)]
pub(super) struct Holding {
    how: usize,
    free: Vec<SubName>,
    /// The next click is a face that stays free.
    pub picks: bool,
    longer: bool,
    /// The clamping chosen in the list.
    pub clamping: Option<usize>,
}

impl Holding {
    /// What is asked, with the faces as `shape` has them now.
    pub fn asked(&self, shape: &Shape) -> Hold {
        let kinds = match self.how {
            0 => Vec::new(),
            1 => Kind::ALL.to_vec(),
            n => vec![Kind::ALL[n - 2]],
        };
        let face = |name: &SubName| match shape.resolve(name) {
            Ok(SubRef::Face(f)) => Some(f),
            _ => None,
        };
        Hold {
            free: match kinds.is_empty() {
                true => Vec::new(),
                false => self.free.iter().filter_map(face).collect(),
            },
            longer: self.longer && !kinds.is_empty(),
            kinds,
        }
    }

    /// Another body has other faces.
    pub fn forget(&mut self) {
        self.free.clear();
        self.clamping = None;
    }

    /// Adds a face, or takes one out that was there.
    pub fn pick(&mut self, name: SubName) {
        match self.free.iter().position(|n| *n == name) {
            Some(at) => drop(self.free.remove(at)),
            None => self.free.push(name),
        }
    }

    pub fn rows(&self, judged: Option<&Judged>) -> Vec<Field> {
        let mut out = vec![Field {
            key: HOLD,
            value: FieldValue::Choice {
                options: HOLDS,
                selected: self.how,
            },
        }];
        if self.how == 0 {
            return out;
        }
        out.push(Field {
            key: FREE,
            value: FieldValue::Slot {
                filled: (!self.free.is_empty()).then_some(Pick::Several(self.free.len())),
                active: self.picks,
            },
        });
        out.push(Field {
            key: LONGER,
            value: FieldValue::Bool(self.longer),
        });
        let rows = setups(judged).len();
        if rows > 0 {
            out.push(Field {
                key: CLAMPINGS,
                value: FieldValue::List {
                    rows,
                    selected: self.clamping.filter(|c| *c < rows),
                },
            });
        }
        out
    }

    /// Takes the value of one of its rows; `false`: it is not one.
    pub fn set(&mut self, key: &str, value: &FieldValue) -> bool {
        match (key, value) {
            (HOLD, FieldValue::Choice { selected, .. }) if *selected < HOLDS.len() => {
                self.how = *selected;
                self.picks &= self.how != 0;
                self.clamping = None;
            }
            (FREE, FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.free.clear();
                }
                self.picks = *active;
            }
            (LONGER, FieldValue::Bool(on)) => self.longer = *on,
            _ => return false,
        }
        true
    }

    /// The outlines of what holds the part in the clamping chosen.
    pub fn drawn(&self, judged: &Judged) -> Vec<[DVec3; 2]> {
        let chosen = self.clamping.and_then(|c| setups(Some(judged)).get(c));
        let blocks = chosen.and_then(|s| s.held.as_ref()).map(|h| &h.blocks);
        blocks
            .into_iter()
            .flatten()
            .flat_map(|b| b.edges())
            .collect()
    }
}

/// The clampings on the mill.
pub(super) fn setups(judged: Option<&Judged>) -> &[Setup] {
    match judged.map(|j| &j.facts) {
        Some(Facts::Machined { clampings, .. }) => clampings,
        _ => &[],
    }
}

pub(super) fn table(judged: Option<&Judged>, lang: Lang) -> Table {
    let word = |key: &str| tr(lang, key).to_owned();
    let turned = matches!(
        judged.map(|j| &j.facts),
        Some(Facts::Machined { turned: true, .. })
    );
    let row = |(n, s): (usize, &Setup)| {
        let held = s.held.as_ref().map_or_else(String::new, |h| {
            let by = word(&format!("make_hold_{}", h.kind.key()));
            match h.blank {
                true => words::filled(&word("make_hold_blank"), &[by]),
                false => by,
            }
        });
        vec![
            Cell::text((n + 1 + usize::from(turned)).to_string()),
            Cell::text(held),
            Cell::text(words::direction(s.up)),
            Cell::text(s.faces.len().to_string()),
        ]
    };
    Table {
        heads: [
            "make_col_clamping",
            "make_col_held",
            "make_col_up",
            "make_col_faces",
        ]
        .map(word)
        .to_vec(),
        rows: setups(judged).iter().enumerate().map(row).collect(),
    }
}
