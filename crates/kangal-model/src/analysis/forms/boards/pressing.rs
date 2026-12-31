// SPDX-License-Identifier: AGPL-3.0-or-later
//! Board Bending study: how a circuit board bends under needles, plugs and
//! fingers, and how much that strains it at the corners of its parts
//! (docs/design/boards.md, "Bending").

use super::{number, BOARD_BODY, BOARD_PART};
use crate::analysis::forms::{
    FieldForm, FieldId, LoadForm, Moves, StudyForm, Symbol, TableForm, Watched, PLAIN,
};
use crate::analysis::gives::{told, Gives};
use crate::analysis::kinds::{Basis, Family, Held, Kind, Shows};
use crate::analysis::{FacesNeeded, Restraint, SensorKind, Shown};
use crate::units::Quantity as Q;

const ID: &str = "board_pressed";

/// How far the board is bent off its plane, mm.
pub static BOARD_SAG: FieldForm = FieldForm {
    id: "board_sag",
    name: "ana_field_board_sag",
    quantity: Q::Length,
    is_size: true,
    is_directed: false,
    small_is_bad: false,
};
/// The strain of its skin, 1e-6.
pub static BOARD_SKIN: FieldForm = FieldForm {
    id: "board_skin",
    name: "ana_field_board_skin",
    quantity: Q::Real,
    is_size: true,
    is_directed: false,
    small_is_bad: false,
};

/// A force on a small patch.
pub static BOARD_NEEDLE: LoadForm = LoadForm {
    id: "board_needle",
    base: "Board Force",
    command: "ana_board_needle",
    faces: FacesNeeded::None,
    settings: &[
        number("x", "f_ana_board_needle_x", Q::Length, [0.0, -1e5, 1e5]),
        number("y", "f_ana_board_needle_y", Q::Length, [0.0, -1e5, 1e5]),
        number(
            "force",
            "f_ana_board_needle_force",
            Q::Force,
            [2.0, -1e6, 1e6],
        ),
        number(
            "patch",
            "f_ana_board_needle_patch",
            Q::Length,
            [1.0, 1e-2, 1e3],
        ),
    ],
    idle_without: &["force"],
    symbol: Symbol::None,
    no_study: "err_ana_no_board_pressed",
};

pub static BOARD_PRESSED: StudyForm = StudyForm {
    id: ID,
    kind: Kind {
        base: "Board Bending",
        family: Family::Structure,
        question: "map_ask_board_pressed",
        command: "ana_case_board_pressed",
        prompt: "prompt_ana_case_board_pressed",
        basis: Basis::Own,
        held: Held::Must,
        restraints: |r| matches!(r, Restraint::Clamp | Restraint::Directions { .. }),
        loads: Some(|l| {
            let own = [&BOARD_PART, &BOARD_BODY, &BOARD_NEEDLE];
            own.iter().any(|f| l.is_form(f.id))
        }),
        needs_load: Some((|l| l.is_form(BOARD_NEEDLE.id), "ana_missing_board_needle")),
        has_values: |m| m.young_modulus > 0.0 && m.density > 0.0,
        gives: &GIVES,
        shows: Shows::Form(ID),
        sensors: &[
            SensorKind::Form(Watched::new(ID, "strain")),
            SensorKind::Form(Watched::new(ID, "bent")),
        ],
        first_sensors: 2,
        ..PLAIN
    },
    settings: &[
        // 1e-6; 0: none is known.
        number("allowed", "f_ana_board_allowed", Q::Real, [0.0, 0.0, 1e6]),
        number("guide", "f_ana_board_guide", Q::Real, [0.0, 0.0, 1e9]),
    ],
    list: None,
    joints: false,
    loads: &[&BOARD_NEEDLE],
    fields: &[&BOARD_SAG, &BOARD_SKIN],
    tables: &[TableForm {
        id: "bent",
        name: "f_ana_board_bent_parts",
        columns: &[
            ("ana_col_board_part", Q::Real),
            ("ana_col_board_skin", Q::Real),
            ("ana_col_board_skin_share", Q::Real),
        ],
        of_steps: false,
    }],
    charts: &[],
    moves: Moves::Loaded,
    sized: true,
};

static GIVES: Gives = Gives {
    numbers: &[
        told(
            "strain",
            "ana_board_most_strain",
            "Largest Strain at a Part",
            Q::Real,
        ),
        told("bent", "ana_board_most_bent", "Largest Bending", Q::Length),
        told(
            "pressed",
            "ana_board_all_force",
            "Sum of the Forces",
            Q::Force,
        ),
    ],
    fields: &[
        Shown::Form(FieldId(&BOARD_SAG)),
        Shown::Form(FieldId(&BOARD_SKIN)),
        Shown::Displacement,
    ],
    step: None,
};
