// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Winding, Curing and Cured Corner studies in the window: their commands, words
//! and icons.

use super::{corner, curing, winding};
use crate::analysis::{CURED_CORNER, CURING, WINDING};
use crate::engines::Engine;
use crate::forms::{study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

/// They have no loads, so no group is made.
const GROUP: &str = "tb_ana_cases";

pub(in crate::forms) static WINDING_WINDOW: Window = Window {
    form: &WINDING,
    engine: Engine::Solutions(winding::compute),
    entries: None,
    create: |_| study(&WINDING),
    loads: &[],
    group: GROUP,
    texts: WINDING_TEXT,
    help: WINDING_HELP,
    icons: &[("ana_case_winding", WINDING_ICON)],
};

pub(in crate::forms) static CURING_WINDOW: Window = Window {
    form: &CURING,
    engine: Engine::Solutions(curing::compute),
    entries: None,
    create: |_| study(&CURING),
    loads: &[],
    group: GROUP,
    texts: CURING_TEXT,
    help: CURING_HELP,
    icons: &[("ana_case_curing", CURING_ICON)],
};

pub(in crate::forms) static CORNER_WINDOW: Window = Window {
    form: &CURED_CORNER,
    engine: Engine::Solutions(corner::compute),
    entries: None,
    create: |_| study(&CURED_CORNER),
    loads: &[],
    group: GROUP,
    texts: CORNER_TEXT,
    help: CORNER_HELP,
    icons: &[("ana_case_cured_corner", CORNER_ICON)],
};

/// A vessel with a fibre round it.
const WINDING_ICON: &[Stroke] = &[
    Stroke::Closed(
        Plain,
        &[
            (0.24, 0.26),
            (0.76, 0.26),
            (0.92, 0.5),
            (0.76, 0.74),
            (0.24, 0.74),
            (0.08, 0.5),
        ],
    ),
    Stroke::Line(Accent, &[(0.22, 0.74), (0.46, 0.26)]),
    Stroke::Line(Accent, &[(0.4, 0.74), (0.64, 0.26)]),
    Stroke::Line(Accent, &[(0.58, 0.74), (0.8, 0.28)]),
];

/// Layers with heat inside.
const CURING_ICON: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.12, 0.3), (0.88, 0.3)]),
    Stroke::Line(Plain, &[(0.12, 0.7), (0.88, 0.7)]),
    Stroke::Line(
        Accent,
        &[
            (0.12, 0.64),
            (0.3, 0.6),
            (0.42, 0.42),
            (0.5, 0.38),
            (0.58, 0.42),
            (0.7, 0.6),
            (0.88, 0.64),
        ],
    ),
];

/// A corner, and the same closed a little.
const CORNER_ICON: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.2, 0.12), (0.2, 0.8), (0.88, 0.8)]),
    Stroke::Line(Accent, &[(0.32, 0.14), (0.2, 0.8), (0.86, 0.68)]),
];

const WINDING_TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_winding", "Winding", ""),
    (
        "prompt_ana_case_winding",
        "Type the body, the opening and the band, then OK",
        "",
    ),
    (
        "map_ask_winding",
        "How do fibres wound on a vessel lie, and how thick do they get?",
        "",
    ),
    ("f_ana_winding_radius", "Radius of the cylinder", ""),
    ("f_ana_winding_length", "Length of the cylinder", ""),
    ("f_ana_winding_ends", "The ends are", ""),
    ("ana_winding_ball", "half balls", ""),
    ("ana_winding_ellipse", "half ellipses", ""),
    ("ana_winding_flat", "flat", ""),
    ("f_ana_winding_high", "Height of an end", ""),
    ("f_ana_winding_opening", "Radius of the opening", ""),
    (
        "f_ana_winding_other",
        "Radius of the other opening (0: alike)",
        "",
    ),
    ("f_ana_winding_band", "Width of the band", ""),
    (
        "f_ana_winding_layer",
        "Thickness on the cylinder, both ways together",
        "",
    ),
    (
        "f_ana_winding_pressure",
        "Pressure inside (0: no first size)",
        "",
    ),
    (
        "f_ana_winding_strength",
        "Strength of the layer along its fibres",
        "",
    ),
    ("f_ana_winding_patterns", "Patterns", ""),
    ("ana_col_winding_bands", "Bands", ""),
    ("ana_col_winding_steps", "Bands on by circuit", ""),
    ("ana_col_winding_beside", "Beside after circuits", ""),
    ("ana_col_winding_more", "Degrees to add by circuit", ""),
    ("ana_col_winding_overlap", "Overlap in %", ""),
    ("f_ana_winding_by_radius", "By the radius", ""),
    ("ana_col_winding_radius", "Radius", ""),
    ("ana_col_winding_angle", "Angle in degrees", ""),
    ("ana_col_winding_thick", "Thickness", ""),
    (
        "f_ana_winding_thickness_chart",
        "Thickness of the layer",
        "",
    ),
    ("f_ana_winding_angle_chart", "Angle to the meridian", ""),
    ("ana_axis_winding_radius", "Radius", ""),
    ("ana_axis_winding_thick", "Thickness", ""),
    ("ana_axis_winding_angle", "Angle in degrees", ""),
    ("ana_winding_angle", "Angle on the cylinder in degrees", ""),
    ("ana_winding_thickest", "Largest thickness of the layer", ""),
    ("ana_winding_bands", "Bands side by side", ""),
    (
        "ana_winding_helical",
        "Layers over the ends, first size",
        "",
    ),
    ("ana_winding_hoop", "Hoop layers, first size", ""),
];

const CURING_TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_curing", "Curing", ""),
    (
        "prompt_ana_case_curing",
        "Type the laminate, the resin and the oven, then OK",
        "",
    ),
    (
        "map_ask_curing",
        "How hot does a laminate get inside while it cures?",
        "",
    ),
    ("f_ana_curing_thickness", "Thickness of the laminate", ""),
    ("f_ana_curing_fibres", "Fibres in % of the volume", ""),
    ("f_ana_curing_density", "Density of the laminate", ""),
    (
        "f_ana_curing_capacity",
        "Heat capacity of the laminate in J/(kg K)",
        "",
    ),
    (
        "f_ana_curing_conducts",
        "Conductivity through it in W/(m K)",
        "",
    ),
    ("f_ana_curing_resin_density", "Density of the resin", ""),
    (
        "f_ana_curing_heat",
        "Heat of the reaction in kJ/kg of resin",
        "",
    ),
    ("f_ana_curing_law", "The resin cures as", ""),
    ("ana_curing_epoxy", "the epoxy 3501-6", ""),
    ("ana_curing_typed", "(k1 + k2 q^m) (1 - q)^n, typed", ""),
    ("f_ana_curing_a1", "A1 in 1/s", ""),
    ("f_ana_curing_e1", "E1 in kJ/mol", ""),
    ("f_ana_curing_a2", "A2 in 1/s", ""),
    ("f_ana_curing_e2", "E2 in kJ/mol", ""),
    ("f_ana_curing_m", "Exponent m", ""),
    ("f_ana_curing_n", "Exponent n", ""),
    ("f_ana_curing_room", "Room", ""),
    (
        "f_ana_curing_rate",
        "The oven warms and cools by K a minute",
        "",
    ),
    ("f_ana_curing_warm_one", "First hold at", ""),
    ("f_ana_curing_hold_one", "First hold for", ""),
    ("f_ana_curing_hold_two", "Second hold for (0: none)", ""),
    ("f_ana_curing_warm_two", "Second hold at", ""),
    ("f_ana_curing_glass_raw", "Glass point of the raw resin", ""),
    (
        "f_ana_curing_glass_cured",
        "Glass point of the cured resin",
        "",
    ),
    (
        "f_ana_curing_glass_bend",
        "Bend between the two (0 to 1)",
        "",
    ),
    ("f_ana_curing_warmth_chart", "Temperatures", ""),
    ("f_ana_curing_cured_chart", "Cured", ""),
    ("ana_axis_curing_time", "Time", ""),
    ("ana_axis_curing_warmth", "Temperature", ""),
    ("ana_axis_curing_cured", "Cured in %", ""),
    ("ana_curing_above", "Middle over the oven at most", ""),
    ("ana_curing_hottest", "Hottest in the middle", ""),
    ("ana_curing_cured", "Cured at the end in %", ""),
    ("ana_curing_sets_at", "Temperature at which it sets", ""),
    ("ana_curing_sets_when", "Time when it sets", ""),
];

const CORNER_TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_cured_corner", "Cured Corner", ""),
    (
        "prompt_ana_case_cured_corner",
        "Type the corner and how the laminate shrinks, then OK",
        "",
    ),
    (
        "map_ask_cured_corner",
        "By how much does the corner of a laminate close, and what tool makes up for it?",
        "",
    ),
    (
        "f_ana_corner_inside",
        "Degrees between the walls, as drawn",
        "",
    ),
    (
        "f_ana_corner_along",
        "Expansion along the bend in 1e-6/K",
        "",
    ),
    (
        "f_ana_corner_through",
        "Expansion through the wall in 1e-6/K",
        "",
    ),
    ("f_ana_corner_sets_at", "It keeps its shape from", ""),
    ("f_ana_corner_used_at", "Used at", ""),
    ("f_ana_corner_shrinks", "Shrinking after that", ""),
    ("ana_corner_shrinks_not", "not counted", ""),
    ("ana_corner_shrinks_resin", "from that of the resin", ""),
    ("ana_corner_shrinks_ply", "of the laminate, typed", ""),
    ("f_ana_corner_lost", "The resin loses % of its volume", ""),
    ("f_ana_corner_fibres", "Fibres in % of the volume", ""),
    (
        "f_ana_corner_fibre_young",
        "Young's modulus of the fibre",
        "",
    ),
    (
        "f_ana_corner_resin_young",
        "Young's modulus of the resin",
        "",
    ),
    ("f_ana_corner_lost_along", "Shorter along the bend by %", ""),
    (
        "f_ana_corner_lost_through",
        "Thinner through the wall by %",
        "",
    ),
    ("ana_corner_closes", "Closes by degrees", ""),
    ("ana_corner_becomes", "Inside angle it gets, degrees", ""),
    ("ana_corner_tool", "Inside angle of the tool, degrees", ""),
    ("ana_corner_by_heat", "Of that by cooling, degrees", ""),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/wound/mod.rs",
    "crates/kangal-cmd-analysis/src/forms/wound/mod.rs",
    "crates/kangal-wound/src/lib.rs",
];

const WINDING_HELP: &[ToolHelp] = &[ToolHelp {
    id: "ana_case_winding",
    summary: en("Adds a study of numbers: how a layer wound over a cylinder and its ends lies, how thick it gets toward the openings, and with how many bands it closes."),
    when: en("For pressure vessels, tubes and rollers of wound fibres, before the winding machine is set up and before the plies are drawn."),
    steps: &[en("Click Winding, type the body, the opening and the band, and click OK."), en("Click Compute. The charts show thickness and angle by the radius, the table the patterns that fill the body.")],
    inputs: &[en("Radius and length of the cylinder, and the ends: half balls, half ellipses of a height, or flat."), en("Radius of the opening: the band touches it with its edge and turns round there. An other opening that is not alike is refused, with the friction the fibre would need to go from one to the other."), en("Width of the band: of all fibres laid at once."), en("Thickness on the cylinder: of the layer with both signs of its angle."), en("Pressure inside: with it a first size of the layers over the ends and of the hoop layers, by the fibres alone.")],
    creates: en("Winding.n with its solution and sensors; one undo step."),
    shortcuts: NONE,
    tips: en("The opening decides the angle; it cannot be chosen apart without friction. To compute the vessel, draw it with a Layup, and take The plies are wound on a round body in a Thin Part study. Add the degrees of the pattern where the fibre turns, or change the length a little."),
    dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form); forms::wound::winding", FILES, "Analysis::studies (analysis::Study)"),
}];

const CURING_HELP: &[ToolHelp] = &[ToolHelp {
    id: "ana_case_curing",
    summary: en("Adds a study of numbers: how warm a laminate gets inside while its resin cures, how far it cures, and when it sets."),
    when: en("For thick laminates, whose own heat can burn them, and to find the temperature from which corners close."),
    steps: &[en("Click Curing, type the laminate, the resin and the oven, and click OK."), en("Click Compute, and look whether the middle passes the oven by more than 10 K.")],
    inputs: &[en("Thickness, share of fibres, density, heat capacity and conductivity through the laminate."), en("Heat of the reaction, for each kg of resin: from the maker or a test; the one that stands there is an example."), en("The law of the cure: the epoxy 3501-6, or typed numbers A in 1/s and E in kJ/mol."), en("The oven: from the room up at an even rate, one or two holds, and back."), en("Glass points of the raw and of the cured resin, and the bend between them, from a test.")],
    creates: en("Curing.n with its solution and sensors; one undo step."),
    shortcuts: NONE,
    tips: en("Heat goes through the thickness only, and both faces follow the oven. Resin that flows away, voids and stresses while it cures are not in it."),
    dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form); forms::wound::curing", FILES, "Analysis::studies (analysis::Study)"),
}];

const CORNER_HELP: &[ToolHelp] = &[ToolHelp {
    id: "ana_case_cured_corner",
    summary: en("Adds a study of numbers: by how much the corner of a laminate closes when it cools and shrinks, and the angle of the tool that makes up for it."),
    when: en("For angles, channels and ribs of composite, before their tool is cut."),
    steps: &[en("Click Cured Corner, type the angle, the expansions and the temperatures, and click OK."), en("Click Compute: the inside angle of the tool stands in the result.")],
    inputs: &[en("Degrees between the walls: the inside angle as drawn."), en("Expansion along the bend and through the wall: the first is small with fibres round the bend, the second mostly that of the resin."), en("It keeps its shape from: the temperature at which it sets, which a Curing study tells."), en("Shrinking after that: from the volume the resin still loses, or typed for the laminate.")],
    creates: en("Cured Corner.n with its solution and sensors; one undo step."),
    shortcuts: NONE,
    tips: en("What counts is the angle the wall turns, 180 degrees less the inside angle: a wide corner closes less. The strains of a ply with fibres round the bend stand for the laminate. In a drawn solid with its Layup, Plies in Body gives the same when its materials shrink and it is cooled; one with plies in several directions shrinks more through the wall."),
    dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form); forms::wound::corner", FILES, "Analysis::studies (analysis::Study)"),
}];
