// SPDX-License-Identifier: AGPL-3.0-or-later
//! Light Guide study: which waves a fibre or a stack of layers carries along,
//! and how light swings in a rod whose index falls outwards. Numbers alone.

use super::{choice, number, over, table, THIN_LAYERS};
use crate::analysis::forms::{Moves, Setting, Settings, StudyForm, Watched, PLAIN};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Kind, Shows};
use crate::analysis::SensorKind;
use crate::units::Quantity as Q;

const ID: &str = "light_guide";

fn is_fibre(s: &Settings) -> bool {
    s.chosen("guide") == "fibre"
}

fn is_layers(s: &Settings) -> bool {
    s.chosen("guide") == "layers"
}

fn is_rod(s: &Settings) -> bool {
    s.chosen("guide") == "rod"
}

const fn fibre(id: &'static str, key: &'static str, range: [f64; 3]) -> Setting {
    Setting {
        when: is_fibre,
        ..number(id, key, Q::Real, range)
    }
}

const fn other(id: &'static str, key: &'static str, range: [f64; 3]) -> Setting {
    Setting {
        when: |s| is_fibre(s) && s.get("other_radius") > 0.0,
        ..number(id, key, Q::Real, range)
    }
}

const fn rod(id: &'static str, key: &'static str, quantity: Q, range: [f64; 3]) -> Setting {
    Setting {
        when: is_rod,
        ..number(id, key, quantity, range)
    }
}

pub static LIGHT_GUIDE: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Light Guide",
        family: Family::Light,
        question: "map_ask_light_guide",
        command: "ana_case_light_guide",
        prompt: "prompt_ana_case_light_guide",
        basis: Basis::Numbers,
        loads: Some(|l| l.is_form(THIN_LAYERS.id)),
        has_values: |_| true,
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "waves")),
            SensorKind::Form(Watched::new(ID, "index")),
            SensorKind::Form(Watched::new(ID, "width")),
            SensorKind::Form(Watched::new(ID, "takes_beam")),
            SensorKind::Form(Watched::new(ID, "focal")),
        ],
        first_sensors: 1,
        ..PLAIN
    },
    settings: &[
        choice(
            "guide",
            "f_ana_guide_kind",
            &["fibre", "layers", "rod"],
            &["ana_guide_fibre", "ana_guide_layers", "ana_guide_rod"],
        ),
        Setting {
            when: |s| !is_rod(s),
            // nm.
            ..number("main", "f_ana_light_main", Q::Real, [1550.0, 1.0, 1e7])
        },
        fibre("core", "f_ana_guide_core", [1.4504, 1.0, 10.0]),
        fibre("cladding", "f_ana_guide_cladding", [1.4447, 1.0, 10.0]),
        // µm.
        fibre("radius", "f_ana_guide_radius", [4.1, 0.01, 1e4]),
        // 0: no beam, no other fibre.
        fibre("beam", "f_ana_guide_beam", [0.0, 0.0, 1e4]),
        fibre("other_radius", "f_ana_guide_other_radius", [0.0, 0.0, 1e4]),
        other("other_core", "f_ana_guide_other_core", [1.4504, 1.0, 10.0]),
        other(
            "other_cladding",
            "f_ana_guide_other_cladding",
            [1.4447, 1.0, 10.0],
        ),
        Setting {
            when: is_layers,
            ..number("above", "f_ana_guide_above", Q::Real, [1.45, 1.0, 10.0])
        },
        Setting {
            when: is_layers,
            ..number("below", "f_ana_guide_below", Q::Real, [1.45, 1.0, 10.0])
        },
        rod("on_axis", "f_ana_rod_on_axis", Q::Real, [1.6, 1.01, 5.0]),
        // 1/mm.
        rod("falls", "f_ana_rod_falls", Q::Real, [0.1, 1e-6, 100.0]),
        rod("fourth", "f_ana_rod_fourth", Q::Real, [0.0, -100.0, 100.0]),
        rod(
            "rod_radius",
            "f_ana_rod_radius",
            Q::Length,
            [2.0, 1e-3, 1e3],
        ),
        rod("long", "f_ana_rod_long", Q::Length, [30.0, 1e-3, 1e5]),
        rod("beside", "f_ana_rod_beside", Q::Length, [0.5, 0.0, 1e3]),
        rod("lean", "f_ana_rod_lean", Q::Angle, [0.0, 0.0, 1.5]),
    ],
    list: None,
    joints: false,
    loads: &[&THIN_LAYERS],
    fields: &[],
    tables: &[table(
        "waves",
        "f_ana_guide_waves",
        &[
            ("ana_col_guided_wave", Q::Real),
            ("ana_col_felt_index", Q::Real),
            ("ana_col_guide_u", Q::Real),
        ],
    )],
    charts: &[
        over(
            "felt",
            "f_ana_guide_over_colours",
            ("ana_axis_wave", Q::Real),
            ("ana_axis_felt_index", Q::Real),
        ),
        over(
            "ways",
            "f_ana_rod_ways",
            ("ana_axis_rod_along", Q::Length),
            ("ana_axis_rod_across", Q::Length),
        ),
    ],
    moves: Moves::Loaded,
    sized: false,
};

const GIVES: Gives = Gives {
    numbers: &[
        told("waves", "ana_guide_count", "Waves Carried", Q::Real),
        told(
            "index",
            "ana_guide_index",
            "Index the First Wave Feels",
            Q::Real,
        ),
        told("v", "ana_guide_v", "V of the Fibre", Q::Real),
        told(
            "alone",
            "ana_guide_alone",
            "One Wave Alone Above, nm",
            Q::Real,
        ),
        // Percent.
        told(
            "in_core",
            "ana_guide_in_core",
            "Light in the Core, %",
            Q::Real,
        ),
        told(
            "width",
            "ana_guide_width",
            "Width of the First Wave, um",
            Q::Real,
        ),
        told(
            "takes_beam",
            "ana_guide_takes_beam",
            "Light of the Beam Taken In, %",
            Q::Real,
        ),
        told(
            "takes_other",
            "ana_guide_takes_other",
            "Light Taken by the Other Fibre, %",
            Q::Real,
        ),
        told(
            "crossing",
            "ana_guide_crossing",
            "Light Has Gone Over After",
            Q::Length,
        ),
        told(
            "focal",
            "ana_rod_focal",
            "Focal Length of the Rod",
            Q::Length,
        ),
        told(
            "behind",
            "ana_rod_behind",
            "Focus Behind the Rod",
            Q::Length,
        ),
        told("pitch", "ana_rod_pitch", "Length of One Swing", Q::Length),
        told(
            "aperture",
            "ana_rod_aperture",
            "Sine of the Steepest Light Kept",
            Q::Real,
        ),
        told(
            "leaves_at",
            "ana_rod_leaves_at",
            "Ray Beside the Axis at the End",
            Q::Length,
        ),
    ],
    fields: &[],
    step: None,
};
