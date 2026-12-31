// SPDX-License-Identifier: AGPL-3.0-or-later
//! Wheel Response study: how far a part of equal sectors swings, and how high
//! its stress gets, when it turns past loads that stand around it: vanes,
//! struts, pads, teeth (docs/design/wheel-response.md).

use super::blade_stream::{BLADE_STREAM, WAVE_DAMPING};
use super::wheel::CUTS;
use super::{always, ChartForm, FieldForm, FieldId, LoadForm, Moves, Setting, StudyForm};
use super::{Symbol, TableForm, Takes, Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Family, Held, Kind, Shows};
use crate::analysis::{FacesNeeded, Load, Restraint, SensorKind, Shown};
use crate::units::Quantity as Q;
use kangal_matdata::{Needs, Property, StudyKind as Needing};

const ID: &str = "wheel_response";
const AROUND_ID: &str = "loads_around";
/// 1/min.
const FASTEST: f64 = 1e6;

const fn number(
    id: &'static str,
    key: &'static str,
    quantity: Q,
    [usual, least, most]: [f64; 3],
) -> Setting {
    let takes = Takes::Number {
        quantity,
        usual,
        least,
        most,
    };
    let when = always;
    Setting {
        id,
        key,
        takes,
        when,
    }
}

const fn count(id: &'static str, key: &'static str, [usual, least, most]: [u32; 3]) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Count { usual, least, most },
        when: always,
    }
}

/// Equal loads evenly around the wheel, at rest while it turns.
static AROUND: LoadForm = LoadForm {
    id: AROUND_ID,
    base: "Loads Around",
    command: "ana_loads_around",
    faces: FacesNeeded::Some,
    settings: &[
        count("count", "f_ana_wrs_count", [12, 1, 1000]),
        Setting {
            id: "acts",
            key: "f_ana_wrs_acts",
            takes: Takes::Choice {
                ids: &["into", "along", "around"],
                keys: &["ana_wrs_into", "ana_wrs_along", "ana_wrs_around"],
                usual: 0,
            },
            when: always,
        },
        number(
            "pressure",
            "f_ana_wrs_pressure",
            Q::Pressure,
            [0.001, 0.0, 1e6],
        ),
        count("harmonics", "f_ana_wrs_harmonics", [3, 1, 20]),
        Setting {
            when: |s| s.get("harmonics") > 1.0,
            ..number("kept", "f_ana_wrs_kept", Q::Real, [0.5, 0.0, 1.0])
        },
    ],
    idle_without: &["pressure"],
    symbol: Symbol::Into,
    no_study: "err_ana_no_wheel_response",
};

/// A sector that swings faster or slower alone than the others.
static UNEQUAL: LoadForm = LoadForm {
    id: "unequal_sector",
    base: "Unequal Sector",
    command: "ana_unequal_sector",
    faces: FacesNeeded::None,
    settings: &[
        count("sector", "f_ana_wrs_sector", [1, 1, 1000]),
        number("off", "f_ana_wrs_off", Q::Real, [1.0, -40.0, 40.0]),
    ],
    idle_without: &["off"],
    symbol: Symbol::None,
    no_study: "err_ana_no_wheel_response",
};

/// Does it come again and again as the wheel turns?
fn shakes(l: &Load) -> bool {
    let wakes = |l: &Load| matches!(l, Load::Form(f) if f.settings.count("vanes") > 0);
    l.is_form(AROUND_ID) || (l.is_form(BLADE_STREAM.id) && wakes(l))
}

/// How much of what the material endures without end is used.
pub(super) static USED: FieldForm = FieldForm {
    id: "endurance_used",
    name: "ana_wrs_used_field",
    quantity: Q::Real,
    is_size: true,
    is_directed: false,
    small_is_bad: false,
};

pub static WHEEL_RESPONSE: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Wheel Response",
        family: Family::Vibration,
        question: "map_ask_wheel_response",
        command: "ana_case_wheel_response",
        prompt: "prompt_ana_case_wheel_response",
        held: Held::Must,
        restraints: |r| {
            matches!(
                r,
                Restraint::Clamp | Restraint::SurfaceSlider | Restraint::Directions { .. }
            )
        },
        loads: Some(|l| matches!(l, Load::Pressure(_) | Load::Temperature(_))),
        needs_load: Some((shakes, "ana_missing_around")),
        has_values: |m| m.young_modulus > 0.0 && m.density > 0.0,
        needing: |_| {
            // What it endures without end, unless both are typed.
            let own = Needs::of(Needing::Frequency).refine(Property::TensileStrength);
            Some(own.refine(Property::SnCurve))
        },
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "stress")),
            SensorKind::Form(Watched::new(ID, "swing")),
            SensorKind::Form(Watched::new(ID, "safety")),
            SensorKind::Form(Watched::new(ID, "more")),
            SensorKind::Form(Watched::new(ID, "least_damping")),
            SensorKind::Mass,
        ],
        first_sensors: 2,
        reads_density: true,
        ..PLAIN
    },
    settings: &[
        count("sectors", "f_ana_wrs_sectors", [12, 3, 1000]),
        Setting {
            id: "axis",
            key: "f_ana_wrs_axis",
            takes: Takes::Choice {
                ids: &["x", "y", "z"],
                keys: &["ana_toward_x", "ana_toward_y", "ana_toward_z"],
                usual: 2,
            },
            when: always,
        },
        number(
            "slowest",
            "f_ana_wrs_slowest",
            Q::AngularVelocity,
            [0.0, 0.0, FASTEST],
        ),
        number(
            "fastest",
            "f_ana_wrs_fastest",
            Q::AngularVelocity,
            [10_000.0, 1.0, FASTEST],
        ),
        count("speeds", "f_ana_wrs_speeds", [4, 2, 12]),
        count("modes", "f_ana_wrs_modes", [4, 1, 20]),
        number("damping", "f_ana_wrs_damping", Q::Real, [0.2, 0.001, 50.0]),
        number("spread", "f_ana_wrs_spread", Q::Real, [0.0, 0.0, 10.0]),
        Setting {
            when: |s| s.get("spread") > 0.0,
            ..count("wheels", "f_ana_wrs_wheels", [20, 1, 500])
        },
        number("endures", "f_ana_wrs_endures", Q::Pressure, [0.0, 0.0, 1e5]),
        number("tensile", "f_ana_wrs_tensile", Q::Pressure, [0.0, 0.0, 1e5]),
        count("shown", "f_ana_wrs_shown", [6, 1, 50]),
    ],
    list: None,
    joints: false,
    loads: &[&AROUND, &UNEQUAL, &CUTS, &BLADE_STREAM, &WAVE_DAMPING],
    fields: &[&USED],
    tables: &[
        TableForm {
            id: "met",
            name: "f_ana_wrs_met",
            columns: &[
                ("ana_col_wrs_order", Q::Real),
                ("ana_col_wrs_waves", Q::Real),
                ("ana_col_wrs_runs", Q::Real),
                ("ana_col_wrs_number", Q::Real),
                ("ana_col_wrs_speed", Q::AngularVelocity),
                ("ana_col_wrs_frequency", Q::Frequency),
                ("ana_col_wrs_swing", Q::Length),
                ("ana_col_wrs_stress", Q::Pressure),
                ("ana_col_wrs_more", Q::Real),
                ("ana_col_wrs_safety", Q::Real),
            ],
            of_steps: true,
        },
        // Of every speed and motion the wave with the least damping.
        TableForm {
            id: "damped",
            name: "f_ana_wrs_damped",
            columns: &[
                ("ana_col_wrs_speed", Q::AngularVelocity),
                ("ana_col_wrs_number", Q::Real),
                ("ana_col_wrs_waves", Q::Real),
                ("ana_col_wrs_runs", Q::Real),
                ("ana_col_wrs_frequency", Q::Frequency),
                ("ana_col_wrs_damping", Q::Real),
                ("ana_col_wrs_mean_damping", Q::Real),
            ],
            of_steps: false,
        },
    ],
    charts: &[
        ChartForm {
            id: "met",
            name: "f_ana_wrs_met_chart",
            x: ("ana_axis_wrs_speed", Q::AngularVelocity),
            y: ("ana_col_wrs_frequency", Q::Frequency),
            logarithmic: [false; 2],
        },
        ChartForm {
            id: "endurance",
            name: "f_ana_wrs_goodman",
            x: ("ana_axis_wrs_mean", Q::Pressure),
            y: ("ana_col_wrs_stress", Q::Pressure),
            logarithmic: [false; 2],
        },
        ChartForm {
            id: "scatter",
            name: "f_ana_wrs_scatter",
            x: ("ana_col_wrs_more", Q::Real),
            y: ("ana_axis_wrs_share", Q::Real),
            logarithmic: [false; 2],
        },
        ChartForm {
            id: "damping",
            name: "f_ana_wrs_damping_chart",
            x: ("ana_axis_wrs_step", Q::Real),
            y: ("ana_col_wrs_damping", Q::Real),
            logarithmic: [false; 2],
        },
    ],
    moves: Moves::Swinging,
    sized: true,
};

const GIVES: Gives = Gives {
    numbers: &[
        told("stress", "ana_wrs_stress", "Swinging Stress", Q::Pressure),
        told("swing", "ana_wrs_swing", "Largest Swing", Q::Length),
        told(
            "speed",
            "ana_wrs_speed",
            "Speed of Largest Stress",
            Q::AngularVelocity,
        ),
        told(
            "standing",
            "ana_wrs_standing",
            "Standing Stress",
            Q::Pressure,
        ),
        told("safety", "ana_wrs_safety", "Endurance Safety", Q::Real),
        told("more", "ana_wrs_more", "Swing of Worst Sector", Q::Real),
        told("known_most", "ana_wrs_known_most", "Known Limit", Q::Real),
        // Percent of the critical one, over all waves and speeds.
        told(
            "least_damping",
            "ana_wrs_least_damping",
            "Least Damping",
            Q::Real,
        ),
    ],
    fields: &[
        Shown::VonMises,
        Shown::Displacement,
        Shown::Form(FieldId(&USED)),
    ],
    step: Some(("ana_mode", Q::Frequency)),
};
