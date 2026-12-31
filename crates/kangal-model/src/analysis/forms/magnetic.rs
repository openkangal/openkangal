// SPDX-License-Identifier: AGPL-3.0-or-later
//! Magnetic Field study: steady currents, magnets and iron, the field in them
//! and around them (docs/design/electro.md).

use super::circuit::{STEADY_CIRCUIT, STEADY_ID, TURNED};
use super::room::{self, choice, number};
use super::{always, FieldForm, FieldId, LoadForm, Moves, Setting, Settings, StudyForm, Symbol};
use super::{TableForm, Takes, Watched, PLAIN};
use crate::analysis::conditions::Load;
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::{FacesNeeded, SensorKind, Shown};
use crate::material::Material;
use crate::units::Quantity as Q;
use kangal_matdata::{Family as Of, Needs, StudyKind as Needing, ROOM_TEMPERATURE};

const ID: &str = "magnetic";
const COIL_ID: &str = "coil";
const IN_ID: &str = "current_in";
const OUT_ID: &str = "current_out";
const MAGNET_ID: &str = "magnet";
const STACK_ID: &str = "sheet_stack";
const OUTER_ID: &str = "outer_field";
const STRETCH_ID: &str = "iron_stretch";
const HELD_ID: &str = "stretch_held";
/// A.
const HIGHEST: f64 = 1e8;

fn is_wound(s: &Settings) -> bool {
    s.chosen("way") == "wound"
}

static COIL: LoadForm = LoadForm {
    id: COIL_ID,
    base: "Coil",
    command: "ana_coil",
    faces: FacesNeeded::Some,
    settings: &[
        number(
            "current",
            "f_ana_coil_current",
            Q::Current,
            [1.0, -HIGHEST, HIGHEST],
        ),
        number("turns", "f_ana_coil_turns", Q::Real, [100.0, 1.0, 1e6]),
        choice(
            "way",
            "f_ana_coil_way",
            &["wound", "solid"],
            &["ana_coil_wound", "ana_coil_solid"],
        ),
        Setting {
            when: is_wound,
            ..number("filled", "f_ana_coil_filled", Q::Real, [0.6, 0.01, 1.0])
        },
        TURNED,
    ],
    idle_without: &["current"],
    symbol: Symbol::Line,
    no_study: "err_ana_no_magnetic_case",
};

static CURRENT_IN: LoadForm = LoadForm {
    id: IN_ID,
    base: "Current In",
    command: "ana_current_in",
    faces: FacesNeeded::Some,
    settings: &[number(
        "current",
        "f_ana_current",
        Q::Current,
        [1.0, -HIGHEST, HIGHEST],
    )],
    idle_without: &["current"],
    symbol: Symbol::Into,
    no_study: "err_ana_no_magnetic_case",
};

static CURRENT_OUT: LoadForm = LoadForm {
    id: OUT_ID,
    base: "Current Out",
    command: "ana_current_out",
    faces: FacesNeeded::Some,
    settings: &[],
    idle_without: &[],
    symbol: Symbol::OutOf,
    no_study: "err_ana_no_magnetic_case",
};

pub(super) static MAGNET: LoadForm = LoadForm {
    id: MAGNET_ID,
    base: "Magnet",
    command: "ana_magnet",
    faces: FacesNeeded::Some,
    settings: &[
        choice(
            "way",
            "f_ana_magnet_way",
            &[
                "out_of_face",
                "x",
                "y",
                "z",
                "minus_x",
                "minus_y",
                "minus_z",
                "from_axis",
                "to_axis",
            ],
            &[
                "ana_magnet_out_of_face",
                "ana_magnet_x",
                "ana_magnet_y",
                "ana_magnet_z",
                "ana_magnet_minus_x",
                "ana_magnet_minus_y",
                "ana_magnet_minus_z",
                "ana_magnet_from_axis",
                "ana_magnet_to_axis",
            ],
        ),
        // 0: that of the material.
        number(
            "remanence",
            "f_ana_magnet_remanence",
            Q::FluxDensity,
            [0.0, 0.0, 3.0],
        ),
    ],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_magnetic_case",
};

pub(super) static STACK: LoadForm = LoadForm {
    id: STACK_ID,
    base: "Stack of Sheets",
    command: "ana_sheet_stack",
    faces: FacesNeeded::Some,
    settings: &[
        number("filled", "f_ana_stack_filled", Q::Real, [0.95, 0.01, 1.0]),
        choice(
            "grain",
            "f_ana_stack_grain",
            &["none", "x", "y", "z", "typed"],
            &[
                "ana_stack_no_grain",
                "ana_stack_grain_x",
                "ana_stack_grain_y",
                "ana_stack_grain_z",
                "ana_stack_grain_typed",
            ],
        ),
        along("grain_x", "f_ana_stack_along_x", 1.0),
        along("grain_y", "f_ana_stack_along_y", 0.0),
        along("grain_z", "f_ana_stack_along_z", 0.0),
    ],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_magnetic_case",
};

const fn along(id: &'static str, key: &'static str, usual: f64) -> Setting {
    Setting {
        when: |s| s.chosen("grain") == "typed",
        ..number(id, key, Q::Real, [usual, -1e6, 1e6])
    }
}

/// T.
const fn outer(id: &'static str, key: &'static str) -> Setting {
    number(id, key, Q::FluxDensity, [0.0, -20.0, 20.0])
}

static OUTER: LoadForm = LoadForm {
    id: OUTER_ID,
    base: "Field from Outside",
    command: "ana_outer_field",
    faces: FacesNeeded::None,
    settings: &[
        outer("x", "f_ana_outer_x"),
        outer("y", "f_ana_outer_y"),
        outer("z", "f_ana_outer_z"),
    ],
    idle_without: &["x", "y", "z"],
    symbol: Symbol::None,
    no_study: "err_ana_no_magnetic_case",
};

/// Iron that changes its shape in the field; the usual values are those of a
/// plain example, not of a steel.
static STRETCH: LoadForm = LoadForm {
    id: STRETCH_ID,
    base: "Iron Stretch",
    command: "ana_iron_stretch",
    faces: FacesNeeded::Some,
    settings: &[
        // Millionths of the length.
        number("most", "f_ana_stretch_most", Q::Real, [7.0, -1e4, 1e4]),
        number(
            "full",
            "f_ana_stretch_full",
            Q::FluxDensity,
            [1.5, 1e-3, 20.0],
        ),
    ],
    idle_without: &["most"],
    symbol: Symbol::Line,
    no_study: "err_ana_no_magnetic_case",
};

static HELD: LoadForm = LoadForm {
    id: HELD_ID,
    base: "Held against Stretch",
    command: "ana_stretch_held",
    faces: FacesNeeded::Some,
    settings: &[],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_magnetic_case",
};

fn was_before(s: &Settings) -> bool {
    s.is_on("before")
}

const fn directed(id: &'static str, name: &'static str, quantity: Q) -> FieldForm {
    FieldForm {
        id,
        name,
        quantity,
        is_size: true,
        is_directed: true,
        small_is_bad: false,
    }
}

static FLUX: FieldForm = directed("magnetic_flux", "ana_field_flux", Q::FluxDensity);
static FIELD: FieldForm = directed("magnetic_field", "ana_field_magnetic", Q::MagneticField);
static LEFT: FieldForm = FieldForm {
    id: "remanence_left",
    name: "ana_field_remanence_left",
    quantity: Q::Real,
    is_size: true,
    is_directed: false,
    small_is_bad: true,
};
static CURRENT: FieldForm = directed(
    "coil_current_density",
    "ana_field_current",
    Q::CurrentDensity,
);

/// A metal could be iron: it has to say how it answers. Everything else is
/// taken as empty space.
fn has_values(m: &Material) -> bool {
    let data = m.full_data();
    data.family != Of::Metal
        || data.magnetization_at(ROOM_TEMPERATURE).is_ok()
        || data.permeability_at(ROOM_TEMPERATURE).is_ok()
}

fn is_own(l: &Load) -> bool {
    let own = [
        COIL_ID, IN_ID, OUT_ID, MAGNET_ID, STACK_ID, OUTER_ID, STEADY_ID, STRETCH_ID, HELD_ID,
    ];
    own.iter().any(|id| l.is_form(id))
}

pub static MAGNETIC: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Magnetic Field",
        family: Family::Electric,
        question: "map_ask_magnetic",
        command: "ana_case_magnetic",
        prompt: "prompt_ana_case_magnetic",
        basis: Basis::Own,
        loads: Some(is_own),
        needs_load: Some((
            |l| {
                let all = [COIL_ID, IN_ID, MAGNET_ID, OUTER_ID];
                all.iter().any(|id| l.is_form(id))
            },
            "ana_missing_coil",
        )),
        has_values,
        needing: |_| Some(Needs::of(Needing::Magnetostatic)),
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "strongest")),
            SensorKind::Form(Watched::new(ID, "inductance")),
            SensorKind::Form(Watched::new(ID, "pull")),
            SensorKind::Form(Watched::new(ID, "loss")),
            SensorKind::Form(Watched::new(ID, "energy")),
            SensorKind::Form(Watched::new(ID, "coercivity_used")),
            SensorKind::Form(Watched::new(ID, "remanence_left")),
            SensorKind::Form(Watched::new(ID, "shielding")),
            SensorKind::Form(Watched::new(ID, "stretch")),
        ],
        first_sensors: 1,
        refines: true,
        ..PLAIN
    },
    settings: &[
        number(
            "permeability",
            "f_ana_room_permeability",
            Q::Real,
            [1.0, 1.0, 1e6],
        ),
        room::SIZE,
        room::CUT_X,
        room::CUT_Y,
        room::CUT_Z,
        room::flat(&["ana_flux_along", "ana_flux_across"]),
        room::outside(&["ana_field_open", "ana_room_shielded", "ana_room_iron"]),
        // Of the coercivity: a rule of ours for magnets with a square curve.
        number("knee", "f_ana_magnets_knee", Q::Real, [0.025, 1e-3, 0.5]),
        Setting {
            id: "before",
            key: "f_ana_magnets_before",
            takes: Takes::Switch(false),
            when: always,
        },
        Setting {
            when: was_before,
            ..number(
                "before_at",
                "f_ana_magnets_before_at",
                Q::Temperature,
                [373.15, 1.0, 2000.0],
            )
        },
        Setting {
            when: was_before,
            ..number(
                "before_times",
                "f_ana_magnets_before_times",
                Q::Real,
                [1.0, -1000.0, 1000.0],
            )
        },
    ],
    list: None,
    joints: false,
    loads: &[
        &COIL,
        &CURRENT_IN,
        &CURRENT_OUT,
        &MAGNET,
        &STACK,
        &OUTER,
        &STEADY_CIRCUIT,
        &STRETCH,
        &HELD,
    ],
    fields: &[&FLUX, &FIELD, &CURRENT, &LEFT],
    tables: &[
        TableForm {
            id: "windings",
            name: "f_ana_winding_table",
            columns: &[
                ("ana_col_winding", Q::Real),
                ("ana_col_current", Q::Current),
                ("ana_col_turns", Q::Real),
                ("ana_col_linkage", Q::MagneticFlux),
                ("ana_col_resistance", Q::Resistance),
                ("ana_col_loss", Q::Power),
            ],
            of_steps: false,
        },
        TableForm {
            id: "inductances",
            name: "f_ana_inductance_table",
            columns: &[
                ("ana_col_from", Q::Real),
                ("ana_col_to", Q::Real),
                ("ana_col_inductance", Q::Inductance),
                ("ana_col_coupling", Q::Real),
            ],
            of_steps: false,
        },
        TableForm {
            id: "magnetic_fields",
            name: "f_ana_flux_table",
            columns: &[
                ("ana_col_where", Q::Real),
                ("ana_col_flux", Q::FluxDensity),
                ("ana_col_field", Q::MagneticField),
                ("ana_col_against", Q::MagneticField),
                ("ana_col_coercivity_used", Q::Real),
            ],
            of_steps: false,
        },
        TableForm {
            id: "magnets",
            name: "f_ana_magnet_table",
            columns: &[
                ("ana_col_body", Q::Real),
                ("ana_col_left_mean", Q::Real),
                ("ana_col_left_lowest", Q::Real),
                ("ana_col_beyond_knee", Q::Real),
            ],
            of_steps: false,
        },
        TableForm {
            id: "stretched",
            name: "f_ana_stretch_table",
            columns: &[
                ("ana_col_body", Q::Real),
                ("ana_col_longer_x", Q::Length),
                ("ana_col_longer_y", Q::Length),
                ("ana_col_longer_z", Q::Length),
                ("ana_col_stretch_stress", Q::Pressure),
            ],
            of_steps: false,
        },
        TableForm {
            id: "forces",
            name: "f_ana_force_table",
            columns: &[
                ("ana_col_body", Q::Real),
                ("ana_col_force_x", Q::Force),
                ("ana_col_force_y", Q::Force),
                ("ana_col_force_z", Q::Force),
                ("ana_col_torque_x", Q::Moment),
                ("ana_col_torque_y", Q::Moment),
                ("ana_col_torque_z", Q::Moment),
            ],
            of_steps: false,
        },
    ],
    charts: &[],
    moves: Moves::Loaded,
    sized: true,
};

static GIVES: Gives = Gives {
    numbers: &[
        told(
            "strongest",
            "ana_magnetic_strongest",
            "Strongest Flux Density",
            Q::FluxDensity,
        ),
        told(
            "inductance",
            "ana_magnetic_inductance",
            "Inductance",
            Q::Inductance,
        ),
        told("pull", "ana_magnetic_pull", "Largest Pull", Q::Force),
        told(
            "loss",
            "ana_magnetic_loss",
            "Heat of the Currents",
            Q::Power,
        ),
        told(
            "energy",
            "ana_magnetic_energy",
            "Energy of the Field",
            Q::Energy,
        ),
        told(
            "coercivity_used",
            "ana_magnetic_coercivity_used",
            "Coercivity Used",
            Q::Real,
        ),
        told(
            "remanence_left",
            "ana_magnetic_remanence_left",
            "Remanence Left",
            Q::Real,
        ),
        told("shielding", "ana_magnetic_shielding", "Shielding", Q::Real),
        told(
            "stretch",
            "ana_magnetic_stretch",
            "Largest Way by Stretch",
            Q::Length,
        ),
    ],
    fields: &[
        Shown::Form(FieldId(&FLUX)),
        Shown::Form(FieldId(&FIELD)),
        Shown::Form(FieldId(&CURRENT)),
        Shown::Form(FieldId(&LEFT)),
        Shown::Displacement,
    ],
    step: None,
};

#[cfg(test)]
mod tests {
    use super::super::Filled;
    use super::*;
    use crate::material::builtin;

    #[test]
    fn a_metal_says_how_it_answers_a_field() {
        for name in [
            "Copper Cu-ETP",
            "Steel S235",
            "Electrical steel M270-35A",
            "Magnet NdFeB N42",
            "PTFE",
        ] {
            assert!(has_values(&builtin(name).unwrap()), "{name}");
        }
        assert!(!has_values(&builtin("Steel C45").unwrap()));
    }

    #[test]
    fn a_solid_ring_has_no_part_of_metal() {
        let usual = Filled::usual(&COIL);
        assert!(is_wound(&usual.settings));
        assert!(!is_wound(&usual.with("way", 1.0).unwrap().settings));
    }
}
