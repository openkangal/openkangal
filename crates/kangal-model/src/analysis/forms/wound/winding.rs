// SPDX-License-Identifier: AGPL-3.0-or-later
//! Winding study: a layer wound over a cylinder and its ends by the free way.

use super::{asked, chart, length};
use crate::analysis::forms::room::{choice, number};
use crate::analysis::forms::{Moves, StudyForm, TableForm, Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::SensorKind;
use crate::units::Quantity as Q;

const ID: &str = "winding";

pub static WINDING: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Winding",
        family: Family::Structure,
        question: "map_ask_winding",
        command: "ana_case_winding",
        prompt: "prompt_ana_case_winding",
        basis: Basis::Numbers,
        has_values: |_| true,
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "angle")),
            SensorKind::Form(Watched::new(ID, "thickest")),
            SensorKind::Form(Watched::new(ID, "helical")),
            SensorKind::Form(Watched::new(ID, "hoop")),
        ],
        first_sensors: 2,
        ..PLAIN
    },
    settings: &[
        length("radius", "f_ana_winding_radius", 100.0, 1e-3),
        length("length", "f_ana_winding_length", 500.0, 0.0),
        choice(
            "ends",
            "f_ana_winding_ends",
            &["ball", "ellipse", "flat"],
            &[
                "ana_winding_ball",
                "ana_winding_ellipse",
                "ana_winding_flat",
            ],
        ),
        asked(length("high", "f_ana_winding_high", 60.0, 1e-3), |s| {
            s.chosen("ends") == "ellipse"
        }),
        length("opening", "f_ana_winding_opening", 20.0, 1e-3),
        // 0: both are alike.
        length("other", "f_ana_winding_other", 0.0, 0.0),
        length("band", "f_ana_winding_band", 10.0, 1e-3),
        length("layer", "f_ana_winding_layer", 1.0, 1e-6),
        // 0: no first size of a vessel.
        number(
            "pressure",
            "f_ana_winding_pressure",
            Q::Pressure,
            [0.0, 0.0, 1e4],
        ),
        asked(
            number(
                "strength",
                "f_ana_winding_strength",
                Q::Pressure,
                [1500.0, 1e-3, 1e5],
            ),
            |s| s.get("pressure") > 0.0,
        ),
    ],
    list: None,
    joints: false,
    loads: &[],
    fields: &[],
    tables: &[
        TableForm {
            id: "patterns",
            name: "f_ana_winding_patterns",
            columns: &[
                ("ana_col_winding_bands", Q::Real),
                ("ana_col_winding_steps", Q::Real),
                ("ana_col_winding_beside", Q::Real),
                ("ana_col_winding_more", Q::Real),
                ("ana_col_winding_overlap", Q::Real),
            ],
            of_steps: false,
        },
        TableForm {
            id: "by_radius",
            name: "f_ana_winding_by_radius",
            columns: &[
                ("ana_col_winding_radius", Q::Length),
                ("ana_col_winding_angle", Q::Real),
                ("ana_col_winding_thick", Q::Length),
            ],
            of_steps: false,
        },
    ],
    charts: &[
        chart(
            "thickness",
            "f_ana_winding_thickness_chart",
            ("ana_axis_winding_radius", Q::Length),
            ("ana_axis_winding_thick", Q::Length),
        ),
        chart(
            "angle",
            "f_ana_winding_angle_chart",
            ("ana_axis_winding_radius", Q::Length),
            ("ana_axis_winding_angle", Q::Real),
        ),
    ],
    moves: Moves::Loaded,
    sized: false,
};

static GIVES: Gives = Gives {
    numbers: &[
        told(
            "angle",
            "ana_winding_angle",
            "Angle on the Cylinder in Degrees",
            Q::Real,
        ),
        told(
            "thickest",
            "ana_winding_thickest",
            "Largest Thickness of the Layer",
            Q::Length,
        ),
        told("bands", "ana_winding_bands", "Bands", Q::Real),
        told(
            "helical",
            "ana_winding_helical",
            "Layers over the Ends, First Size",
            Q::Length,
        ),
        told(
            "hoop",
            "ana_winding_hoop",
            "Hoop Layers, First Size",
            Q::Length,
        ),
    ],
    fields: &[],
    step: None,
};
