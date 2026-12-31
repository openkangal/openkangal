// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows for the section of the blades: a known thickness, and how the angles run from the
//! front to the back (docs/design/bladed-wheel.md, "Known sections", "Shape from loading").

use super::rows::{choice, row, As, Row};
use super::BladedWheelCommand;
use crate::bladed_wheel::turbo::blade::{Load, Middle, Section};
use crate::bladed_wheel::turbo::{Fibres, WheelSpec};
use crate::command::{Field, FieldValue};

const SECTION: &str = "f_bw_section";
const MIDDLE: &str = "f_bw_middle";
/// In the order of `Section::ALL`.
const SECTIONS: &[&str] = &["bw_section_typed", "bw_section_four", "bw_section_65"];
const MIDDLES: &[&str] = &["bw_middle_angles", "bw_middle_even", "bw_middle_loaded"];
/// Rows of numbers a known section takes the place of.
const TYPED: [&str; 3] = ["f_bw_leading", "f_bw_thickest_at", "f_bw_nose"];
const TURNING: &str = "f_bw_loading";

type Loads = [Load; 2];

const LOADS: [Row<Loads>; 4] = [
    row("f_bw_load_hub_from", As::Number, |l| &mut l[0].full_from),
    row("f_bw_load_hub_to", As::Number, |l| &mut l[0].full_to),
    row("f_bw_load_tip_from", As::Number, |l| &mut l[1].full_from),
    row("f_bw_load_tip_to", As::Number, |l| &mut l[1].full_to),
];

/// Whether a row of the refinements does anything with this wheel.
pub(super) fn counts(spec: &WheelSpec, key: &str) -> bool {
    let by_angles = spec.middle == Middle::Angles || spec.fibres == Fibres::Radial;
    !(spec.section != Section::Typed && TYPED.contains(&key) || !by_angles && key == TURNING)
}

impl BladedWheelCommand {
    pub(super) fn section_rows(&self) -> Vec<Field> {
        let spec = &self.data.spec;
        let at = Section::ALL.iter().position(|s| *s == spec.section);
        let mut rows = vec![choice(SECTION, SECTIONS, at)];
        // Radial sections leave the angles no freedom.
        if spec.fibres == Fibres::Radial {
            return rows;
        }
        let at = match spec.middle {
            Middle::Angles => 0,
            Middle::EvenLoad => 1,
            Middle::Loaded { .. } => 2,
        };
        rows.push(choice(MIDDLE, MIDDLES, Some(at)));
        if let Middle::Loaded { hub, tip } = spec.middle {
            rows.extend(LOADS.iter().map(|r| r.field(&[hub, tip])));
        }
        rows
    }

    /// Takes one of these rows; false: not its own.
    pub(super) fn set_section(&mut self, key: &str, value: &FieldValue) -> bool {
        let spec = &mut self.data.spec;
        match (key, value) {
            (SECTION, FieldValue::Choice { selected, .. }) => {
                if let Some(s) = Section::ALL.get(*selected) {
                    spec.section = *s;
                }
            }
            (MIDDLE, FieldValue::Choice { selected, .. }) => {
                spec.middle = match (selected, spec.middle) {
                    (0, _) => Middle::Angles,
                    (1, _) => Middle::EvenLoad,
                    (_, loaded @ Middle::Loaded { .. }) => loaded,
                    _ => Middle::Loaded {
                        hub: Load::default(),
                        tip: Load::default(),
                    },
                };
            }
            _ => {
                let Middle::Loaded { hub, tip } = spec.middle else {
                    return false;
                };
                let Some(r) = LOADS.iter().find(|r| r.key == key) else {
                    return false;
                };
                let mut loads = [hub, tip];
                r.take(&mut loads, value.clone());
                let [hub, tip] = loads;
                spec.middle = Middle::Loaded { hub, tip };
            }
        }
        true
    }
}
