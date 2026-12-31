// SPDX-License-Identifier: AGPL-3.0-or-later
//! Board Vibration study: how a circuit board swings when its frame shakes,
//! and how long the leads and the solder of its parts bear it
//! (docs/design/boards.md, "Vibration").

use super::{choice, count, number, BOARD_BODY, BOARD_PART};
use crate::analysis::forms::{
    FieldForm, FieldId, Moves, Setting, Settings, StudyForm, TableForm, Watched, PLAIN,
};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Held, Kind, Shows};
use crate::analysis::{Restraint, SensorKind, Shown, StudyKind};
use crate::units::Quantity as Q;

const ID: &str = "board_shaken";
/// Asked for since files were saved with this form.
const LATER: &[&str] = &["guide"];
/// Hz.
const HIGHEST: f64 = 1e5;

/// How far the board swings while it is shaken, mm.
pub static BOARD_BOW: FieldForm = FieldForm {
    id: "board_bow",
    name: "ana_field_board_bow",
    quantity: Q::Length,
    is_size: true,
    is_directed: false,
    small_is_bad: false,
};

fn is_random(s: &Settings) -> bool {
    s.chosen("shaking") == "random"
}

fn is_blow(s: &Settings) -> bool {
    s.chosen("shaking") == "shock"
}

fn goes_on(s: &Settings) -> bool {
    !is_blow(s)
}

pub static BOARD_SHAKEN: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Board Vibration",
        family: Family::Vibration,
        question: "map_ask_board_shaken",
        command: "ana_case_board_shaken",
        prompt: "prompt_ana_case_board_shaken",
        basis: Basis::Own,
        held: Held::Must,
        restraints: |r| matches!(r, Restraint::Clamp | Restraint::Directions { .. }),
        loads: Some(|l| l.is_form(BOARD_PART.id) || l.is_form(BOARD_BODY.id)),
        needs_load: Some((|l| l.is_form(BOARD_PART.id), "ana_missing_board_part")),
        has_values: |m| m.young_modulus > 0.0 && m.density > 0.0,
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "used")),
            SensorKind::Form(Watched::new(ID, "lowest")),
        ],
        first_sensors: 2,
        reads_density: true,
        settings: |kind| match kind {
            StudyKind::Form(f) => f.stamp_with_later(LATER),
            _ => String::new(),
        },
        ..PLAIN
    },
    settings: &[
        choice(
            "shaking",
            "f_ana_board_shaking",
            &["random", "sine", "shock"],
            &["ana_board_random", "ana_board_sine", "ana_board_shock"],
        ),
        // g²/Hz and g.
        Setting {
            when: is_random,
            ..number(
                "density",
                "f_ana_board_density",
                Q::Real,
                [0.04, 1e-12, 1e6],
            )
        },
        Setting {
            when: |s| !is_random(s),
            ..number("size", "f_ana_board_size", Q::Real, [2.0, 1e-9, 1e6])
        },
        Setting {
            when: is_blow,
            ..number(
                "lasts",
                "f_ana_board_lasts_for",
                Q::Time,
                [0.011, 1e-6, 100.0],
            )
        },
        Setting {
            when: goes_on,
            ..number(
                "from",
                "f_ana_board_from",
                Q::Frequency,
                [20.0, 1e-3, HIGHEST],
            )
        },
        Setting {
            when: is_random,
            ..number(
                "rises_to",
                "f_ana_board_rises",
                Q::Frequency,
                [80.0, 1e-3, HIGHEST],
            )
        },
        Setting {
            when: is_random,
            ..number(
                "falls_from",
                "f_ana_board_falls",
                Q::Frequency,
                [350.0, 1e-3, HIGHEST],
            )
        },
        Setting {
            when: goes_on,
            ..number(
                "to",
                "f_ana_board_to",
                Q::Frequency,
                [2000.0, 1e-3, HIGHEST],
            )
        },
        number("damping", "f_ana_board_damping", Q::Real, [0.05, 1e-4, 0.9]),
        Setting {
            when: goes_on,
            ..number("hours", "f_ana_board_hours", Q::Real, [4.0, 0.0, 1e9])
        },
        count("modes", "f_ana_board_modes", [8, 1, 40]),
        // N·mm for each radian and each mm of an edge.
        number("guide", "f_ana_board_guide", Q::Real, [0.0, 0.0, 1e9]),
    ],
    list: None,
    joints: false,
    // Its parts are those of the Circuit Board study.
    loads: &[&BOARD_PART, &BOARD_BODY],
    fields: &[&BOARD_BOW],
    tables: &[
        TableForm {
            id: "shaken",
            name: "f_ana_board_shaken_parts",
            columns: &[
                ("ana_col_board_part", Q::Real),
                ("ana_col_board_bow", Q::Length),
                ("ana_col_board_limit", Q::Length),
                ("ana_col_board_used", Q::Real),
                ("ana_col_board_often", Q::Frequency),
                ("ana_col_board_hours", Q::Real),
            ],
            of_steps: false,
        },
        TableForm {
            id: "struck",
            name: "f_ana_board_struck",
            columns: &[
                ("ana_col_board_part", Q::Real),
                ("ana_col_board_bow", Q::Length),
                ("ana_col_board_once", Q::Length),
                ("ana_col_board_used", Q::Real),
            ],
            of_steps: false,
        },
        TableForm {
            id: "motions",
            name: "f_ana_board_motions",
            columns: &[
                ("ana_col_board_motion", Q::Real),
                ("ana_col_board_frequency", Q::Frequency),
                ("ana_col_board_moved", Q::Real),
            ],
            of_steps: true,
        },
    ],
    charts: &[],
    moves: Moves::Swinging,
    sized: true,
};

static GIVES: Gives = Gives {
    numbers: &[
        told("used", "ana_board_most_used", "Bow over its Limit", Q::Real),
        told(
            "hours",
            "ana_board_first_hours",
            "Hours until a Part fails",
            Q::Real,
        ),
        told(
            "lowest",
            "ana_board_lowest",
            "Lowest Frequency",
            Q::Frequency,
        ),
        told("bow", "ana_board_bow", "Largest Swing", Q::Length),
        told("mass", "ana_mass", "Mass", Q::Mass),
    ],
    fields: &[Shown::Form(FieldId(&BOARD_BOW)), Shown::Displacement],
    step: Some(("ana_shape", Q::Frequency)),
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::forms::Filled;

    #[test]
    fn a_blow_asks_for_its_length_and_no_range() {
        let usual = Filled::usual(&BOARD_SHAKEN);
        let asked = |f: &Filled<StudyForm>, id: &str| f.settings.asked().any(|(s, _)| s.id == id);
        assert!(asked(&usual, "from") && !asked(&usual, "lasts"));
        let blow = usual.with("shaking", 2.0).unwrap();
        for id in ["size", "lasts", "damping", "modes", "guide"] {
            assert!(asked(&blow, id), "{id}");
        }
        for id in ["from", "to", "hours", "density"] {
            assert!(!asked(&blow, id), "{id}");
        }
        // What was computed before guides could be stiff stays up to date.
        let stamp = |f: Filled<StudyForm>| (BOARD_SHAKEN.kind.settings)(StudyKind::Form(f));
        assert!(!stamp(usual).contains("guide"));
        assert!(stamp(usual.with("guide", 50.0).unwrap()).contains("guide"));
    }
}
