// SPDX-License-Identifier: AGPL-3.0-or-later
//! Antenna on a Body study in the window: its commands, words, icons and help.

use super::OnBodyEngine;
use crate::analysis::{ANTENNA_ON_BODY, SMALL_ANTENNA};
use crate::engines::Engine;
use crate::forms::{load, study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &ANTENNA_ON_BODY,
    engine: Engine::Own(&OnBodyEngine),
    entries: None,
    create: |_| study(&ANTENNA_ON_BODY),
    loads: &[|_| load(&SMALL_ANTENNA)],
    group: "tb_ana_wave_ports",
    texts: TEXT,
    help: HELP,
    icons: &[
        ("ana_case_antenna_on_body", CASE),
        ("ana_small_antenna", SMALL),
    ],
};

/// A rod on the roof of something large, with a wave to one side.
const CASE: &[Stroke] = &[
    Stroke::Closed(
        Plain,
        &[
            (0.06, 0.84),
            (0.06, 0.64),
            (0.26, 0.6),
            (0.36, 0.44),
            (0.7, 0.44),
            (0.82, 0.62),
            (0.94, 0.66),
            (0.94, 0.84),
        ],
    ),
    Stroke::Line(Accent, &[(0.52, 0.44), (0.52, 0.18)]),
    Stroke::Line(Accent, &[(0.66, 0.12), (0.72, 0.24), (0.7, 0.36)]),
    Stroke::Line(Accent, &[(0.8, 0.06), (0.88, 0.24), (0.86, 0.42)]),
];

/// A short rod fed in its middle.
const SMALL: &[Stroke] = &[
    Stroke::Line(Accent, &[(0.5, 0.2), (0.5, 0.46)]),
    Stroke::Line(Accent, &[(0.5, 0.54), (0.5, 0.8)]),
    Stroke::Line(Plain, &[(0.18, 0.46), (0.5, 0.46)]),
    Stroke::Line(Plain, &[(0.18, 0.54), (0.5, 0.54)]),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_antenna_on_body", "Antenna on a Body", ""),
    (
        "prompt_ana_case_antenna_on_body",
        "Say what you ask for and at which frequency, then OK",
        "",
    ),
    (
        "map_ask_antenna_on_body",
        "What does a large metal body make of the waves of an antenna on it?",
        "",
    ),
    (
        "err_ana_no_antenna_on_body",
        "Add an Antenna on a Body study first",
        "",
    ),
    ("ana_small_antenna", "Small Antenna", ""),
    ("f_ana_antenna_x", "X", ""),
    ("f_ana_antenna_y", "Y", ""),
    ("f_ana_antenna_z", "Z", ""),
    ("f_ana_antenna_along_x", "Its rod runs along: X", ""),
    ("f_ana_antenna_along_y", "Y part of it", ""),
    ("f_ana_antenna_along_z", "Z part of it", ""),
    ("f_ana_on_body_find", "Find", ""),
    ("ana_on_body_sent", "what the antennas send", ""),
    ("ana_on_body_own", "the own currents of the bodies", ""),
    ("f_ana_on_body_frequency", "Frequency", ""),
    ("f_ana_on_body_ground", "Endless ground of metal", ""),
    ("ana_on_body_ground_none", "none", ""),
    ("ana_on_body_ground_x", "below along X", ""),
    ("ana_on_body_ground_y", "below along Y", ""),
    ("ana_on_body_ground_z", "below along Z", ""),
    ("f_ana_on_body_ground_at", "The ground is at", ""),
    ("f_ana_on_body_power", "Each antenna sends", ""),
    ("f_ana_on_body_shapes", "Own currents", ""),
    ("f_ana_on_body_elements", "Element size (0: by itself)", ""),
    ("ana_skin_current", "Current on the skin, largest", ""),
    (
        "ana_skin_current_now",
        "Current on the skin at the moment",
        "",
    ),
    ("ana_own_current", "Own current, largest one 1", ""),
    ("ana_on_body_picture", "Picture", ""),
    ("ana_on_body_directivity", "Directivity, dBi", ""),
    (
        "ana_on_body_over_alone",
        "Power against the antenna alone",
        "",
    ),
    ("ana_on_body_per_wave", "Longest edges in a wave", ""),
    (
        "ana_on_body_left_inside",
        "Part of the field left inside",
        "",
    ),
    ("f_ana_on_body_table", "What the antennas send", ""),
    ("f_ana_on_body_heard", "What they hear of each other", ""),
    ("f_ana_on_body_own", "Own currents", ""),
    ("f_ana_on_body_pattern", "Directivity by direction", ""),
    ("ana_col_on_body_antenna", "Antenna", ""),
    ("ana_col_on_body_over_alone", "Power against alone", ""),
    ("ana_col_on_body_most", "Largest current on the skin", ""),
    ("ana_col_on_body_heard", "Handed over at the most", ""),
    ("ana_col_on_body_heard_alone", "Without the bodies", ""),
    ("ana_col_own_value", "Value", ""),
    ("ana_col_own_share", "Takes part", ""),
    ("ana_col_own_stores", "Stores", ""),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/waves/on_body.rs",
    "crates/kangal-cmd-analysis/src/forms/waves/on_body/mod.rs",
    "crates/kangal-surface-waves/src/lib.rs",
];

const HELP: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_antenna_on_body",
        summary: en("Adds a case that finds what large bodies of metal make of the waves of small antennas beside them, or the currents such bodies have by themselves."),
        when: en("For the place of an antenna on a car, a mast or a housing: where it sends, where the body shades it, and how much two antennas hear of each other. Only the skin gets elements, the air none."),
        steps: &[
            en("Click Antenna on a Body, type the frequency and click OK."),
            en("Put a Small Antenna beside the body for each place you think of."),
            en("Click Compute, then Results for the currents, the pattern and the tables."),
        ],
        inputs: &[
            en("Find: what the antennas send, or the own currents of the bodies, which show where a body itself can be fed as an antenna."),
            en("Frequency: one; each further one is a case of its own."),
            en("Endless ground of metal: a plane below the bodies, which must not touch it."),
            en("Each antenna sends: the power the currents in the pictures belong to."),
            en("Element size of the skin; 0: 15 edges in the length of the wave, up to about 4000 triangles."),
        ],
        creates: en("Antenna on a Body.n with its solution and sensors; one undo step."),
        shortcuts: NONE,
        tips: en("The work grows with the third power of the elements, so take the lowest frequency that answers the question. All bodies must be metal. The antenna itself is not drawn: its matching is the work of an Antenna study."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, ANTENNA_ON_BODY); forms::waves::on_body -> kangal_surface_waves::currents, own_shapes", FILES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_small_antenna",
        summary: en("Puts an antenna far smaller than the wave, a short rod, beside the bodies."),
        when: en("In an Antenna on a Body study, once for each place of an antenna."),
        steps: &[en("Type its place and the direction of its rod, and click OK.")],
        inputs: &[
            en("X, Y, Z: the place in the axes of the part, outside of the bodies and at least half an element away from the skin."),
            en("The direction its rod runs along, as three parts; their length does not count."),
        ],
        creates: en("Small Antenna.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("A rod that lies close along the metal hardly sends: its image takes it away. Close to the skin the elements have to be as small as the distance."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (analysis::Load::Form)"),
    },
];
