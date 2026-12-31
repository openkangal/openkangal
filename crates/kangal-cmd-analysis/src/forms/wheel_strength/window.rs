// SPDX-License-Identifier: AGPL-3.0-or-later
//! Wheel Strength study in the window: its command, words, help and icon.

use super::StrengthEngine;
use crate::analysis::WHEEL_STRENGTH;
use crate::engines::Engine;
use crate::forms::{study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &WHEEL_STRENGTH,
    engine: Engine::Mesh(&StrengthEngine),
    entries: None,
    create: |_| study(&WHEEL_STRENGTH),
    // Sector Cuts stands in the group of Wheel Vibration.
    loads: &[],
    group: "tb_ana_bladed_wheel",
    texts: TEXT,
    help: HELP,
    icons: &[("ana_case_wheel_strength", CASE)],
};

/// A wheel that is pushed at one place.
const CASE: &[Stroke] = &[
    Stroke::Circle(Plain, (0.5, 0.58), 0.34),
    Stroke::Circle(Plain, (0.5, 0.58), 0.12),
    Stroke::Line(Plain, &[(0.44, 0.47), (0.34, 0.28)]),
    Stroke::Line(Plain, &[(0.56, 0.47), (0.66, 0.28)]),
    Stroke::Arrow(Accent, (0.5, 0.02), (0.5, 0.22)),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_wheel_strength", "Wheel Strength", ""),
    (
        "prompt_ana_case_wheel_strength",
        "Say how many equal sectors the wheel has and on which of them the loads stand, then OK",
        "",
    ),
    (
        "map_ask_wheel_strength",
        "Does a wheel of equal sectors hold when it is pushed at one place, and when does it \
         buckle?",
        "",
    ),
    ("f_ana_whs_sectors", "Sectors of the whole wheel", ""),
    ("f_ana_whs_axis", "Axis through the origin", ""),
    ("f_ana_whs_speed", "Speed (0: at rest)", ""),
    ("f_ana_whs_acts", "Loads on faces stand on", ""),
    ("ana_whs_all", "Every sector", ""),
    ("ana_whs_one", "The drawn sector only", ""),
    ("ana_whs_each", "Some sectors, evenly", ""),
    ("ana_whs_wave", "All, as a wave around", ""),
    ("f_ana_whs_each", "One of how many sectors", ""),
    (
        "f_ana_whs_load_waves",
        "Waves of the loads around the wheel",
        "",
    ),
    ("f_ana_whs_factors", "Buckling factors (0: none)", ""),
    ("f_ana_whs_waves", "Buckling with waves around, up to", ""),
    ("f_ana_whs_turns", "Pressure turns with its face", ""),
    ("ana_whs_worst", "Sector of the largest stress", ""),
    ("ana_whs_factor", "Buckles at times the loads", ""),
    ("ana_whs_factor_waves", "With waves around the wheel", ""),
    ("ana_whs_safety", "Safety factor, hot", ""),
    ("f_ana_whs_shown", "Pictures", ""),
    ("ana_col_whs_what", "What", ""),
    ("ana_col_whs_sector", "Sector", ""),
    ("ana_col_whs_stress", "Largest von Mises", ""),
    ("ana_col_whs_moved", "Largest way", ""),
    ("ana_col_whs_waves", "Waves", ""),
    ("ana_col_whs_factor", "Factor", ""),
    ("f_ana_whs_around", "Stress around the wheel", ""),
    ("f_ana_whs_over_waves", "Lowest factor over the waves", ""),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/wheel_strength.rs",
    "crates/kangal-cmd-analysis/src/forms/wheel_strength/mod.rs",
    "crates/kangal-analysis/src/structure/wheel_load.rs",
    "crates/kangal-fe/src/loaded/unlike.rs",
    "crates/kangal-fe/src/loaded/following.rs",
];

const HELP: &[ToolHelp] = &[ToolHelp {
    id: "ana_case_wheel_strength",
    summary: en("Adds a case that computes the strength of a whole wheel of equal sectors on one of them, with loads on all or only some sectors, and the loads at which it buckles."),
    when: en("For a wheel, ring, flange or pressure hull that repeats around its axis and is pushed at one place or at a few, or pressed all around. Much quicker than the whole wheel, and the same answer."),
    steps: &[
        en("Draw one sector: a piece that repeats evenly around X, Y or Z."),
        en("Click Wheel Strength, type the number of sectors, choose on which of them the loads stand, and click OK."),
        en("Click Sector Cuts and pick the faces the sector was cut out along, on both sides."),
        en("Hold it with a restraint, load its faces with Pressure or Force, and click Compute."),
    ],
    inputs: &[
        en("Sectors of the whole wheel: as many as it has equal pieces."),
        en("Axis through the origin: X, Y or Z of the part."),
        en("Speed: the pull of the turning acts on every sector; 0: at rest."),
        en("Loads on faces stand on: every sector; the drawn sector only; evenly on one of so many, such as every third bolt; or on all with a strength that goes around as a cosine, highest on the drawn sector. A force turns with its sector. The pull of the turning and temperatures always act on all."),
        en("Buckling factors: how many times the loads can be taken before the wheel gives way, for loads that are the same on every sector."),
        en("Buckling with waves around, up to: a ring under pressure gives way with two waves, a short tube with many. At most half the number of sectors."),
        en("Pressure turns with its face: a gas or a liquid stays square to a wall that bends. A ring gives way at three quarters of the pressure that would keep its direction."),
        en("Temperatures from: a study of heat on the same sector, the same on every one."),
    ],
    creates: en("Wheel Strength.n with its restraints, loads, solution and sensors; one undo step."),
    shortcuts: NONE,
    tips: en("What holds it is the same on every sector. A single key or hole is not: compute the whole wheel then. Keep six elements for each wave. The pictures show the sectors one by one, each where the first was drawn. Metal that yields and faces that come apart are not in it."),
    dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, WHEEL_STRENGTH); forms::wheel_strength -> kangal_analysis::structure::{compute_wheel_loads_on, compute_wheel_on, compute_wheel_buckling_on}", FILES, "Analysis::studies (analysis::Study)"),
}];
