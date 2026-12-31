// SPDX-License-Identifier: AGPL-3.0-or-later
//! Crack study in the window: command, words, help and icon. The words it
//! shares with the Crack Growth study are there.

use super::CrackEngine;
use crate::analysis::CRACK_CASE;
use crate::engines::Engine;
use crate::forms::{study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &CRACK_CASE,
    engine: Engine::Mesh(&CrackEngine),
    entries: None,
    create: |_| study(&CRACK_CASE),
    // Its Crack Place is that of the Crack Growth study.
    loads: &[],
    group: "tb_ana_cracks",
    texts: TEXT,
    help: HELP,
    icons: &[("ana_case_crack", CASE)],
};

/// A front inside a block, with the elements around it.
const CASE: &[Stroke] = &[
    Stroke::Closed(
        Plain,
        &[(0.08, 0.12), (0.92, 0.12), (0.92, 0.88), (0.08, 0.88)],
    ),
    Stroke::Line(Accent, &[(0.08, 0.54), (0.5, 0.5), (0.08, 0.46)]),
    Stroke::Circle(Plain, (0.5, 0.5), 0.12),
    Stroke::Circle(Plain, (0.5, 0.5), 0.24),
    Stroke::Line(Plain, &[(0.5, 0.5), (0.74, 0.5)]),
    Stroke::Line(Plain, &[(0.5, 0.5), (0.62, 0.71)]),
    Stroke::Line(Plain, &[(0.5, 0.5), (0.62, 0.29)]),
    Stroke::Line(Plain, &[(0.5, 0.5), (0.38, 0.71)]),
    Stroke::Line(Plain, &[(0.5, 0.5), (0.38, 0.29)]),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_crack", "Crack", ""),
    (
        "prompt_ana_case_crack",
        "Choose the static case and say what the crack looks like, then OK",
        "",
    ),
    (
        "map_ask_crack_case",
        "How hard is a crack in this part pulled, and which way does it grow?",
        "",
    ),
    (
        "ana_missing_crack_place",
        "Say where the crack is with a Crack Place",
        "",
    ),
    ("ana_crack_round", "Ellipse around the place", ""),
    ("ana_crack_along_wall", "All along the wall", ""),
    ("f_ana_crack_half_length", "Half the length", ""),
    ("f_ana_crack_below", "Middle below the face", ""),
    ("f_ana_crack_around", "Turned on the face", ""),
    ("f_ana_crack_leaning", "Leaning to the face", ""),
    (
        "f_ana_crack_elements",
        "Elements over the smallest size",
        "",
    ),
    (
        "f_ana_crack_reference",
        "Reference stress beside it (0: not known)",
        "",
    ),
    ("f_ana_crack_rings", "Rings read around the front", ""),
    ("f_ana_crack_metal", "Metal at the front", ""),
    ("ana_crack_metal_elastic", "Stays elastic", ""),
    ("ana_crack_metal_yields", "Yields while the load rises", ""),
    ("ana_crack_metal_tears", "Tears slowly before it goes", ""),
    (
        "f_ana_crack_load_up_to",
        "Load rises to, times that of the case",
        "",
    ),
    ("f_ana_crack_load_parts", "In so many parts", ""),
    (
        "f_ana_crack_tear_factor",
        "J after 1 mm of tearing, N/mm (by tests)",
        "",
    ),
    ("f_ana_crack_tear_exponent", "Exponent over the tearing", ""),
    ("f_ana_crack_tear_last", "The tests went up to", ""),
    ("f_ana_crack_tear_steps", "Steps up to there", ""),
    (
        "f_ana_crack_turning",
        "Goes on where it is pulled most, also out of its plane",
        "",
    ),
    ("f_ana_crack_steps", "Steps of growth at most", ""),
    (
        "f_ana_crack_step",
        "Growth in a step, part of the smallest size",
        "",
    ),
    ("ana_crack_k1", "K1, opening", ""),
    ("ana_crack_k2", "K2, sliding", ""),
    ("ana_crack_k3", "K3, tearing", ""),
    ("ana_crack_energy", "J, N/mm", ""),
    ("ana_crack_turns", "Turn out of its plane", ""),
    ("ana_crack_spread", "Spread of the rings", ""),
    ("ana_crack_moved", "Growth", ""),
    ("ana_crack_area", "Area of the crack", ""),
    ("ana_crack_tears_at", "Load it goes at, times the case", ""),
    ("ana_crack_torn", "Torn by then", ""),
    ("ana_col_crack_times", "Times the load", ""),
    ("ana_col_crack_torn", "Torn by", ""),
    ("ana_col_crack_holds", "J the metal holds, N/mm", ""),
    ("ana_col_crack_rests", "Rests at, times the load", ""),
    ("f_ana_crack_loads_table", "While the load rises", ""),
    ("f_ana_crack_loads_chart", "J over the load", ""),
    ("f_ana_crack_tearing_table", "While it tears", ""),
    (
        "f_ana_crack_tearing_chart",
        "What holds and what drives it",
        "",
    ),
    ("ana_col_crack_way", "Way along the front", ""),
    ("ana_col_k1", "K1", ""),
    ("ana_col_k2", "K2", ""),
    ("ana_col_k3", "K3", ""),
    ("ana_col_crack_energy", "J, N/mm", ""),
    ("ana_col_crack_spread", "Spread of the rings", ""),
    ("ana_col_crack_moved", "Growth", ""),
    ("ana_axis_crack_along", "Along the face", ""),
    ("ana_axis_crack_into", "Into the wall", ""),
    ("f_ana_crack_shape_chart", "Shape of the front", ""),
    ("f_ana_crack_moved_chart", "Growth over the cycles", ""),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/crack_case.rs",
    "crates/kangal-model/src/analysis/forms/crack_place.rs",
    "crates/kangal-cmd-analysis/src/forms/crack/case/mod.rs",
    "crates/kangal-cmd-analysis/src/forms/crack/case/metal.rs",
    "crates/kangal-cmd-analysis/src/forms/crack/place.rs",
    "crates/kangal-analysis/src/structure/crack.rs",
    "crates/kangal-crack/src/lib.rs",
];

const HELP: &[ToolHelp] = &[ToolHelp {
    id: "ana_case_crack",
    summary: en("Adds a case that puts a crack into the mesh of the part and computes how hard its front is pulled at every place, whether it holds, and how the front grows."),
    when: en("When the part or its load is not like the plain walls of the Crack Growth study: at notches, in ribs, under loads that also slide the faces of the crack, or when the shape it grows into matters. It solves the part again, once for each step of growth."),
    steps: &[
        en("Compute the part without the crack in a Static study."),
        en("Click Crack, choose that case, the shape and the size of the crack and click OK."),
        en("Click Crack Place and pick the faces the crack is on; it is taken where they are pulled hardest, or next to a point."),
        en("Click Compute. Results shows the opened crack, the stress intensities along its front, the safety and the growth."),
    ],
    inputs: &[
        en("Under the loads of: the static case whose restraints and loads act."),
        en("Shape: an ellipse around the place, which is half of one at a face and a quarter at an edge; an ellipse inside; right through the wall; or so deep all along the wall."),
        en("Turned and leaning: the plane of the crack beside the direction of Crack Place, for a crack that is pulled askew."),
        en("Elements over the smallest size: more give a finer mesh around the front. Look at the spread of the rings: below 0.05 it is fine enough."),
        en("Reference stress beside it: the stress at which what is left of the wall yields, over which tough steels fail before the front breaks. 0: only the toughness is judged."),
        en("Pressure in the crack: none; that of the case on the faces of Crack Place, where the crack opens to a vessel or a pipe; or typed. It presses both faces of the crack apart."),
        en("Rings read around the front: each gives a value of its own; more of them, further out, show better whether they agree, and need more room around the crack."),
        en("Metal at the front: elastic; yielding by its stress-strain curve while the load rises, which says at which load the front breaks; or tearing slowly, by a curve J = C da^m from tests, which says at which load the crack no longer comes to rest."),
        en("The load comes and goes: the front grows in steps, each with a mesh of its own. More and smaller steps follow it better and take longer. The metal stays elastic then."),
        en("Goes on where it is pulled most: each place of the front turns to the side of the largest pull and leaves the plane of the crack. Off, a crack that wants to turn by more than 10 degrees is not followed further."),
    ],
    creates: en("Crack.n with its solution and sensors; one undo step."),
    shortcuts: NONE,
    tips: en("The crack starts flat. Temperatures that go into the static case count, also where they differ along the crack; materials that differ from place to place do not. Its outline comes from the shapes here, not from a sketch. Faces that are pressed together do not bear on each other. The mesh of the case needs parabolic elements. Compare with Hand Calculation puts the formula beside the result."),
    dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, CRACK_CASE); forms::crack::case -> kangal_analysis::structure::crack::compute_crack_on, kangal_crack::growth::follow", FILES, "Analysis::studies (analysis::Study)"),
}];
