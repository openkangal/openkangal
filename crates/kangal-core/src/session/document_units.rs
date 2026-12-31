// SPDX-License-Identifier: AGPL-3.0-or-later
//! The units a document keeps, as its session shows them
//! (docs/design/document-units.md).

use super::Session;
use crate::command::FieldValue;
use crate::units::UnitSystem;

/// The command whose dialog has the units, and its row.
pub const COMMAND: &str = "document_units";
pub const ROW: &str = "f_document_units";
/// The choices of the row: those of whoever opens it, then
/// [`UnitSystem::ALL`].
pub const CHOICES: &[&str] = &[
    "opt_units_person",
    "opt_system_mm",
    "opt_system_m",
    "opt_system_cm",
    "opt_system_in",
    "opt_system_ft",
];

/// The place of `units` in [`CHOICES`].
pub fn place(units: Option<UnitSystem>) -> usize {
    units.map_or(0, |u| u as usize + 1)
}

/// The units at place `at` of [`CHOICES`].
pub fn at(at: usize) -> Option<UnitSystem> {
    UnitSystem::ALL.get(at.checked_sub(1)?).copied()
}

impl Session {
    /// The user chose the units of the document in the status bar: the
    /// command runs at once, one undo step. False while another command
    /// runs, or where the document cannot be changed.
    pub fn choose_units(&mut self, units: Option<UnitSystem>) -> bool {
        if self.active.is_some() || !self.run(COMMAND) {
            return false;
        }
        let row = FieldValue::Choice {
            options: CHOICES,
            selected: place(units),
        };
        self.set_field(ROW, row);
        self.ok();
        self.cx.doc.units() == units
    }

    /// A document just made keeps `units` from the start.
    pub fn begin_in_units(&mut self, units: Option<UnitSystem>) {
        let clean = !self.cx.doc.is_modified();
        self.cx.doc.set_units(units);
        if clean {
            self.cx.doc.mark_saved();
        }
        self.follow_document_units();
    }

    /// What is shown follows the units of the document: after it was opened,
    /// changed or undone, and after the options were replaced.
    pub(crate) fn follow_document_units(&mut self) {
        let units = self.cx.doc.units();
        self.options_applied.document_units = units;
        if self.cx.options.document_units == units {
            return;
        }
        self.cx.options.document_units = units;
        self.refresh_kept_measures();
        self.sync_active();
        self.preview_due |= self.active.is_some();
        self.generation += 1;
    }
}
