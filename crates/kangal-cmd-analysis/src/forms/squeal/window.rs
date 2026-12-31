// SPDX-License-Identifier: AGPL-3.0-or-later
//! Squeal study in the window: its commands, words and icons.

use super::help::HELP;
use super::SquealEngine;
use crate::analysis::SQUEAL;
use crate::engines::Engine;
use crate::forms::{load, study, Window};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &SQUEAL,
    engine: Engine::Mesh(&SquealEngine),
    entries: None,
    create: |_| study(&SQUEAL),
    loads: &[|_| load(SQUEAL.loads[0])],
    group: "tb_ana_squeal",
    texts: TEXT,
    help: HELP,
    icons: &[("ana_case_squeal", CASE), ("ana_squeal_turning", TURNING)],
};

/// A disc with a pad on its rim, and the sound that leaves it.
const CASE: &[Stroke] = &[
    Stroke::Circle(Plain, (0.4, 0.58), 0.32),
    Stroke::Dot(Plain, (0.4, 0.58), 0.05),
    Stroke::Closed(
        Accent,
        &[(0.6, 0.3), (0.76, 0.42), (0.7, 0.52), (0.54, 0.4)],
    ),
    Stroke::Line(Accent, &[(0.76, 0.18), (0.84, 0.24), (0.88, 0.34)]),
    Stroke::Line(Accent, &[(0.82, 0.08), (0.93, 0.18), (0.97, 0.32)]),
];

/// The disc, and the way it turns.
const TURNING: &[Stroke] = &[
    Stroke::Circle(Accent, (0.5, 0.55), 0.28),
    Stroke::Dot(Plain, (0.5, 0.55), 0.05),
    Stroke::Line(Plain, &[(0.12, 0.34), (0.25, 0.19), (0.42, 0.11)]),
    Stroke::Arrow(Plain, (0.42, 0.11), (0.66, 0.13)),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_squeal", "Squeal", ""),
    (
        "prompt_ana_case_squeal",
        "Choose the frictions looked at and the highest frequency, then OK",
        "",
    ),
    (
        "map_ask_squeal",
        "Does what is pressed on a turning part squeal, and from which friction on?",
        "",
    ),
    ("tb_ana_squeal", "SQUEAL", ""),
    ("ana_squeal_turning", "Turning Body", ""),
    (
        "ana_missing_squeal_turning",
        "the body that turns (Turning Body)",
        "",
    ),
    ("err_ana_no_squeal_study", "Add a Squeal study first", ""),
    ("f_ana_squeal_speed", "Speed", ""),
    ("f_ana_squeal_steps", "Frictions looked at", ""),
    ("f_ana_squeal_from", "Friction from", ""),
    ("f_ana_squeal_to", "Friction up to", ""),
    ("f_ana_squeal_narrowed", "Limit halved again, times", ""),
    (
        "f_ana_squeal_falls",
        "Friction falls for each m/s of sliding by",
        "",
    ),
    (
        "f_ana_squeal_damping",
        "Damping of the materials (% of the critical)",
        "",
    ),
    ("f_ana_squeal_highest", "Motions up to", ""),
    ("f_ana_squeal_motions", "Motions kept for each friction", ""),
    ("ana_squeal_limit", "Squeals from a friction of", ""),
    ("ana_squeal_quiet", "Quiet up to a friction of", ""),
    ("ana_squeal_frequency", "Frequency of the squeal", ""),
    (
        "ana_squeal_growth",
        "It grows by (% of the critical damping)",
        "",
    ),
    ("ana_squeal_pressure", "Largest pressure on the faces", ""),
    ("f_ana_squeal_pictures", "Pictures", ""),
    ("f_ana_squeal_frictions", "Frictions", ""),
    ("f_ana_squeal_faces", "Faces that slide", ""),
    ("ana_col_squeal_shown", "Shown", ""),
    ("ana_col_squeal_friction", "Friction", ""),
    ("ana_col_squeal_growing", "Motions that grow", ""),
    ("ana_col_squeal_frequency", "Frequency", ""),
    ("ana_col_squeal_growth", "Grows by, % of critical", ""),
    ("ana_col_squeal_joint", "Connection", ""),
    ("ana_col_squeal_push", "Force through it", ""),
    ("ana_col_squeal_area", "Area that touches", ""),
    ("ana_col_squeal_pressure", "Largest pressure", ""),
    ("f_ana_squeal_chart", "Growth over the friction", ""),
    ("ana_axis_squeal_friction", "Friction", ""),
    ("ana_axis_squeal_growth", "Grows by, % of critical", ""),
];
