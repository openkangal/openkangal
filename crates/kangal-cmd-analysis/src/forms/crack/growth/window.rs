// SPDX-License-Identifier: AGPL-3.0-or-later
//! Crack Growth study and Crack Place in the window: commands, words, help
//! and icons.

use super::GrowthEngine;
use crate::analysis::{CRACK_BLOCKS, CRACK_GROWTH};
use crate::engines::Engine;
use crate::forms::{load, study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &CRACK_GROWTH,
    engine: Engine::Own(&GrowthEngine),
    entries: None,
    create: |_| study(&CRACK_GROWTH),
    loads: &[|_| load(CRACK_GROWTH.loads[0]), |_| load(&CRACK_BLOCKS)],
    group: "tb_ana_cracks",
    texts: TEXT,
    help: HELP,
    icons: &[
        ("ana_case_crack_growth", CASE),
        ("ana_crack_place", PLACE),
        ("ana_crack_blocks", BLOCKS),
    ],
};

/// A wall with three fronts, each larger than the one before.
const CASE: &[Stroke] = &[
    Stroke::Closed(
        Plain,
        &[(0.08, 0.2), (0.92, 0.2), (0.92, 0.82), (0.08, 0.82)],
    ),
    Stroke::Line(
        Accent,
        &[(0.42, 0.2), (0.45, 0.3), (0.55, 0.3), (0.58, 0.2)],
    ),
    Stroke::Line(
        Accent,
        &[(0.32, 0.2), (0.38, 0.43), (0.62, 0.43), (0.68, 0.2)],
    ),
    Stroke::Line(Accent, &[(0.2, 0.2), (0.3, 0.6), (0.7, 0.6), (0.8, 0.2)]),
];

/// A crack that opens in a face, and the point it is at.
const PLACE: &[Stroke] = &[
    Stroke::Line(
        Plain,
        &[
            (0.06, 0.3),
            (0.42, 0.3),
            (0.5, 0.76),
            (0.58, 0.3),
            (0.94, 0.3),
        ],
    ),
    Stroke::Arrow(Accent, (0.36, 0.52), (0.12, 0.52)),
    Stroke::Arrow(Accent, (0.64, 0.52), (0.88, 0.52)),
    Stroke::Dot(Accent, (0.5, 0.18), 0.05),
];

/// A high block of cycles and a low one.
const BLOCKS: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.08, 0.86), (0.92, 0.86)]),
    Stroke::Line(
        Accent,
        &[
            (0.1, 0.8),
            (0.17, 0.16),
            (0.24, 0.8),
            (0.31, 0.16),
            (0.38, 0.8),
            (0.46, 0.5),
            (0.54, 0.8),
            (0.62, 0.5),
            (0.7, 0.8),
            (0.78, 0.5),
            (0.86, 0.8),
        ],
    ),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_crack_growth", "Crack Growth", ""),
    (
        "prompt_ana_case_crack_growth",
        "Say what the crack looks like and where its stress comes from, then OK",
        "",
    ),
    (
        "map_ask_crack_growth",
        "Does the part hold with a crack, and how long until it breaks?",
        "",
    ),
    ("tb_ana_cracks", "CRACKS", ""),
    ("ana_crack_place", "Crack Place", ""),
    ("ana_crack_blocks", "Load Blocks", ""),
    (
        "err_ana_no_growth_case",
        "Add a Crack Growth case first",
        "",
    ),
    (
        "f_ana_crack_blocks_rows",
        "Cycles, largest and smallest load, times that of the case",
        "",
    ),
    ("ana_axis_block_cycles", "Cycles", ""),
    ("f_ana_crack_loads", "The loads of a repeat", ""),
    ("ana_crack_even_loads", "Even cycles", ""),
    ("ana_crack_block_loads", "Blocks, by Load Blocks", ""),
    ("ana_crack_table_loads", "A course by table", ""),
    (
        "f_ana_crack_slowing",
        "Large loads slow down the next ones (longer life)",
        "",
    ),
    (
        "f_ana_crack_slowing_exponent",
        "Exponent of the slowing",
        "",
    ),
    (
        "f_ana_course_crack",
        "Time, s, and loads, times those of the case",
        "",
    ),
    ("f_ana_course_crack_chart", "Loads of one repeat", ""),
    ("err_ana_no_crack_case", "Add a case about cracks first", ""),
    ("f_ana_crack_feed", "Stresses from", ""),
    ("f_ana_crack_shape", "Shape", ""),
    ("ana_crack_face", "Half ellipse at a face", ""),
    ("ana_crack_edge", "Quarter ellipse at an edge", ""),
    ("ana_crack_inside", "Ellipse inside the wall", ""),
    ("ana_crack_hole_corner", "Quarter ellipse at a hole", ""),
    ("ana_crack_hole_bore", "Half ellipse in a hole", ""),
    ("ana_crack_through", "Through the wall", ""),
    ("ana_crack_side", "Through the wall, from one side", ""),
    (
        "ana_crack_hole_through",
        "Through the wall, from a hole",
        "",
    ),
    ("f_ana_crack_depth", "Depth, or half the height inside", ""),
    (
        "f_ana_crack_length",
        "Half the length, or the length from a side",
        "",
    ),
    ("f_ana_crack_hole", "Diameter of the hole", ""),
    ("f_ana_crack_both_sides", "One on each side of the hole", ""),
    ("f_ana_crack_stress", "Stress", ""),
    ("ana_crack_typed", "Typed", ""),
    ("ana_crack_of_case", "Of a case", ""),
    ("f_ana_crack_pull", "Stress on average", ""),
    ("f_ana_crack_bending", "Bending stress at the face", ""),
    ("f_ana_crack_measured", "Measure the wall on the part", ""),
    ("f_ana_crack_thickness", "Thickness of the wall", ""),
    ("f_ana_crack_width", "Width of the wall", ""),
    ("f_ana_crack_enters", "Pressure in the crack", ""),
    (
        "f_ana_crack_smooth",
        "Strength of a smooth piece, for a start (0: not asked)",
        "",
    ),
    (
        "ana_crack_starts_at",
        "Load a new crack starts at, times the case",
        "",
    ),
    ("ana_crack_start_length", "Length of the material", ""),
    ("ana_crack_enters_not", "None", ""),
    ("ana_crack_enters_wall", "That on the wall it opens to", ""),
    ("ana_crack_enters_typed", "Typed", ""),
    ("f_ana_crack_entering", "Pressure on its faces", ""),
    ("f_ana_crack_repeats", "The load comes and goes", ""),
    (
        "f_ana_crack_ratio",
        "Smallest over largest load of a cycle",
        "",
    ),
    (
        "f_ana_crack_held_open",
        "Beside a weld: pressing counts too",
        "",
    ),
    (
        "f_ana_crack_wanted",
        "Cycles or repeats wanted (0: not known)",
        "",
    ),
    ("f_ana_crack_at", "Place on the faces", ""),
    ("ana_crack_hardest", "Where they are pulled hardest", ""),
    ("ana_crack_point", "Next to a point", ""),
    ("f_ana_crack_x", "Crack at X", ""),
    ("f_ana_crack_y", "Crack at Y", ""),
    ("f_ana_crack_z", "Crack at Z", ""),
    ("f_ana_crack_opens", "Opens along", ""),
    ("ana_crack_pulled", "The largest pull there", ""),
    ("ana_crack_safety", "Safety against fracture", ""),
    ("ana_crack_life", "Cycles or repeats until it breaks", ""),
    ("ana_largest_k", "Largest stress intensity", ""),
    ("ana_toughness_used", "Toughness used", ""),
    ("ana_strength_used", "Yield strength used", ""),
    ("ana_critical_depth", "Critical depth", ""),
    ("ana_critical_length", "Critical length", ""),
    (
        "ana_crack_through_at",
        "Cycles or repeats until through the wall",
        "",
    ),
    ("ana_crack_wall", "Thickness of the wall", ""),
    ("ana_crack_wall_width", "Width of the wall", ""),
    ("f_ana_crack_front_table", "Along the front", ""),
    ("ana_col_crack_angle", "Angle from the face", ""),
    ("ana_col_stress_intensity", "K", ""),
    ("ana_col_toughness_used", "K over toughness", ""),
    ("f_ana_crack_growth_table", "Growth", ""),
    ("ana_col_cycles", "Cycles or repeats", ""),
    ("ana_col_crack_shape", "Crack", ""),
    ("ana_col_crack_depth", "Depth", ""),
    ("ana_col_crack_length", "Length", ""),
    ("ana_col_k_deep", "K at the deepest point", ""),
    ("ana_col_k_face", "K at the face", ""),
    ("ana_col_crack_safety", "Safety", ""),
    ("f_ana_crack_size_chart", "Size over the cycles", ""),
    ("ana_axis_crack_size", "Size", ""),
    ("f_ana_crack_diagram", "Failure assessment diagram", ""),
    (
        "ana_axis_strength_used",
        "Reference stress over yield strength",
        "",
    ),
    ("ana_axis_toughness_used", "K over toughness", ""),
    ("f_ana_crack_front_chart", "K along the front", ""),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/crack_growth.rs",
    "crates/kangal-model/src/analysis/forms/crack_place.rs",
    "crates/kangal-model/src/analysis/forms/crack_blocks.rs",
    "crates/kangal-cmd-analysis/src/forms/crack/growth/mod.rs",
    "crates/kangal-cmd-analysis/src/forms/crack/growth/loads.rs",
    "crates/kangal-cmd-analysis/src/forms/crack/pressure.rs",
    "crates/kangal-cmd-analysis/src/forms/crack/place.rs",
    "crates/kangal-crack/src/start.rs",
    "crates/kangal-crack/src/lib.rs",
];

const HELP: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_case_crack_growth",
        summary: en("Adds a case about a crack that was found or has to be reckoned with: whether the part holds, how large the crack may become and how many cycles that takes."),
        when: en("After an inspection found a crack, or to say how small a crack an inspection has to find and how often it is needed. It works by formulas, so it answers at once."),
        steps: &[
            en("Compute the part without the crack in a Static study, or have its stress at hand."),
            en("Click Crack Growth, choose the shape and type the size of the crack, choose the case with the stresses and click OK."),
            en("Click Crack Place and pick the faces the crack is on; it is taken where they are pulled hardest."),
            en("Click Compute. Results shows the safety, the cycles, the growth and the failure assessment diagram."),
        ],
        inputs: &[
            en("Shape: at a face, at an edge, inside, at a hole, or straight through the wall."),
            en("Depth and length: of a crack that ends inside the wall on both sides half its length, else all of it from the side or the hole."),
            en("Stress: of a case, read through the wall at the crack; or typed as an average and a bending part. At a hole it is the stress far from the hole, which has to be typed."),
            en("Measure the wall on the part: thickness and width come from the part at the crack; off: type them."),
            en("Pressure in the crack: none; that of the case on the faces of Crack Place, where the crack opens to a vessel or a pipe; or typed. It presses both faces of the crack apart. Counted as an even pull more across the wall, also for yielding, on the safe side. Not asked for at a hole."),
            en("Strength of a smooth piece: with it the result also says at which load a crack starts there by itself, by the mean stress over a length of the material and by the energy it takes. For brittle materials it is the tensile strength; for tough ones it is higher and comes from tests of two notched pieces."),
            en("The loads of a repeat: even cycles; blocks of unlike cycles one after the other, typed in a Load Blocks; or a course typed as a table, whose cycles are counted. With unlike loads the life counts repeats of the whole."),
            en("Large loads slow down the next ones: after Wheeler. Off, the life is on the safe side; the exponent has to come from tests with a like mix of loads."),
            en("Smallest over largest load of a cycle: 0 for a load that comes and goes, -1 for one that is reversed."),
            en("Beside a weld: the stresses the weld left hold the crack open, so the whole range of a cycle counts."),
            en("Cycles wanted: the result says whether they are reached."),
        ],
        creates: en("Crack Growth.n with its solution and sensors; one undo step."),
        shortcuts: NONE,
        tips: en("The material needs a fracture toughness, and for the growth the values of Crack growth; look at them in the material window under Cracks and hardness. The plain Steel has none, because it depends on the grade. Stresses that differ along the crack count with their value in its middle."),
        dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, CRACK_GROWTH); forms::crack::growth -> kangal_crack::{Case::answer, growth::grow}", FILES, "Analysis::studies (analysis::Study)"),
    },
    ToolHelp {
        id: "ana_crack_place",
        summary: en("Says where in the part the crack of a case is."),
        when: en("In a case about a crack whose stress comes from a computed case."),
        steps: &[en("Click the faces the crack starts from and click OK.")],
        inputs: &[
            en("Case: which case about a crack it goes into; asked for only when there are several."),
            en("Faces: of one body."),
            en("Place on the faces: where they are pulled hardest, or next to a point given by its coordinates."),
            en("Opens along: the largest pull at the place, or X, Y or Z. The crack lies square to it and goes straight into the wall."),
        ],
        creates: en("Crack Place.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("The largest stress of a part is often at a support, where it means little: leave such faces out."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form))", FILES, "Study::loads (Load::Form)"),
    },
    ToolHelp {
        id: "ana_crack_blocks",
        summary: en("Types the unlike loads of one repeat that make a crack grow, block by block."),
        when: en("When the part sees many small loads and a few large ones: starts and stops, a proof load now and then."),
        steps: &[
            en("Choose Blocks for the loads in the settings of the Crack Growth case."),
            en("Click Load Blocks, type a row for each block and click OK."),
        ],
        inputs: &[
            en("Case: which Crack Growth it goes into; asked for only when there are several."),
            en("Table: the number of cycles, their largest and their smallest load, both times the load of the case. The rows come one after the other, then again from the first."),
        ],
        creates: en("Load Blocks.n in the loads of the case; one undo step."),
        shortcuts: NONE,
        tips: en("The order counts only when large loads slow down the next ones. A repeat should be short against the life."),
        dev: dev("commands::analysis_supports::OnFaces (What::Load(Load::Form)); forms::crack::growth::loads -> kangal_crack::growth::{Block, Slowing}", FILES, "Study::loads (Load::Form), Item::rows"),
    },
];
