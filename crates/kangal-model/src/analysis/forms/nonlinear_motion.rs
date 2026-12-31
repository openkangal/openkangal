// SPDX-License-Identifier: AGPL-3.0-or-later
//! Nonlinear Motion study: bodies that swing, snap through and yield, step by
//! step in time (docs/design/nonlinear-motion-case.md).

use super::{always, ChartForm, Moves, Setting, Settings, StudyForm, TableForm, Takes};
use super::{Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Family, Held, Kind, Shows};
use crate::analysis::{SensorKind, Shown};
use crate::units::Quantity as Q;
use kangal_matdata::{Extra, Needs, Property, StudyKind as Needing};

const ID: &str = "nonlinear_motion";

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

const fn choice(
    id: &'static str,
    key: &'static str,
    ids: &'static [&'static str],
    keys: &'static [&'static str],
) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Choice {
            ids,
            keys,
            usual: 0,
        },
        when: always,
    }
}

const fn switch(id: &'static str, key: &'static str) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Switch(true),
        when: always,
    }
}

const fn speed(id: &'static str, key: &'static str) -> Setting {
    number(id, key, Q::Velocity, [0.0, -1e8, 1e8])
}

const fn place(id: &'static str, key: &'static str) -> Setting {
    let own = number(id, key, Q::Length, [0.0, -1e6, 1e6]);
    Setting {
        when: at_a_point,
        ..own
    }
}

fn at_a_point(s: &Settings) -> bool {
    s.chosen("record") == "point"
}

/// All that the behaviour of its bodies comes from: what is left out here can change
/// without the solution being out of date.
fn read() -> Needs {
    let own = Needs::of(Needing::Plastic).with(Extra::YieldSafety);
    [
        Property::Rubber,
        Property::SpecialLaw,
        Property::BreakingByState,
    ]
    .into_iter()
    .fold(own, Needs::refine)
}

pub static NONLINEAR_MOTION: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Nonlinear Motion",
        family: Family::Structure,
        question: "map_ask_nonlinear_motion",
        command: "ana_case_nonlinear_motion",
        prompt: "prompt_ana_case_nonlinear_motion",
        // The mass holds a body that nothing else holds.
        held: Held::CanFloat,
        restraints: |r| !r.is_of_rotor() && !r.is_of_point() && !r.is_of_a_cut(),
        loads: Some(|l| l.is_of_structure()),
        has_values: |m| m.young_modulus > 0.0 && m.density > 0.0,
        needing: |_| Some(read()),
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "max_displacement")),
            SensorKind::Form(Watched::new(ID, "max_von_mises")),
            SensorKind::Form(Watched::new(ID, "plastic_strain")),
            SensorKind::Form(Watched::new(ID, "energy_off")),
            SensorKind::Mass,
        ],
        first_sensors: 2,
        reads_density: true,
        ..PLAIN
    },
    settings: &[
        number("length", "f_ana_motion_length", Q::Time, [0.01, 1e-7, 1e4]),
        choice(
            "start",
            "f_ana_motion_start",
            &["rest", "loaded"],
            &["ana_motion_from_rest", "ana_motion_from_loaded"],
        ),
        choice(
            "loads",
            "f_ana_motion_loads",
            &["stay", "off", "table"],
            &[
                "ana_motion_loads_stay",
                "ana_motion_loads_off",
                "ana_motion_loads_table",
            ],
        ),
        choice(
            "supports",
            "f_ana_motion_supports",
            &["stay", "table"],
            &["ana_motion_supports_stay", "ana_motion_supports_table"],
        ),
        speed("speed_x", "f_ana_motion_speed_x"),
        speed("speed_y", "f_ana_motion_speed_y"),
        speed("speed_z", "f_ana_motion_speed_z"),
        switch("large", "f_ana_motion_large"),
        switch("yields", "f_ana_motion_yields"),
        number("damping", "f_ana_motion_damping", Q::Real, [0.0, 0.0, 1e9]),
        // 0: a twentieth of the time.
        number("longest", "f_ana_motion_longest", Q::Time, [0.0, 0.0, 1e4]),
        // Thousandths of the way.
        number("error", "f_ana_motion_error", Q::Real, [1.0, 1e-3, 100.0]),
        number("calming", "f_ana_motion_calming", Q::Real, [5.0, 0.0, 33.0]),
        choice(
            "record",
            "f_ana_motion_record",
            &["farthest", "point"],
            &["ana_motion_farthest", "ana_motion_point"],
        ),
        place("at_x", "f_ana_motion_at_x"),
        place("at_y", "f_ana_motion_at_y"),
        place("at_z", "f_ana_motion_at_z"),
        Setting {
            id: "kept",
            key: "f_ana_motion_kept",
            takes: Takes::Count {
                usual: 40,
                least: 2,
                most: 400,
            },
            when: always,
        },
    ],
    list: None,
    joints: false,
    loads: &[],
    fields: &[],
    tables: &[TableForm {
        id: "moments",
        name: "f_ana_motion_moments",
        columns: &[
            ("ana_col_time", Q::Time),
            ("ana_col_motion_way", Q::Length),
            ("ana_col_motion_stress", Q::Pressure),
            ("ana_col_motion_plastic", Q::Real),
        ],
        of_steps: true,
    }],
    charts: &[
        ChartForm {
            id: "way",
            name: "f_ana_motion_way",
            x: ("ana_axis_time", Q::Time),
            y: ("ana_axis_motion_way", Q::Length),
            logarithmic: [false; 2],
        },
        ChartForm {
            id: "speed",
            name: "f_ana_motion_speeds",
            x: ("ana_axis_time", Q::Time),
            y: ("ana_axis_motion_speed", Q::Velocity),
            logarithmic: [false; 2],
        },
        ChartForm {
            id: "energy",
            name: "f_ana_motion_energy",
            x: ("ana_axis_time", Q::Time),
            y: ("ana_axis_motion_energy", Q::Energy),
            logarithmic: [false; 2],
        },
        // Only with closed rooms.
        ChartForm {
            id: "rooms",
            name: "f_ana_room_over_time",
            x: ("ana_axis_time", Q::Time),
            y: ("f_ana_closed_pressure", Q::Pressure),
            logarithmic: [false; 2],
        },
    ],
    moves: Moves::TrueSize,
    sized: true,
};

static GIVES: Gives = Gives {
    numbers: &[
        told(
            "max_displacement",
            "ana_max_displacement",
            "Largest Displacement",
            Q::Length,
        ),
        told(
            "max_von_mises",
            "ana_max_von_mises",
            "Largest von Mises",
            Q::Pressure,
        ),
        // Percent.
        told(
            "plastic_strain",
            "ana_motion_plastic",
            "Largest Plastic Strain",
            Q::Real,
        ),
        told(
            "max_speed",
            "ana_motion_fastest",
            "Largest Speed",
            Q::Velocity,
        ),
        // Percent of the energy given.
        told(
            "energy_off",
            "ana_motion_energy_off",
            "Energy Lost by the Steps",
            Q::Real,
        ),
        told("steps", "ana_motion_steps", "Steps", Q::Real),
    ],
    fields: &[
        Shown::Displacement,
        Shown::VonMises,
        Shown::PrincipalMax,
        Shown::PrincipalMin,
        Shown::PlasticStrain,
    ],
    step: Some(("ana_col_time", Q::Time)),
};
