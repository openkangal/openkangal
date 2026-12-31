// SPDX-License-Identifier: AGPL-3.0-or-later
//! What stands on the shaft of a Rotor Dynamics study that twists instead of
//! bending: machines behind couplings and gears, and torques that swing
//! (docs/design/shaft-line-twisting.md). The study has code of its own.

use super::{always, Line, LoadForm, RowsForm, Setting, Symbol, Takes};
use crate::analysis::{FacesNeeded, Load, StudyKind};
use crate::units::Quantity as Q;

const MACHINE: &str = "coupled_machine";

const fn number(
    id: &'static str,
    key: &'static str,
    quantity: Q,
    [usual, least, most]: [f64; 3],
) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Number {
            quantity,
            usual,
            least,
            most,
        },
        when: always,
    }
}

/// N·m to each side of the mean, how often it comes in a turn of the shaft,
/// and how far it is behind others.
const fn torque(usual: f64) -> [Setting; 3] {
    [
        number("torque", "f_ana_line_torque", Q::Moment, [usual, 0.0, 1e12]),
        number("order", "f_ana_line_order", Q::Real, [1.0, 1e-3, 1e3]),
        number("angle", "f_ana_line_angle", Q::Angle, [0.0, -7.0, 7.0]),
    ]
}

/// Discs one after the other behind a coupling or a gear; its table says
/// what they are. A torque it has acts on the last of them.
pub static COUPLED_MACHINE: LoadForm = LoadForm {
    id: MACHINE,
    base: "Coupled Machine",
    command: "ana_coupled_machine",
    faces: FacesNeeded::Some,
    settings: &torque(0.0),
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_twisting",
};

/// A torque on the shaft itself.
pub static SWINGING_TORQUE: LoadForm = LoadForm {
    id: "swinging_torque",
    base: "Swinging Torque",
    command: "ana_swinging_torque",
    faces: FacesNeeded::Some,
    settings: &torque(1.0),
    idle_without: &["torque"],
    symbol: Symbol::Line,
    no_study: "err_ana_no_twisting",
};

/// The discs of a machine from the shaft on: kg·m², N·m/rad and N·m·s/rad
/// of what leads to it, turns for one of the shaft. A disc without inertia
/// can only stand where it is fixed to the one before.
fn holds(r: &[f64]) -> bool {
    let [inertia, stiffness, damping, ratio] = [r[0], r[1], r[2], r[3]];
    let sound = inertia >= 0.0 && stiffness >= 0.0 && damping >= 0.0 && ratio > 0.0;
    sound && (inertia > 0.0 || stiffness == 0.0)
}

/// The inertias one after the other.
fn inertias(rows: &[Vec<f64>]) -> Vec<Line> {
    let points = (rows.iter().enumerate()).map(|(i, r)| [(i + 1) as f64, r[0]]);
    vec![(String::new(), points.collect())]
}

pub(super) static ROWS: &[RowsForm] = &[RowsForm {
    of: MACHINE,
    key: "f_ana_line_discs",
    columns: 4,
    when: |_| true,
    holds,
    rising: false,
    least: 1,
    axes: ["ana_axis_line_disc", "ana_axis_line_inertia"],
    lines: inertias,
}];

/// Can `load`, when it is one of this file, stand in a study of `kind`?
pub(super) fn taken_by(kind: StudyKind, load: &Load) -> Option<bool> {
    let own = load.is_form(COUPLED_MACHINE.id) || load.is_form(SWINGING_TORQUE.id);
    own.then_some(matches!(kind, StudyKind::Rotor(s) if s.twisting))
}

#[cfg(test)]
mod tests {
    use super::super::Filled;
    use super::*;
    use crate::analysis::Speeds;

    #[test]
    fn a_machine_stands_only_where_the_shaft_twists() {
        let bends = StudyKind::Rotor(Speeds::USUAL);
        let twists = StudyKind::Rotor(Speeds {
            twisting: true,
            ..Speeds::USUAL
        });
        for form in [&COUPLED_MACHINE, &SWINGING_TORQUE] {
            let load = Load::Form(Filled::usual(form));
            assert_eq!(taken_by(twists, &load), Some(true));
            assert_eq!(taken_by(bends, &load), Some(false));
            assert_eq!(taken_by(StudyKind::Static, &load), Some(false));
        }
        assert_eq!(taken_by(twists, &Load::Pressure(1.0)), None);
        assert!(twists.has_loads() && !bends.has_loads());
    }

    #[test]
    fn a_gear_without_a_ratio_is_no_row() {
        let machine = Load::Form(Filled::usual(&COUPLED_MACHINE));
        let takes = |r: [f64; 4]| machine.rows_form().unwrap().takes(&[r.to_vec()]);
        assert!(takes([0.2, 5e4, 1.0, 1.0]) && takes([0.0, 0.0, 0.0, 3.5]));
        assert!(!takes([0.2, 5e4, 1.0, 0.0]) && !takes([0.2, 5e4, 1.0, -2.0]));
        assert!(!takes([0.0, 5e4, 0.0, 1.0]));
    }
}
