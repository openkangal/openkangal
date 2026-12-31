// SPDX-License-Identifier: AGPL-3.0-or-later
//! Weld Fatigue study and Weld Toe in the window: commands, words, help and
//! icons.

use super::compute;
use crate::analysis::{WELD_FATIGUE, WELD_ROOT};
use crate::engines::Engine;
use crate::forms::{load, study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &WELD_FATIGUE,
    engine: Engine::Solutions(compute),
    entries: None,
    create: |_| study(&WELD_FATIGUE),
    loads: &[|_| load(WELD_FATIGUE.loads[0]), |_| load(&WELD_ROOT)],
    group: "tb_ana_weld_toes",
    texts: TEXT,
    help: HELP,
    icons: &[
        ("ana_case_weld_fatigue", CASE),
        ("ana_weld_toe", TOE),
        ("ana_weld_root", ROOT),
    ],
};

/// A plate, a wall on it and the fillet between them.
const PLATE: Stroke = Stroke::Closed(
    Plain,
    &[(0.06, 0.66), (0.94, 0.66), (0.94, 0.86), (0.06, 0.86)],
);
const WALL: Stroke = Stroke::Line(
    Plain,
    &[(0.12, 0.66), (0.12, 0.1), (0.32, 0.1), (0.32, 0.66)],
);
const FILLET: Stroke = Stroke::Line(Plain, &[(0.32, 0.42), (0.56, 0.66)]);

/// A crack at the toe, and a cycle.
const CASE: &[Stroke] = &[
    PLATE,
    WALL,
    FILLET,
    Stroke::Line(Accent, &[(0.56, 0.66), (0.53, 0.74), (0.58, 0.8)]),
    Stroke::Line(
        Accent,
        &[
            (0.56, 0.3),
            (0.64, 0.12),
            (0.72, 0.3),
            (0.8, 0.48),
            (0.88, 0.3),
        ],
    ),
];

/// The toe, and the two places the stress is read at.
const TOE: &[Stroke] = &[
    PLATE,
    WALL,
    FILLET,
    Stroke::Dot(Accent, (0.56, 0.66), 0.06),
    Stroke::Line(Accent, &[(0.56, 0.36), (0.68, 0.46), (0.86, 0.54)]),
];

/// The gap under the wall, and a crack from its end through the weld.
const ROOT: &[Stroke] = &[
    PLATE,
    WALL,
    FILLET,
    Stroke::Dot(Accent, (0.32, 0.66), 0.06),
    Stroke::Line(Accent, &[(0.32, 0.66), (0.4, 0.61), (0.48, 0.52)]),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_weld_fatigue", "Weld Fatigue", ""),
    (
        "prompt_ana_case_weld_fatigue",
        "Choose the case the stresses come from and say how its loads come, then OK",
        "",
    ),
    (
        "map_ask_weld_fatigue",
        "How many loads do the welds stand?",
        "",
    ),
    ("tb_ana_weld_toes", "Weld Toes", ""),
    ("ana_weld_toe", "Weld Toe", ""),
    ("err_ana_no_weld_case", "Add a Weld Fatigue study first", ""),
    (
        "ana_missing_weld_toe",
        "a Weld Toe on the faces at a weld, or a Weld Root",
        "",
    ),
    (
        "f_ana_feed_weld_second",
        "The loads go on to this study and back",
        "",
    ),
    ("f_ana_toe_class", "Weld", ""),
    ("ana_toe_fillet", "Fillet weld that carries load, 90", ""),
    ("ana_toe_full", "Welded through, 100", ""),
    ("ana_toe_own", "Of a class given", ""),
    (
        "f_ana_toe_own_class",
        "Class: range stood two million times",
        "",
    ),
    (
        "f_ana_toe_shear_class",
        "Class for shear along it (0: not looked at)",
        "",
    ),
    ("f_ana_toe_read", "Stress read", ""),
    ("ana_toe_linear", "At 0.4 and 1 of the thickness", ""),
    (
        "ana_toe_quadratic",
        "At 0.4, 0.9 and 1.4 of the thickness",
        "",
    ),
    (
        "ana_toe_coarse",
        "At 0.5 and 1.5 of the thickness, for coarse elements",
        "",
    ),
    (
        "ana_toe_edge",
        "At 4, 8 and 12 mm, on the edge of a plate",
        "",
    ),
    ("f_ana_toe_thickness", "Thickness of the plate", ""),
    ("f_ana_toe_weaker", "Over 25 mm weaker by the exponent", ""),
    (
        "f_ana_toe_raised",
        "Stress times (plates that are not in line)",
        "",
    ),
    ("ana_weld_root", "Weld Root", ""),
    ("f_ana_root_carries", "What it carries", ""),
    ("ana_root_welds", "The forces of a weld between bodies", ""),
    ("ana_root_typed", "Typed", ""),
    (
        "f_ana_root_weld",
        "Weld, by its number among the welds (0: all)",
        "",
    ),
    (
        "f_ana_root_across",
        "Force across, N for each mm of the plate",
        "",
    ),
    (
        "f_ana_root_along",
        "Force along, N for each mm of the plate",
        "",
    ),
    (
        "f_ana_root_throat",
        "Throat of each seam (0: that of the connection)",
        "",
    ),
    ("f_ana_root_sides", "Seams", ""),
    ("ana_root_two", "On both sides of the plate", ""),
    ("ana_root_one", "On one side", ""),
    (
        "f_ana_root_through",
        "Share of the plate that is welded through",
        "",
    ),
    ("f_ana_root_plate", "Thickness of that plate", ""),
    ("f_ana_root_class", "Class of the root", ""),
    ("ana_root_36", "Not welded through, 36", ""),
    ("f_ana_toe_comes", "The loads come", ""),
    ("ana_toe_table", "As a table says", ""),
    ("f_ana_toe_rules", "Curve after", ""),
    ("ana_toe_eurocode", "EN 1993-1-9", ""),
    (
        "ana_toe_institute",
        "International Institute of Welding",
        "",
    ),
    ("f_ana_toe_safety", "Safety on the class", ""),
    (
        "f_ana_course_weld",
        "Loads: moment and times the case (0 0; 1 1; 2 0.4; 3 1; 4 0)",
        "",
    ),
    ("f_ana_course_weld_chart", "Loads of one repeat", ""),
    ("ana_toe_used", "Life used after the repeats wanted", ""),
    ("ana_toe_life", "Repeats until a weld cracks", ""),
    ("ana_toe_reserve", "Loads may be larger by the factor", ""),
    ("ana_toe_range", "Stress range there", ""),
    ("ana_toe_by_shear", "Life used by shear along the weld", ""),
    ("ana_field_weld_used", "Weld life used", ""),
    ("ana_field_weld_life", "Repeats until the toe cracks", ""),
    ("ana_field_weld_range", "Structural stress range", ""),
    ("f_ana_toe_table", "Welds", ""),
    ("ana_col_toe", "Toe or root", ""),
    ("ana_col_toe_length", "Length", ""),
    ("ana_col_toe_range", "Stress range", ""),
    ("ana_col_toe_life", "Repeats", ""),
    ("ana_col_toe_used", "Life used", ""),
    ("ana_col_toe_shear", "By shear", ""),
    ("f_ana_toe_chart", "Stress range along the welds", ""),
    ("ana_axis_weld_along", "Along the weld", ""),
    ("ana_axis_weld_range", "Stress range", ""),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/weld_fatigue.rs",
    "crates/kangal-cmd-analysis/src/forms/weld_fatigue/mod.rs",
    "crates/kangal-fatigue/src/weld/toe.rs",
    "crates/kangal-model/src/analysis/forms/weld_root.rs",
    "crates/kangal-cmd-analysis/src/forms/weld_fatigue/root.rs",
    "crates/kangal-fatigue/src/weld/root.rs",
    "docs/design/weld-fatigue.md",
];

const HELP: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_weld_fatigue",
        summary: en("Adds a case that says how many times the loads can come until a weld cracks at its toe or from its root."),
        when: en("For welded frames, brackets, tanks and beams whose loads come and go. A weld cracks long before the metal beside it, however strong that is."),
        steps: &[
            en("Compute a static case. Draw the welds as part of the body, or leave them out, and make elements beside them no larger than 0.4 of the plate."),
            en("Click Weld Fatigue, choose that case, say how its loads come and how often, and click OK."),
            en("Add a Weld Toe for each weld, and a Weld Root for each that is not welded through, then click Compute. Results names the weakest place."),
        ],
        inputs: &[
            en("The loads come: from nothing to full, to the opposite, or as a table of one repeat says. With a second case they go from the first to that one and back."),
            en("Curve after: EN 1993-1-9, or the recommendations of the International Institute of Welding, by which small cycles go on doing damage."),
            en("Safety on the class: 1.35 is on the safe side; 1.0 where a crack is found early and does no harm."),
        ],
        creates: en("Weld Fatigue.n with its solution and sensors; one undo step."),
        shortcuts: NONE,
        tips: en("A fillet weld can crack at its toe and from its root: give it both. The mean stress does not count, because a weld is full of stress of its own."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, WELD_FATIGUE); forms::weld_fatigue -> kangal_fatigue::weld", FILES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_weld_toe",
        summary: en("Says where a weld ends on a plate, of which class it is and how the stress beside it is read."),
        when: en("Once for each weld of a Weld Fatigue study."),
        steps: &[
            en("Click Weld Toe, then the face of the plate that may crack, first."),
            en("Click the faces of the weld, or of what is welded on when the weld is not drawn. The toe is the line where they meet the plate."),
            en("Choose the class, type the thickness of the plate and click OK."),
        ],
        inputs: &[
            en("Weld: the stress range in MPa that is stood two million times. 90 and 100 are for steel; give a class of your own for aluminium."),
            en("Stress read: beside the toe and carried on to it. Two places suit fine elements, the places for coarse ones elements as large as the thickness, fixed distances the narrow edge of a plate."),
            en("Class for shear along it: the range of the shear that is stood two million times. 80 is for steel welds that are not welded through, 100 where they are, 28 for aluminium not welded through; 0 leaves shear out."),
            en("Over 25 mm weaker by the exponent: 0.3 beside a plate welded on, 0.2 when that toe is ground and for butt welds across the stress. On the edge of a plate the thickness is not looked at."),
            en("Stress times: more than 1 when the plates are not in line and the model does not show it."),
        ],
        creates: en("Weld Toe.n under the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("Both sides of a weld can crack: add a second Weld Toe with the other plate as its first face."),
        dev: dev("commands::analysis_supports::OnFaces (Load::Form, WELD_TOE); forms::weld_fatigue::place", FILES, "Study::loads (analysis::Load::Form)"),
    },
    ToolHelp {
        id: "ana_weld_root",
        summary: en("Judges a seam that is not welded through where it cracks from inside: by the force in its throat."),
        when: en("For fillet welds and butt welds that go only a part of the way through, beside a Weld Toe. Small seams on thick plates crack from the root first."),
        steps: &[
            en("Join the parts by a Connection of the kind Weld and compute the static case; or have the force on each mm of the seam at hand."),
            en("Click Weld Root in a Weld Fatigue study, say where the forces come from and click OK."),
        ],
        inputs: &[
            en("What it carries: the forces of the welds between bodies in the case that goes in, piece by piece; or a force for each mm of the plate, typed, which its seams share."),
            en("Weld: 1 for the first weld in the list of connections, 0 for all of them. Welds in spots have no root."),
            en("Throat: the height of the triangle of each seam; 0 takes that of the connection."),
            en("Seams, and the share welded through: the throat is the shortest way from the root to the face of the seam, so 0.7 of the depth adds to it; of two seams each has half of the depth."),
            en("Class: 36 for steel seams that are not welded through, or one of your own. Shear along it: 80 for steel, 28 for aluminium; 0 leaves it out."),
            en("Stress times: more than 1 when the plates are not in line and the forces do not show it."),
        ],
        creates: en("Weld Root.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("The forces come from the seam and not from the stress of the mesh there, which has no limit. A cross joint under a pull has its force over two throats: check that by hand."),
        dev: dev("commands::analysis_supports::OnFaces (Load::Form, WELD_ROOT); forms::weld_fatigue::root -> kangal_fatigue::weld::Root", FILES, "Study::loads (analysis::Load::Form)"),
    },
];
