// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a body is made of beside its material: the plies of its layup, bars inside
//! it, a coat on its faces (docs/design/composites.md, "Layers in a solid";
//! docs/design/directions.md, "Bars inside"). They load nothing, but stand among the
//! loads, for they are picked and switched off like them.

use super::stream_rows::{choice, count, number};
use super::{always, FacesNeeded, Line, LoadForm, RowsForm, Setting, Settings, Symbol, Takes};
use crate::analysis::{Load, Study, StudyKind};
use crate::units::Quantity as Q;

const NO_CASE: &str = "err_ana_no_made_of";
const BARS_ID: &str = "bars_inside";
/// mm.
const FAR: f64 = 1e6;

const fn made_of(
    id: &'static str,
    [base, command]: [&'static str; 2],
    faces: FacesNeeded,
    settings: &'static [Setting],
) -> LoadForm {
    LoadForm {
        id,
        base,
        command,
        faces,
        settings,
        idle_without: &[],
        symbol: Symbol::None,
        no_study: NO_CASE,
    }
}

/// The body is the plies of the layup it was made by.
pub static PLIES_IN_BODY: LoadForm = made_of(
    "plies_in_body",
    ["Plies in Body", "ana_plies_in_body"],
    FacesNeeded::Bodies,
    &[
        Setting {
            id: "draped",
            key: "f_ana_thin_draped",
            takes: Takes::Switch(true),
            when: always,
        },
        choice(
            "criterion",
            "f_ana_thin_criterion",
            &[
                "puck",
                "hashin",
                "tsai_wu",
                "tsai_hill",
                "stress",
                "strain",
                "larc03",
                "larc03_held",
            ],
            &[
                "ana_plies_puck",
                "ana_plies_hashin",
                "ana_plies_tsai_wu",
                "ana_plies_tsai_hill",
                "ana_plies_stress",
                "ana_plies_strain",
                "ana_plies_larc03",
                "ana_plies_larc03_held",
            ],
            0,
        ),
        number("warmer", "f_ana_thin_warmer", Q::Real, [0.0, -300.0, 300.0]),
    ],
);

fn has_copies(s: &Settings) -> bool {
    s.get("count") > 1.0
}

const fn step(id: &'static str, key: &'static str, usual: f64) -> Setting {
    Setting {
        when: has_copies,
        ..number(id, key, Q::Length, [usual, -FAR, FAR])
    }
}

/// Bars along a line of points, in a body that is meshed without them.
pub static BARS_INSIDE: LoadForm = made_of(
    BARS_ID,
    ["Reinforcing Bars", "ana_bars_inside"],
    FacesNeeded::Bodies,
    &[
        number(
            "diameter",
            "f_ana_bars_diameter",
            Q::Length,
            [10.0, 1e-3, 1e3],
        ),
        number("young", "f_ana_bars_young", Q::Pressure, [2e5, 1e-3, 1e7]),
        number(
            "strength",
            "f_ana_bars_strength",
            Q::Pressure,
            [0.0, 0.0, 1e6],
        ),
        count("count", "f_ana_bars_count", [1, 1, 500]),
        step("step_x", "f_ana_bars_step_x", 100.0),
        step("step_y", "f_ana_bars_step_y", 0.0),
        step("step_z", "f_ana_bars_step_z", 0.0),
    ],
);

/// A thin layer on faces that goes with the body.
pub static FACE_COAT: LoadForm = made_of(
    "face_coat",
    ["Coat", "ana_face_coat"],
    FacesNeeded::Some,
    &[
        number(
            "thickness",
            "f_ana_coat_thickness",
            Q::Length,
            [0.1, 1e-6, 1e3],
        ),
        number("young", "f_ana_coat_young", Q::Pressure, [2e5, 1e-3, 1e7]),
        number("poisson", "f_ana_coat_poisson", Q::Real, [0.3, 0.0, 0.49]),
    ],
);

fn from_above(rows: &[Vec<f64>]) -> Vec<Line> {
    vec![(String::new(), rows.iter().map(|r| [r[0], r[1]]).collect())]
}

/// The points of the first bar, x, y and z in mm.
pub(super) static ROWS: &[RowsForm] = &[RowsForm {
    of: BARS_ID,
    key: "f_ana_bars_points",
    columns: 3,
    when: always,
    holds: |_| true,
    rising: false,
    least: 2,
    axes: ["ana_toward_x", "ana_toward_y"],
    lines: from_above,
}];

impl Load {
    /// Does it say what a body is made of?
    pub fn is_of_body(&self) -> bool {
        let ids = [PLIES_IN_BODY.id, BARS_INSIDE.id, FACE_COAT.id];
        ids.iter().any(|id| self.is_form(id))
    }
}

impl Study {
    /// Are there bodies of plies in it? Their stress is not that of one stuff.
    pub fn has_plies(&self) -> bool {
        self.loads.iter().any(|l| l.what.is_form(PLIES_IN_BODY.id))
    }
}

/// Can the engine of `kind` do with `load`? `None`: it is another load.
pub(super) fn taken_by(kind: StudyKind, load: &Load) -> Option<bool> {
    let takes = matches!(kind, StudyKind::Static | StudyKind::Frequency { .. });
    load.is_of_body().then_some(takes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Filled;

    #[test]
    fn what_a_body_is_made_of_loads_nothing() {
        for form in [&PLIES_IN_BODY, &BARS_INSIDE, &FACE_COAT] {
            let load = Load::Form(Filled::usual(form));
            assert!(load.is_of_standing(), "{}", form.id);
            assert_eq!(taken_by(StudyKind::Static, &load), Some(true));
        }
        assert_eq!(taken_by(StudyKind::Static, &Load::Pressure(1.0)), None);
    }

    #[test]
    fn a_bar_needs_two_points() {
        let bars = Load::Form(Filled::usual(&BARS_INSIDE));
        let points = vec![vec![0.0, 0.0, 5.0], vec![90.0, 0.0, 5.0]];
        assert!(bars.takes_rows(&points) && !bars.takes_rows(&points[..1]));
    }
}
