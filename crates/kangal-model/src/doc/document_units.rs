// SPDX-License-Identifier: AGPL-3.0-or-later
//! The units a document keeps (docs/design/document-units.md).

use super::Document;
use crate::units::UnitSystem;

impl Document {
    pub fn units(&self) -> Option<UnitSystem> {
        self.state.units
    }

    /// The document is shown and typed in `units` from now on; `None`: in
    /// those of whoever opens it. No number of it changes. No undo step of
    /// its own.
    pub fn set_units(&mut self, units: Option<UnitSystem>) {
        self.state.units = units;
        if let Some(d) = self.drawing_mut() {
            d.write_in(units);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_of_document_keeps_its_units_in_its_file() {
        let kinds: [fn() -> Document; 5] = [
            Document::new,
            || Document::new_product("P".into()),
            || Document::new_drawing("D".into()),
            || Document::new_analysis("A".into()),
            || Document::new_design_loop("G".into()),
        ];
        for new in kinds {
            let plain = new();
            assert!(!plain.to_json().contains("\"units\""), "absent when none");
            for units in UnitSystem::ALL {
                let mut doc = new();
                doc.set_units(Some(units));
                assert!(doc.is_modified());
                let back = Document::read(&doc.to_json()).unwrap();
                assert_eq!(back.units(), Some(units));
                assert!(!back.is_modified());
            }
        }
    }
}
