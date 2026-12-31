// SPDX-License-Identifier: AGPL-3.0-or-later
//! Thin Part study in the window: its command, words, help and icon.

use super::bodies::entries;
use super::ThinEngine;
use crate::analysis::THIN;
use crate::engines::Engine;
use crate::forms::{load, study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &THIN,
    engine: Engine::Own(&ThinEngine),
    entries: Some(entries),
    create: |_| study(&THIN),
    loads: &[|_| load(THIN.loads[0])],
    group: "tb_ana_thin_walls",
    texts: TEXT,
    help: HELP,
    icons: &[("ana_case_thin_part", CASE), ("ana_chosen_wall", CHOSEN)],
};

/// A bent sheet with the line in the middle of its wall.
const CASE: &[Stroke] = &[
    Stroke::Closed(
        Plain,
        &[
            (0.1, 0.1),
            (0.28, 0.1),
            (0.28, 0.7),
            (0.9, 0.7),
            (0.9, 0.88),
            (0.1, 0.88),
        ],
    ),
    Stroke::Line(Accent, &[(0.19, 0.1), (0.19, 0.79), (0.9, 0.79)]),
    Stroke::Dot(Accent, (0.19, 0.44), 0.04),
    Stroke::Dot(Accent, (0.55, 0.79), 0.04),
];

/// The part, a wall of it picked, and its thickness.
const CHOSEN: &[Stroke] = &[
    Stroke::Closed(
        Plain,
        &[
            (0.08, 0.5),
            (0.36, 0.5),
            (0.36, 0.26),
            (0.64, 0.26),
            (0.64, 0.5),
            (0.92, 0.5),
            (0.92, 0.66),
            (0.08, 0.66),
        ],
    ),
    Stroke::Line(Accent, &[(0.08, 0.66), (0.92, 0.66)]),
    Stroke::Arrow(Accent, (0.5, 0.92), (0.5, 0.7)),
    Stroke::Arrow(Accent, (0.5, 0.06), (0.5, 0.24)),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_thin_part", "Thin Part", ""),
    (
        "prompt_ana_case_thin_part",
        "Say what to look for in the part of thin walls, then OK",
        "",
    ),
    (
        "map_ask_thin_part",
        "How does a part of thin walls, such as sheet metal, bear its loads?",
        "",
    ),
    ("f_ana_thin_bodies", "Bodies", ""),
    ("f_ana_thin_taken", "Computed as", ""),
    ("ana_thin_as_wall", "Walls", ""),
    ("ana_thin_as_bar", "Bar", ""),
    ("ana_thin_as_solid", "Solid", ""),
    (
        "f_ana_thin_joint",
        "Width of its joint to a solid (0: as thick as the wall)",
        "",
    ),
    ("f_ana_thin_taken_as", "Bodies as computed", ""),
    ("ana_col_thin_taken", "Computed as", ""),
    ("f_ana_thin_cells", "Elements", ""),
    ("ana_thin_quads", "Four corners where they fit", ""),
    ("ana_thin_triangles", "Triangles only", ""),
    (
        "f_ana_thin_gap",
        "Bonds between walls go over gaps up to",
        "",
    ),
    ("tb_ana_thin_walls", "Thin Walls", ""),
    ("ana_chosen_wall", "Chosen Wall", ""),
    ("err_ana_no_thin_case", "Add a Thin Part study first", ""),
    ("f_ana_wall_thickness", "Thickness", ""),
    ("ana_wall_found", "Found on the part", ""),
    ("ana_wall_everywhere", "Read at every place", ""),
    ("ana_wall_typed", "Typed", ""),
    ("ana_wall_table", "By a table over place", ""),
    ("f_ana_wall_thick", "Thickness of the wall", ""),
    ("f_ana_wall_along", "Place along", ""),
    ("f_ana_wall_rows", "Table: place mm, thickness mm", ""),
    ("ana_axis_wall_place", "Place", ""),
    ("ana_axis_wall_thick", "Thickness", ""),
    ("f_ana_wall_lies", "Its middle lies", ""),
    ("ana_wall_middle", "In the middle of the wall as drawn", ""),
    ("ana_wall_under", "So that the picked side stays", ""),
    ("ana_wall_off", "As deep under the picked side as typed", ""),
    ("f_ana_wall_by", "Depth of the middle under the picked side", ""),
    ("ana_wall_thickness", "Wall thickness", ""),
    ("ana_colour_warp", "Warp", ""),
    ("ana_colour_bend", "Bend within the element", ""),
    ("ana_colour_slender", "Shortest side over the thickness", ""),
    (
        "ana_walls_elements",
        "{} with four corners, {} with three",
        "",
    ),
    (
        "ana_walls_apart",
        "The walls of {} fall into {} pieces that do not hold together",
        "",
    ),
    (
        "ana_walls_torn",
        "{} sides, drawn red, end just before another wall without meeting it: make the elements there smaller, or change the part so that the walls touch",
        "",
    ),
    ("f_ana_thin_walls", "Walls found", ""),
    ("ana_col_thin_body", "Body", ""),
    ("ana_col_thinnest", "Thinnest", ""),
    ("ana_col_thickest", "Thickest", ""),
    ("ana_col_thin_elements", "Elements", ""),
    ("ana_col_thin_volume", "Of the volume, %", ""),
    ("f_ana_thin_made_of", "Walls are of", ""),
    ("ana_thin_of_material", "The material of the part", ""),
    ("ana_thin_of_layup", "The plies of its Layup", ""),
    ("f_ana_thin_draped", "Directions of the draped cloth", ""),
    (
        "f_ana_thin_wound",
        "The plies are wound on a round body",
        "",
    ),
    ("f_ana_thin_opening", "Radius of the opening", ""),
    ("f_ana_thin_band", "Width of the band", ""),
    ("f_ana_thin_criterion", "Plies fail by", ""),
    ("ana_plies_puck", "Puck", ""),
    ("ana_plies_hashin", "Hashin", ""),
    ("ana_plies_tsai_wu", "Tsai-Wu", ""),
    ("ana_plies_tsai_hill", "Tsai-Hill", ""),
    ("ana_plies_stress", "Largest stress", ""),
    ("ana_plies_strain", "Largest strain", ""),
    ("ana_plies_larc03", "LaRC03", ""),
    (
        "ana_plies_larc03_held",
        "LaRC03, thin layers held by their neighbours",
        "",
    ),
    (
        "f_ana_thin_bends",
        "Bends of sheet metal as they were made",
        "",
    ),
    ("f_ana_thin_every", "Show what every criterion says", ""),
    ("f_ana_thin_criteria", "Plies by every criterion", ""),
    ("ana_col_criterion", "Judged by", ""),
    ("f_ana_far_yields", "Walls yield", ""),
    ("f_ana_far_points", "Places through the thickness", ""),
    ("f_ana_far_cloth", "Walls only pull (cloth, foil)", ""),
    ("ana_far_plastic", "Largest plastic strain, %", ""),
    ("f_ana_thin_warmer", "Warmer than when cured (K)", ""),
    ("ana_ply_reserve", "Reserve of the weakest ply", ""),
    ("f_ana_thin_plies", "Weakest plies", ""),
    ("ana_col_ply", "Ply", ""),
    ("ana_col_ply_by", "Gives way by", ""),
    ("ana_col_at_x", "At X", ""),
    ("ana_col_at_y", "At Y", ""),
    ("ana_col_at_z", "At Z", ""),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/thin.rs",
    "crates/kangal-cmd-analysis/src/forms/thin/mod.rs",
    "crates/kangal-analysis/src/thin/mod.rs",
    "crates/kangal-analysis/src/thin/mixed/mod.rs",
    "crates/kangal-midsurface/src/lib.rs",
    "crates/kangal-midsurface/src/chosen.rs",
    "crates/kangal-model/src/analysis/forms/chosen_wall.rs",
    "crates/kangal-cmd-analysis/src/forms/thin/chosen.rs",
    "crates/kangal-shell/src/lib.rs",
    "crates/kangal-shell/src/far/mod.rs",
];

const HELP: &[ToolHelp] = &[CASE_HELP, CHOSEN_HELP];

const CASE_HELP: ToolHelp = ToolHelp {
    id: "ana_case_thin_part",
    summary: en("Adds a case for parts of thin walls: it finds the middle of the walls and their thickness on the solid and computes them as shells. Bodies beside them can be bars or stay solids. Of a composite part it takes the layered skins as shells and tells their reserve against failure."),
    when: en("For sheet metal, covers, housings, ribs and welded plates. A solid mesh of a thin wall needs very many small elements to bend rightly; a shell needs few."),
    steps: &[
        en("Click Thin Part, choose what to look for, and click OK."),
        en("Hold and load the faces of the solid as in every other case, or copy that from a static case."),
        en("Click Compute, then check the walls that were found: the table of the walls, and the picture Wall thickness."),
    ],
    inputs: &[
        en("Look for: stresses and displacements, natural frequencies, or how many times the loads can grow until the part buckles."),
        en("Number of frequencies, or of load factors: the lowest ones."),
        en("Bodies: choose one, then what it is computed as. Walls: a shell in the middle of its walls. Bar: a beam along its axis with the section of the body; it may be bent or tapered when it is slender and ends square to its line. Solid: elements in its volume, for thick blocks beside thin walls, with the size and order from Mesh."),
        en("Width of its joint to a solid: how wide the end of a wall is held where it is bonded to a solid. 0 takes the thickness of the wall; a fillet weld on both sides is wider."),
        en("Elements: with four corners where they fit; triangles only for comparison."),
        en("Walls are of: the material of the part, or the plies of its Layup. With plies the elements lie on the surface of the layup, each with the layers over it, and the part needs no material. Such a body may hold nothing but the plies of one Layup. A body without a layup keeps its material."),
        en("With plies: Directions of the draped cloth takes the way the fibres really lie, else every ply keeps its angle. Plies fail by says what the reserve is judged by: the factor on the loads at which the first ply gives way; the picture Reserve of the weakest ply shows it over the part, the table names the ply and the place. Layers that come apart, the shear of a core and the faces of a sandwich are judged beside it; when a strength for them is missing, the case says before and after that this was not judged. Criteria for fibres one way do not hold for cloth: it is judged by its largest stress then. Cloth that is sheared as it is laid is computed with its threads as they lie. Show what every criterion says adds a table of all of them: it takes longer, and the smallest of them is no truth. Warmer than when cured is below 0 for a part cooled after hardening; the stresses this leaves do not grow with the loads."),
        en("Bonds between walls go over gaps up to: 0 joins what touches. More bridges a gap between bodies that are bonded, such as the root gap of a weld, by a stiff arm; what lies in the gap has no stiffness or weight of its own."),
        en("The plies are wound on a round body: angle and thickness then come from the winding, not from the Layup. Radius of the opening is where the band turns round, Width of the band that of all the fibres laid at once. Plies at 90 degrees lie round the cylinder alone, all others go over the ends both ways. Cut the body at the opening, and give it six elements or more over two widths of the band there."),
        en("Bends far: the loads grow in steps and the part is followed as it turns and moves by any amount; pressure stays square to the walls. Take it for covers, springs and tapes that move further than half their thickness, and for parts that snap to another shape. Largest step is the largest part of the loads a step may take: smaller ones follow a snap more closely."),
        en("With Bends far, Walls yield follows the stress-strain curve of the material at several places through the thickness (5 is usual, 3 to 9). Walls only pull is for cloth and foil: where they would be pressed they fold. Bodies as bars or solids are refused with it."),
        en("Bends of sheet metal as they were made: a bend counts with the wall that is left when the sheet is stretched round it, from its radius and K factor. With Walls yield the metal there starts from the strain the bending gave it, more at the skins than in the middle, so it yields later than the flat sheet. The stress that bending leaves behind is not counted. A bend chosen by hand in Chosen Wall keeps what was chosen."),
        en("The size of the elements comes from Mesh. Two or three times the wall thickness is fine enough for most parts."),
    ],
    creates: en("Thin Part.n with its restraints, loads, solution and sensors; one undo step."),
    shortcuts: NONE,
    tips: en("Several bodies that are bonded are computed together, each with its own thickness and material; contacts, bolts and springs need a static case. A body that is not thin everywhere is refused with its thick faces counted: say with Chosen Wall which faces are walls, compute that body as a solid, or split the thick region off as a body of its own that is computed as a solid and bonded. Mesh Quality and Make Mesh show the walls before the study is computed. The picture Wall thickness is 0 on bars and solids. Beside a joint of two kinds the stress is that of the joint, not of the part: read it one thickness away. Hold and load the large faces or the narrow ends of a wall; the short faces at rounds carry nothing. Of a body laid from plies these are the faces under and over the plies and the ends at the rim, not the small ends of single plies inside it: Compute names such faces before it makes a mesh. A pressure is the same all over its faces here; use several loads where it differs. The estimated error is that of the mesh, in per cent and in the energy norm; above 10 the study says itself that its elements are too large. It does not say that the walls move too far for a linear study. A thin curved wall buckles in truth far below the factor computed."),
    dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, THIN); forms::thin -> kangal_analysis::thin::{mesh_thin, compute_thin_parts, compute_thin_parts_modes, compute_thin_parts_buckling, compute_thin_far}", FILES, "Analysis::studies (analysis::Study)"),
};

const CHOSEN_HELP: ToolHelp = ToolHelp {
    id: "ana_chosen_wall",
    summary: en("Says of a wall of a Thin Part study which side leads, how thick it counts and where its middle lies, instead of leaving it to be found."),
    when: en("When a part is refused because it is not thin everywhere, when a boss or a pad makes a sheet thicker in places, or to try another thickness without changing the drawing."),
    steps: &[
        en("Click Chosen Wall in a Thin Part study, then the faces on one side of the wall."),
        en("Choose where its thickness comes from and where its middle lies, and click OK."),
        en("Click Mesh Quality and choose Wall thickness as colours to see the outcome before the study is computed."),
    ],
    inputs: &[
        en("Supports (selection box): the faces of one side. They lead, however narrow they are; the faces across follow. A face can be in one Chosen Wall only."),
        en("Thickness, found on the part: the usual one of the face, as for every wall. Read at every place: the way through the material behind each element, so that a sheet with a pad is thicker there; the picked side stays where it is and the middle moves."),
        en("Thickness, typed: this one everywhere. By a table: rows of place along X, Y or Z of the part and thickness there, straight between them."),
        en("Its middle lies: in the middle of the wall as drawn; so that the picked side stays and the wall grows to the other one; or as deep under the picked side as typed, below 0 above it."),
    ],
    creates: en("Chosen Wall.n in the loads of the case; one undo step."),
    shortcuts: NONE,
    tips: en("The mesh lies in the middle of the wall as drawn, and loads and restraints at its ends act on the middle of the wall as chosen. Typed thicknesses change stiffness and weight, not the drawing: the notes of the study name them. A pad less than twice as wide as it is thick is no sheet: split it off and compute it as a solid."),
    dev: dev("commands::analysis_supports::OnFaces (Load::Form, CHOSEN_WALL); forms::thin::chosen -> kangal_midsurface::Chosen", FILES, "Study::loads (analysis::Load::Form)"),
};
