// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mould Filling study: a plastic pressed into the mould of a part through
//! its gates: when it is where, what it takes, where fronts meet and air is
//! caught (docs/design/moulding.md).

use super::{always, FieldForm, FieldId, LoadForm, Moves, Setting, StudyForm, Symbol};
use super::{Settings, TableForm, Takes, Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Family, Kind, Shows};
use crate::analysis::{FacesNeeded, SensorKind, Shown};
use crate::material::Material;
use crate::units::Quantity as Q;
use kangal_matdata::{Needs, Property};

const ID: &str = "moulding";
const GATE_ID: &str = "mould_gate";
const RUNNER_ID: &str = "mould_runner";
/// 0 °C in K.
const ZERO: f64 = 273.15;
/// mm; further out there is no part.
const FAR: f64 = 1e6;

pub(super) const fn number(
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

const fn coordinate(id: &'static str, key: &'static str) -> Setting {
    Setting {
        when: |s| s.chosen("at") == "point",
        ..number(id, key, Q::Length, [0.0, -FAR, FAR])
    }
}

pub(super) const MELT: Setting = number(
    "melt",
    "f_ana_mould_melt",
    Q::Temperature,
    [ZERO + 230.0, 1.0, 1000.0],
);
pub(super) const MOULD: Setting = number(
    "mould",
    "f_ana_mould_mould",
    Q::Temperature,
    [ZERO + 50.0, 1.0, 1000.0],
);
pub(super) const TIME: Setting = number("time", "f_ana_mould_time", Q::Time, [1.0, 1e-3, 1e4]);
pub(super) const MOST: Setting =
    number("most", "f_ana_mould_most", Q::Pressure, [150.0, 0.01, 1e4]);
pub(super) const FILM: Setting = number(
    "film",
    "f_ana_mould_film",
    Q::HeatTransfer,
    [5000.0, 0.0, 1e6],
);
pub(super) const OPENS: Setting = Setting {
    id: "opens",
    key: "f_ana_mould_opens",
    takes: Takes::Choice {
        ids: &["x", "y", "z"],
        keys: &["ana_mould_x", "ana_mould_y", "ana_mould_z"],
        usual: 2,
    },
    when: always,
};

/// Is it known how the melt of `m` flows?
pub(super) fn has_melt(m: &Material) -> bool {
    m.full_data().has(Property::MeltFlow)
}

fn is_packed(s: &Settings) -> bool {
    s.is_on("packs")
}

/// Asked for while the part is packed.
const fn packed(id: &'static str, key: &'static str, quantity: Q, within: [f64; 3]) -> Setting {
    Setting {
        when: is_packed,
        ..number(id, key, quantity, within)
    }
}

/// Where the melt comes in.
pub static MOULD_GATE: LoadForm = LoadForm {
    id: GATE_ID,
    base: "Injection Gate",
    command: "ana_mould_gate",
    faces: FacesNeeded::Some,
    settings: &[
        Setting {
            id: "at",
            key: "f_ana_gate_at",
            takes: Takes::Choice {
                ids: &["middle", "point", "whole"],
                keys: &["ana_gate_middle", "ana_gate_point", "ana_gate_whole"],
                usual: 0,
            },
            when: always,
        },
        coordinate("x", "f_ana_gate_x"),
        coordinate("y", "f_ana_gate_y"),
        coordinate("z", "f_ana_gate_z"),
        Setting {
            when: |s| s.chosen("at") != "whole",
            ..number("width", "f_ana_gate_width", Q::Length, [2.0, 0.01, 1e4])
        },
    ],
    idle_without: &[],
    symbol: Symbol::Into,
    no_study: "err_ana_no_moulding_case",
};

/// Bodies that lead the melt to the part and fall off afterwards.
static RUNNER: LoadForm = LoadForm {
    id: RUNNER_ID,
    base: "Runner",
    command: "ana_mould_runner",
    faces: FacesNeeded::Some,
    settings: &[Setting {
        id: "shape",
        key: "f_ana_runner_shape",
        takes: Takes::Choice {
            ids: &["round", "flat"],
            keys: &["ana_runner_round", "ana_runner_flat"],
            usual: 0,
        },
        when: always,
    }],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_moulding_case",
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

static ARRIVAL: FieldForm = field("mould_arrival", "ana_mould_arrival", Q::Time);
static PRESSURE: FieldForm = field("mould_pressure", "ana_mould_pressure", Q::Pressure);
/// The angle between the ways of two fronts that meet.
static MEETING: FieldForm = field("mould_meeting", "ana_mould_meeting", Q::Angle);
static FRONT: FieldForm = field("mould_front", "ana_mould_front", Q::Temperature);
static FROZEN: FieldForm = field("mould_frozen", "ana_mould_frozen", Q::Real);
/// By how much of its volume a place shrinks after it left the mould.
static SHRINKS: FieldForm = FieldForm {
    is_size: false,
    ..field("mould_shrinks", "ana_mould_shrinks", Q::Real)
};
static SINK: FieldForm = field("mould_sink", "ana_mould_sink", Q::Length);
static FIRM: FieldForm = field("mould_firm", "ana_mould_firm", Q::Time);
static WALL: FieldForm = field("mould_wall", "ana_mould_wall", Q::Length);

pub static MOULDING: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Mould Filling",
        family: Family::Flow,
        question: "map_ask_moulding",
        command: "ana_case_moulding",
        prompt: "prompt_ana_case_moulding",
        needs_load: Some((|l| l.is_form(GATE_ID), "ana_missing_mould_gate")),
        has_values: has_melt,
        needing: |kind| {
            let mut own = Needs::default().require(Property::MeltFlow);
            if kind.form().is_some_and(|f| is_packed(&f.settings)) {
                own.useful.insert(Property::MeltVolume);
            }
            Some(own)
        },
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "time")),
            SensorKind::Form(Watched::new(ID, "pressure")),
            SensorKind::Form(Watched::new(ID, "force")),
            SensorKind::Form(Watched::new(ID, "full")),
            SensorKind::Form(Watched::new(ID, "firm")),
            SensorKind::Form(Watched::new(ID, "smaller")),
            SensorKind::Form(Watched::new(ID, "warp")),
            SensorKind::Form(Watched::new(ID, "sink")),
        ],
        first_sensors: 3,
        ..PLAIN
    },
    settings: &[
        MELT,
        MOULD,
        TIME,
        MOST,
        number("switch", "f_ana_mould_switch", Q::Real, [0.98, 0.1, 1.0]),
        FILM,
        OPENS,
        Setting {
            id: "packs",
            key: "f_ana_mould_packs",
            takes: Takes::Switch(true),
            when: always,
        },
        packed("hold", "f_ana_mould_hold", Q::Pressure, [40.0, 0.0, 1e4]),
        packed("holds", "f_ana_mould_holds", Q::Time, [8.0, 0.01, 1e4]),
        packed(
            "ejects",
            "f_ana_mould_ejects",
            Q::Temperature,
            [ZERO + 80.0, 1.0, 1000.0],
        ),
        packed(
            "room",
            "f_ana_mould_room",
            Q::Temperature,
            [ZERO + 23.0, 1.0, 1000.0],
        ),
        Setting {
            id: "warps",
            key: "f_ana_mould_warps",
            takes: Takes::Switch(true),
            when: is_packed,
        },
        Setting {
            id: "pictures",
            key: "f_ana_mould_pictures",
            takes: Takes::Count {
                usual: 7,
                least: 0,
                most: 40,
            },
            when: always,
        },
    ],
    list: None,
    joints: false,
    loads: &[&MOULD_GATE, &RUNNER],
    fields: &[
        &ARRIVAL, &PRESSURE, &MEETING, &FRONT, &FROZEN, &WALL, &SHRINKS, &SINK, &FIRM,
    ],
    tables: &[
        TableForm {
            id: "states",
            name: "f_ana_mould_states",
            columns: &[
                ("ana_col_mould_at", Q::Time),
                ("ana_col_mould_full", Q::Real),
                ("ana_col_mould_pressure", Q::Pressure),
                ("ana_col_mould_force", Q::Force),
            ],
            of_steps: true,
        },
        TableForm {
            id: "air",
            name: "f_ana_mould_air",
            columns: &[
                ("ana_rep_name", Q::Real),
                ("ana_col_mould_x", Q::Length),
                ("ana_col_mould_y", Q::Length),
                ("ana_col_mould_z", Q::Length),
                ("ana_col_mould_at", Q::Time),
            ],
            of_steps: false,
        },
    ],
    charts: &[
        super::ChartForm {
            id: "pressure",
            name: "f_ana_mould_pressure_chart",
            x: ("ana_col_mould_at", Q::Time),
            y: ("ana_col_mould_pressure", Q::Pressure),
            logarithmic: [false; 2],
        },
        super::ChartForm {
            id: "force",
            name: "f_ana_mould_force_chart",
            x: ("ana_col_mould_at", Q::Time),
            y: ("ana_col_mould_force", Q::Force),
            logarithmic: [false; 2],
        },
    ],
    moves: Moves::Loaded,
    sized: true,
};

const GIVES: Gives = Gives {
    numbers: &[
        told("time", "ana_mould_time", "Filling Time", Q::Time),
        told("full", "ana_mould_full", "Filled Part", Q::Real),
        told(
            "pressure",
            "ana_mould_most_pressure",
            "Largest Pressure at the Gates",
            Q::Pressure,
        ),
        told("force", "ana_mould_force", "Clamping Force", Q::Force),
        told(
            "coldest",
            "ana_mould_coldest",
            "Coldest Front",
            Q::Temperature,
        ),
        told("caught", "ana_mould_caught", "Caught Air", Q::Real),
        told("firm", "ana_mould_cycle", "Time until Firm", Q::Time),
        told(
            "gate_frozen",
            "ana_mould_gate_frozen",
            "Gates Frozen",
            Q::Time,
        ),
        told("mass", "ana_mould_mass", "Moulded Mass", Q::Mass),
        told("smaller", "ana_mould_smaller", "Even Shrinkage", Q::Real),
        told("warp", "ana_mould_warp", "Largest Warping", Q::Length),
        told("sink", "ana_mould_deepest", "Deepest Sink Mark", Q::Length),
        told(
            "volume",
            "ana_mould_volume",
            "Volume of the Part",
            Q::Volume,
        ),
        told(
            "runners",
            "ana_mould_runners",
            "Volume of the Runners",
            Q::Volume,
        ),
        told("thinnest", "ana_mould_thinnest", "Thinnest Wall", Q::Length),
        told("thickest", "ana_mould_thickest", "Thickest Wall", Q::Length),
    ],
    fields: &[
        Shown::Form(FieldId(&ARRIVAL)),
        Shown::Form(FieldId(&PRESSURE)),
        Shown::Form(FieldId(&MEETING)),
        Shown::Form(FieldId(&FRONT)),
        Shown::Form(FieldId(&FROZEN)),
        Shown::Form(FieldId(&WALL)),
        Shown::Form(FieldId(&SHRINKS)),
        Shown::Form(FieldId(&SINK)),
        Shown::Form(FieldId(&FIRM)),
        Shown::Displacement,
    ],
    step: Some(("ana_col_mould_at", Q::Time)),
};
