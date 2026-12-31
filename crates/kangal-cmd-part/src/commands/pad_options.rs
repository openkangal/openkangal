// SPDX-License-Identifier: AGPL-3.0-or-later
//! The options of Pad and Pocket beside their limits
//! (docs/design/part-options.md §1): Thick Profile (Thin Pad and
//! Thin Pocket) and, under More, the draft of the sides.

use super::pad_ends::PadEnds;
use crate::command::{Field, FieldValue};
use crate::doc::{Extrusion, ThinProfile};

const THICK: &str = "f_extrude_thick";
const THICKNESS1: &str = "f_extrude_thickness1";
const THICKNESS2: &str = "f_extrude_thickness2";
const NEUTRAL: &str = "f_extrude_neutral";
const MERGE: &str = "f_extrude_merge_ends";
const DRAFT: &str = "f_extrude_draft";

/// The values of the rows; the thicknesses are kept while Thick is off.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PadOptions {
    pub thick: bool,
    thin: ThinProfile,
    /// Radians; 0 is no draft.
    draft: f64,
    pub ends: PadEnds,
}

impl PadOptions {
    pub fn of(ext: &Extrusion) -> PadOptions {
        PadOptions {
            thick: ext.thin.is_some(),
            thin: ext.thin.unwrap_or_default(),
            draft: ext.draft.unwrap_or(0.0),
            ends: PadEnds::of(ext),
        }
    }

    pub fn write(&self, ext: &mut Extrusion) {
        ext.thin = self.thick.then_some(self.thin);
        ext.draft = (self.draft != 0.0).then_some(self.draft);
        self.ends.write(ext);
    }

    /// Is a row under More in use?
    pub fn refined(&self) -> bool {
        self.draft != 0.0 || self.ends.refined()
    }

    /// The Thick rows, always shown.
    pub fn rows(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let mut rows = vec![row(THICK, FieldValue::Bool(self.thick))];
        if self.thick {
            rows.push(row(THICKNESS1, FieldValue::Length(self.thin.thickness1)));
            // Neutral Fiber: symmetric about the profile.
            if !self.thin.neutral {
                rows.push(row(THICKNESS2, FieldValue::Length(self.thin.thickness2)));
            }
            rows.push(row(NEUTRAL, FieldValue::Bool(self.thin.neutral)));
            rows.push(row(MERGE, FieldValue::Bool(self.thin.merge_ends)));
        }
        rows
    }

    /// The rows under More.
    pub fn more_rows(&self) -> Vec<Field> {
        vec![Field {
            key: DRAFT,
            value: FieldValue::Angle(self.draft),
        }]
    }

    /// Takes a row's new value; `false` when `key` is another row.
    pub fn set(&mut self, key: &str, value: &FieldValue) -> bool {
        match (key, value) {
            (THICK, FieldValue::Bool(v)) => self.thick = *v,
            (NEUTRAL, FieldValue::Bool(v)) => self.thin.neutral = *v,
            (MERGE, FieldValue::Bool(v)) => self.thin.merge_ends = *v,
            (THICKNESS1, FieldValue::Length(v)) => self.thin.thickness1 = *v,
            (THICKNESS2, FieldValue::Length(v)) => self.thin.thickness2 = *v,
            (DRAFT, FieldValue::Angle(v)) => self.draft = *v,
            _ => return self.ends.set(key, value),
        }
        true
    }
}
