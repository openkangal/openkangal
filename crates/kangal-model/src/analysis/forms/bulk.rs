// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bulk Flow study: grains that fall, slide, roll and pile up on parts that
//! stand still or move (docs/design/grains-and-free-surfaces.md).

use super::bulk_deep::{
    BOND, BREAKS, COARSER, HEAP, HEAT, HOLD, LATER, ROUNDS, TRUE_YOUNG, WARM_WALL_LOAD, WATER,
};
use super::particles::{count, number, GATE_LOAD, LONGEST, MOVING_LOAD, OUTLET_LOAD, START, STOP};
use super::{always, ChartForm, FieldForm, FieldId, LoadForm, Moves, Setting, StudyForm, Symbol};
use super::{TableForm, Takes, Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::{FacesNeeded, Load, SensorKind, Shown, StudyKind};
use crate::units::Quantity as Q;
use kangal_matdata::{Needs, Property};

const ID: &str = "bulk_flow";
/// The names of its own loads in files.
pub const GRAIN_INFLOW: &str = "grain_inflow";
pub const GRAIN_FILL: &str = "grain_fill";

const TIMES: Setting = number("times", "f_ana_grain_times", Q::Real, [1.0, 0.05, 20.0]);
const GROUP: Setting = Setting {
    id: "group",
    key: "f_ana_grain_group",
    takes: Takes::Choice {
        ids: &["first", "second"],
        keys: &["ana_grain_first", "ana_grain_second"],
        usual: 0,
    },
    when: always,
};

static INFLOW: LoadForm = LoadForm {
    id: GRAIN_INFLOW,
    base: "Grain Inflow",
    command: "ana_grain_inflow",
    faces: FacesNeeded::Some,
    settings: &[
        number("rate", "f_ana_grain_rate", Q::Real, [1.0, 0.0, 1e5]),
        number(
            "speed",
            "f_ana_grain_speed",
            Q::Velocity,
            [500.0, 1e-3, 1e5],
        ),
        START,
        STOP,
        TIMES,
        GROUP,
    ],
    idle_without: &["rate"],
    symbol: Symbol::OutOf,
    no_study: "err_ana_no_bulk_case",
};

static FILL: LoadForm = LoadForm {
    id: GRAIN_FILL,
    base: "Grain Fill",
    command: "ana_grain_fill",
    faces: FacesNeeded::Some,
    settings: &[
        Setting {
            id: "given",
            key: "f_ana_grain_given",
            takes: Takes::Choice {
                ids: &["height", "mass"],
                keys: &["ana_grain_by_height", "ana_grain_by_mass"],
                usual: 0,
            },
            when: always,
        },
        Setting {
            when: |s| s.get("given") == 0.0,
            ..number("height", "f_ana_fill_height", Q::Real, [50.0, 0.1, 100.0])
        },
        Setting {
            when: |s| s.get("given") == 1.0,
            ..number("mass", "f_ana_grain_mass", Q::Mass, [1.0, 1e-9, 1e6])
        },
        TIMES,
        GROUP,
    ],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_bulk_case",
};

const fn field(id: &'static str, name: &'static str, quantity: Q) -> FieldForm {
    FieldForm {
        id,
        name,
        quantity,
        is_size: true,
        is_directed: false,
        small_is_bad: false,
    }
}

/// On the grains; the walls have none.
pub static GRAIN_SPEED: FieldForm = field("grain_speed", "ana_grain_speed", Q::Velocity);
pub static GRAIN_FORCE: FieldForm = field("grain_force", "ana_grain_force", Q::Force);
pub static GRAIN_WARMTH: FieldForm = field("grain_warmth", "ana_grain_warmth", Q::Temperature);
pub static GRAIN_GROUP: FieldForm = field("grain_group", "ana_grain_group", Q::Real);
/// On the walls; the grains have none. The push by area, with its direction.
pub static BULK_PUSH: FieldForm = FieldForm {
    is_directed: true,
    ..field("bulk_push", "ana_bulk_push", Q::Pressure)
};
pub static BULK_HARDEST: FieldForm = FieldForm {
    is_directed: true,
    ..field("bulk_hardest", "ana_bulk_hardest", Q::Pressure)
};
pub static WEAR_DEPTH: FieldForm = field("wear_depth", "ana_wear_depth", Q::Length);

fn brings_grains(l: &Load) -> bool {
    l.is_form(GRAIN_INFLOW) || l.is_form(GRAIN_FILL)
}

pub static BULK_FLOW: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Bulk Flow",
        family: Family::Flow,
        question: "map_ask_bulk_flow",
        command: "ana_case_bulk_flow",
        prompt: "prompt_ana_case_bulk_flow",
        basis: Basis::Own,
        loads: Some(|l| matches!(l, Load::Acceleration(_))),
        needs_load: Some((brings_grains, "ana_missing_grains")),
        has_values: |m| m.young_modulus > 0.0 && m.density > 0.0,
        needing: |_| Some(Needs::reading(&[Property::Density, Property::Conductivity])),
        gives: &GIVES,
        shows: Shows::Form(ID),
        over_time: true,
        sensors: &[
            SensorKind::Form(Watched::new(ID, "flow")),
            SensorKind::Form(Watched::new(ID, "hardest_push")),
            SensorKind::Form(Watched::new(ID, "mixing")),
            SensorKind::Form(Watched::new(ID, "wear")),
        ],
        first_sensors: 2,
        settings: |kind| match kind {
            StudyKind::Form(f) => f.stamp_with_later(LATER),
            _ => String::new(),
        },
        ..PLAIN
    },
    settings: &[
        Setting {
            id: "shape",
            key: "f_ana_grain_shape",
            takes: Takes::Choice {
                ids: &["ball", "rod", "block", "stone", "fibre", "box"],
                keys: &[
                    "ana_grain_ball",
                    "ana_grain_rod",
                    "ana_grain_block",
                    "ana_grain_stone",
                    "ana_grain_fibre",
                    "ana_grain_box",
                ],
                usual: 0,
            },
            when: always,
        },
        number("size", "f_ana_grain_size", Q::Length, [10.0, 1e-3, 1e4]),
        Setting {
            when: |s| [1.0, 4.0, 5.0].contains(&s.get("shape")),
            ..number("length", "f_ana_grain_length", Q::Length, [20.0, 1e-3, 1e5])
        },
        number("spread", "f_ana_grain_spread", Q::Real, [10.0, 0.0, 80.0]),
        number(
            "density",
            "f_ana_bulk_density",
            Q::Density,
            [1500.0, 1.0, 25_000.0],
        ),
        number("young", "f_ana_grain_young", Q::Pressure, [10.0, 1e-3, 1e6]),
        number("poisson", "f_ana_grain_poisson", Q::Real, [0.25, 0.0, 0.49]),
        number("bounce", "f_ana_grain_bounce", Q::Real, [0.5, 0.01, 1.0]),
        number("friction", "f_ana_grain_friction", Q::Real, [0.5, 0.0, 5.0]),
        number(
            "wall_friction",
            "f_ana_grain_wall_friction",
            Q::Real,
            [0.4, 0.0, 5.0],
        ),
        number("rolling", "f_ana_grain_rolling", Q::Real, [0.05, 0.0, 2.0]),
        number("sticky", "f_ana_grain_sticky", Q::Real, [0.0, 0.0, 1000.0]),
        HOLD,
        WATER[0],
        WATER[1],
        WATER[2],
        WATER[3],
        TRUE_YOUNG,
        COARSER,
        BOND[0],
        BOND[1],
        number(
            "time",
            "f_ana_particles_time",
            Q::Time,
            [5.0, 1e-6, LONGEST],
        ),
        number(
            "measured",
            "f_ana_particles_measured",
            Q::Time,
            [1.0, 0.0, LONGEST],
        ),
        count("pictures", "f_ana_particles_pictures", [60, 2, 1000]),
        number("tile", "f_ana_particles_tile", Q::Length, [0.0, 0.0, 1e4]),
        number("wear_rate", "f_ana_wear_rate", Q::Real, [0.0, 0.0, 1.0]),
        Setting {
            when: |s| s.get("wear_rate") > 0.0,
            ..number("hours", "f_ana_wear_hours", Q::Real, [1000.0, 0.0, 1e6])
        },
        ROUNDS,
        count("most", "f_ana_grain_most", [200_000, 1, 5_000_000]),
        HEAT[0],
        HEAT[1],
        HEAT[2],
        HEAT[3],
        HEAT[4],
        HEAT[5],
        HEAT[6],
        HEAT[7],
        HEAT[8],
        BREAKS[0],
        BREAKS[1],
        BREAKS[2],
        BREAKS[3],
        BREAKS[4],
        BREAKS[5],
        BREAKS[6],
        BREAKS[7],
        HEAP,
    ],
    list: None,
    joints: false,
    loads: &[
        &INFLOW,
        &FILL,
        &OUTLET_LOAD,
        &MOVING_LOAD,
        &GATE_LOAD,
        &WARM_WALL_LOAD,
    ],
    fields: &[
        &GRAIN_SPEED,
        &GRAIN_FORCE,
        &GRAIN_GROUP,
        &GRAIN_WARMTH,
        &BULK_PUSH,
        &BULK_HARDEST,
        &WEAR_DEPTH,
    ],
    tables: &[
        TableForm {
            id: "parts",
            name: "f_ana_particles_parts",
            columns: &[
                ("ana_rep_name", Q::Real),
                ("ana_col_push_x", Q::Force),
                ("ana_col_push_y", Q::Force),
                ("ana_col_push_z", Q::Force),
                ("ana_col_push_most", Q::Pressure),
                ("ana_col_drive_torque", Q::Moment),
                ("ana_col_worn", Q::Length),
            ],
            of_steps: false,
        },
        TableForm {
            id: "blows",
            name: "f_ana_grain_blows",
            columns: &[
                ("ana_rep_name", Q::Real),
                ("ana_col_blows", Q::Real),
                ("ana_col_blow_energy", Q::Real),
                ("ana_col_blow_hardest", Q::Real),
                ("ana_col_blow_square", Q::Real),
                ("ana_col_blow_along", Q::Real),
            ],
            of_steps: false,
        },
        TableForm {
            id: "pieces",
            name: "f_ana_grain_pieces",
            columns: &[
                ("ana_col_piece_size", Q::Length),
                ("ana_col_piece_finer", Q::Real),
            ],
            of_steps: false,
        },
        TableForm {
            id: "pairs",
            name: "f_ana_grain_pairs",
            columns: &[
                ("ana_col_pair_friction", Q::Real),
                ("ana_col_pair_rolling", Q::Real),
            ],
            of_steps: false,
        },
    ],
    charts: &[
        ChartForm {
            id: "mass",
            name: "f_ana_grain_mass_chart",
            x: ("ana_axis_particles_time", Q::Time),
            y: ("ana_axis_mass", Q::Mass),
            logarithmic: [false, false],
        },
        ChartForm {
            id: "force",
            name: "f_ana_particles_force_chart",
            x: ("ana_axis_particles_time", Q::Time),
            y: ("ana_axis_push", Q::Force),
            logarithmic: [false, false],
        },
        ChartForm {
            id: "mixing",
            name: "f_ana_mixing_chart",
            x: ("ana_axis_particles_time", Q::Time),
            y: ("ana_axis_mixing", Q::Real),
            logarithmic: [false, false],
        },
        ChartForm {
            id: "blows",
            name: "f_ana_grain_blows_chart",
            x: ("ana_axis_blow_energy", Q::Real),
            y: ("ana_axis_blows", Q::Real),
            logarithmic: [true, true],
        },
        ChartForm {
            id: "warmth",
            name: "f_ana_grain_warmth_chart",
            x: ("ana_axis_particles_time", Q::Time),
            y: ("ana_axis_grain_warmth", Q::Temperature),
            logarithmic: [false, false],
        },
        ChartForm {
            id: "swings",
            name: "f_ana_swings_chart",
            x: ("ana_axis_particles_time", Q::Time),
            y: ("ana_axis_swung", Q::Real),
            logarithmic: [false, false],
        },
    ],
    moves: Moves::TrueSize,
    sized: false,
};

static GIVES: Gives = Gives {
    numbers: &[
        told("flow", "ana_grain_flow", "Mass Flow", Q::Real),
        told("inside", "ana_grain_inside", "Mass Inside", Q::Mass),
        told("mean_push", "ana_bulk_push", "Push on Walls", Q::Pressure),
        told(
            "hardest_push",
            "ana_bulk_hardest",
            "Hardest Push",
            Q::Pressure,
        ),
        told("torque", "ana_drive_torque", "Driving Torque", Q::Moment),
        told("mixing", "ana_grain_mixing", "Mixing", Q::Real),
        told("wear", "ana_wear_depth", "Depth Worn", Q::Length),
        told("overlap", "ana_grain_overlap", "Overlap", Q::Real),
        told("blow_power", "ana_blow_power", "Power Lost", Q::Real),
        told("work_off", "ana_work_off", "Work Not Found", Q::Real),
        told(
            "warmth",
            "ana_grain_warmth_end",
            "Mean Temperature",
            Q::Temperature,
        ),
        told("broken", "ana_grain_broken", "Share Broken", Q::Real),
        told("snapped", "ana_grain_snapped", "Bonds Snapped", Q::Real),
    ],
    fields: &[
        Shown::Form(FieldId(&GRAIN_SPEED)),
        Shown::Form(FieldId(&GRAIN_FORCE)),
        Shown::Form(FieldId(&GRAIN_GROUP)),
        Shown::Form(FieldId(&GRAIN_WARMTH)),
        Shown::Form(FieldId(&BULK_PUSH)),
        Shown::Form(FieldId(&BULK_HARDEST)),
        Shown::Form(FieldId(&WEAR_DEPTH)),
    ],
    step: Some(("ana_axis_particles_time", Q::Time)),
};
