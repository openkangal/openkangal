// SPDX-License-Identifier: AGPL-3.0-or-later
//! Loads of a harmonic case that do not swing together, in its dialog: a load
//! is chosen in the list, and its size and how far it runs ahead stand below
//! (docs/design/response-cases.md).

use super::row;
use crate::analysis::{ItemId, LoadSwing, Study, StudyKind};
use crate::command::{Field, FieldValue};
use crate::units::{NumberFormat, Quantity};

/// The list.
pub(in crate::commands) const SWINGS: &str = "f_ana_load_swings";
const TIMES: &str = "f_ana_swing_times";
const DEGREES: &str = "f_ana_swing_degrees";

/// The loads of the study in the dialog.
#[derive(Default)]
pub(in crate::commands) struct Swings {
    loads: Vec<(ItemId, String)>,
    own: Vec<LoadSwing>,
    chosen: usize,
}

impl Swings {
    pub(in crate::commands) fn of(study: &Study) -> Swings {
        let loads = study.acting_loads().map(|l| (l.id, l.name.clone()));
        Swings {
            loads: loads.collect(),
            own: study.loads.iter().map(|l| study.swing_of(l.id)).collect(),
            chosen: 0,
        }
    }

    fn chosen(&self) -> Option<LoadSwing> {
        let id = self.loads.get(self.chosen)?.0;
        let own = self.own.iter().find(|w| w.load == id).copied();
        Some(own.unwrap_or(LoadSwing::usual(id)))
    }

    /// One load alone has no other to run ahead of.
    pub(in crate::commands) fn push_rows(&self, kind: StudyKind, out: &mut Vec<Field>) {
        let takes = kind.has_phases() && self.loads.len() > 1;
        let Some(own) = self.chosen().filter(|_| takes) else {
            return;
        };
        let list = FieldValue::List {
            rows: self.loads.len(),
            selected: Some(self.chosen),
        };
        out.push(row(SWINGS, list));
        out.push(row(TIMES, FieldValue::Number(own.times)));
        out.push(row(DEGREES, FieldValue::Number(own.degrees)));
    }

    pub(in crate::commands) fn names(&self, f: &NumberFormat) -> Vec<String> {
        let of = |(id, name): &(ItemId, String)| {
            let own = self.own.iter().find(|w| w.load == *id);
            own.filter(|w| !w.is_usual()).map_or_else(
                || name.clone(),
                |w| format!("{name}: {}", swing_words(w, f)),
            )
        };
        self.loads.iter().map(of).collect()
    }

    pub(in crate::commands) fn select(&mut self, row: Option<usize>) {
        self.chosen = row.unwrap_or(0).min(self.loads.len().saturating_sub(1));
    }

    pub(in crate::commands) fn set(&mut self, key: &str, value: &FieldValue) -> bool {
        let (Some(mut own), FieldValue::Number(v)) = (self.chosen(), value) else {
            return false;
        };
        match key {
            TIMES if v.is_finite() => own.times = *v,
            DEGREES if v.abs() <= 360.0 => own.degrees = *v,
            TIMES | DEGREES => return true,
            _ => return false,
        }
        self.own.retain(|w| w.load != own.load);
        self.own.push(own);
        true
    }

    /// Those that go into the study.
    pub(in crate::commands) fn kept(&self) -> Vec<LoadSwing> {
        self.own.iter().filter(|w| !w.is_usual()).copied().collect()
    }
}

pub(super) fn quantity_of(key: &str) -> Option<Quantity> {
    matches!(key, TIMES | DEGREES).then_some(Quantity::Real)
}

/// `2 times, 90° ahead`.
pub(crate) fn swing_words(w: &LoadSwing, f: &NumberFormat) -> String {
    format!(
        "{} times, {}\u{b0} ahead",
        f.result_number(Quantity::Real, w.times),
        f.result_number(Quantity::Real, w.degrees)
    )
}
