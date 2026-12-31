// SPDX-License-Identifier: AGPL-3.0-or-later
//! Thin Layers study: what a stack of layers does with light of any colour
//! and angle. Numbers alone: no body.

use super::{choice, count, number, over, table};
use crate::analysis::forms::{
    always, Line, LoadForm, Moves, RowsForm, Setting, Settings, StudyForm, Symbol, Watched, PLAIN,
};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::{FacesNeeded, SensorKind};
use crate::units::Quantity as Q;

const ID: &str = "light_layers";
const DEGREE: f64 = std::f64::consts::PI / 180.0;

/// The layers, the one light meets first on top: a table of index, loss and
/// thickness.
pub static THIN_LAYERS: LoadForm = LoadForm {
    id: "thin_layers",
    base: "Stack of Layers",
    command: "ana_thin_layers",
    faces: FacesNeeded::None,
    settings: &[count("times", "f_ana_thin_times", [1, 1, 200])],
    idle_without: &[],
    symbol: Symbol::None,
    no_study: "err_ana_no_thin_layers",
};

/// Its index over the depth, nm.
fn profile(rows: &[Vec<f64>]) -> Vec<Line> {
    let mut points = Vec::new();
    let mut deep = 0.0;
    for r in rows {
        points.push([deep, r[0]]);
        deep += r[2];
        points.push([deep, r[0]]);
    }
    vec![(String::new(), points)]
}

pub(in crate::analysis::forms) static ROWS: &[RowsForm] = &[RowsForm {
    of: "thin_layers",
    key: "f_ana_thin_rows",
    columns: 3,
    when: always,
    holds: |r| r[0] > 0.0 && r[0] <= 10.0 && (0.0..=20.0).contains(&r[1]) && r[2] > 0.0,
    rising: false,
    least: 1,
    axes: ["ana_axis_thin_depth", "ana_axis_index"],
    lines: profile,
}];

fn is_plate(s: &Settings) -> bool {
    s.chosen("body") == "plate"
}

const SHARE: (&str, Q) = ("ana_axis_light_share", Q::Real);

pub static LIGHT_LAYERS: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Thin Layers",
        family: Family::Light,
        question: "map_ask_light_layers",
        command: "ana_case_light_layers",
        prompt: "prompt_ana_case_light_layers",
        basis: Basis::Numbers,
        loads: Some(|l| l.is_form(THIN_LAYERS.id)),
        has_values: |_| true,
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "reflected")),
            SensorKind::Form(Watched::new(ID, "passed")),
            SensorKind::Form(Watched::new(ID, "taken")),
        ],
        first_sensors: 2,
        ..PLAIN
    },
    settings: &[
        // nm.
        number("main", "f_ana_light_main", Q::Real, [550.0, 1.0, 1e7]),
        number(
            "angle",
            "f_ana_light_layers_angle",
            Q::Angle,
            [0.0, 0.0, 89.0 * DEGREE],
        ),
        number(
            "before",
            "f_ana_light_before_index",
            Q::Real,
            [1.0, 1.0, 10.0],
        ),
        number(
            "behind",
            "f_ana_light_behind_index",
            Q::Real,
            [1.52, 0.01, 10.0],
        ),
        number(
            "behind_loss",
            "f_ana_light_behind_loss",
            Q::Real,
            [0.0, 0.0, 20.0],
        ),
        choice(
            "body",
            "f_ana_light_layers_body",
            &["endless", "plate"],
            &["ana_light_endless", "ana_light_plate"],
        ),
        Setting {
            when: is_plate,
            ..number(
                "thick",
                "f_ana_light_plate_thick",
                Q::Length,
                [1.0, 0.01, 1e5],
            )
        },
        Setting {
            when: is_plate,
            ..choice(
                "rear",
                "f_ana_light_plate_rear",
                &["bare", "same"],
                &["ana_light_rear_bare", "ana_light_rear_same"],
            )
        },
        // nm, of the diagram.
        number(
            "short",
            "f_ana_light_chart_from",
            Q::Real,
            [400.0, 1.0, 1e7],
        ),
        number("long", "f_ana_light_chart_to", Q::Real, [800.0, 1.0, 1e7]),
    ],
    list: None,
    joints: false,
    loads: &[&THIN_LAYERS],
    fields: &[],
    tables: &[
        table(
            "swings",
            "f_ana_light_swings",
            &[
                ("ana_col_swing", Q::Real),
                // Percent.
                ("ana_col_light_back", Q::Real),
                ("ana_col_light_passed", Q::Real),
                ("ana_col_light_taken", Q::Real),
                ("ana_col_light_phase", Q::Angle),
            ],
        ),
        table(
            "layers",
            "f_ana_light_layer_table",
            &[
                ("ana_col_layer", Q::Real),
                ("ana_col_index", Q::Real),
                ("ana_col_index_loss", Q::Real),
                ("ana_col_thick_nm", Q::Real),
                ("ana_col_thick_waves", Q::Real),
                ("ana_col_taken_across", Q::Real),
                ("ana_col_taken_within", Q::Real),
            ],
        ),
    ],
    charts: &[
        over(
            "colours",
            "f_ana_light_over_colours",
            ("ana_axis_wave", Q::Real),
            SHARE,
        ),
        over(
            "angles",
            "f_ana_light_over_angles",
            ("ana_axis_light_angle", Q::Angle),
            SHARE,
        ),
    ],
    moves: Moves::Loaded,
    sized: false,
};

const GIVES: Gives = Gives {
    // Percent.
    numbers: &[
        told("reflected", "ana_light_reflected", "Light Back, %", Q::Real),
        told("passed", "ana_light_passed", "Light Through, %", Q::Real),
        told("taken", "ana_light_taken", "Light Kept, %", Q::Real),
        told(
            "least",
            "ana_light_least_back",
            "Least Light Back at, nm",
            Q::Real,
        ),
        told(
            "most",
            "ana_light_most_back",
            "Most Light Back at, nm",
            Q::Real,
        ),
    ],
    fields: &[],
    step: None,
};
