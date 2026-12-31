// SPDX-License-Identifier: AGPL-3.0-or-later
//! Help of Infill.

use crate::help::{en, Dev, ToolHelp};

pub static ENTRIES: &[ToolHelp] = &[ToolHelp {
    id: "gt_infill",
    summary: en("Fills a body as a 3D printer does: thirteen patterns by density or cell size, with a skin at the sides, the top and the bottom."),
    when: en("For a printed part that shall be light and still print without support inside: a bracket with 20 % honeycomb, 1 mm walls and a 2 mm skin. The slicer then prints exactly these walls, and an analysis can use them."),
    steps: &[
        en("Click Infill; select the body to fill."),
        en("Choose the pattern under Type and set Density, or set it by Cell size. Set Wall thickness to one or two lines of your printer."),
        en("If the part is not printed along Z, click the Direction box, then a plane, a line or an axis."),
        en("Set the skins and read under Solid under the skin what density came out. Press OK."),
    ],
    inputs: &[
        en("Body: a part body or another Generative Texture result."),
        en("Type, walls along the build direction: Lines, Grid, Triangles, Triangles with hexagons, Honeycomb, Wavy, Cross. Alike in every layer, stiff along the build direction."),
        en("Type, walls in space: Cubes on their corner, Quarter cubes, Honeycomb in space. Alike strong in all directions; their cells are closed."),
        en("Type, along the outline: Rings and Spiral follow the outline of the body at every height. Good for parts that shall bend."),
        en("Type, Tree under the top: branches hold flat and gently sloping tops only. They join on the way down and lean on walls, at most 45 degrees off the build direction. The least material; it carries no load."),
        en("Set by and Density: the part of the inside that is wall, percent; the cell follows and is shown. For the tree it is the density right under a flat top. Parameter Density (0: Cell counts)."),
        en("Cell size: the distance between walls, mm; of a cross its width, of a cube its edge. Parameter Cell."),
        en("Wall thickness: walls or branches, mm. Parameter Wall."),
        en("Direction and Turn: the build direction (empty: Z), and an angle about it. Parameter Turn."),
        en("Skin at the sides, the top, the bottom: solid, mm; the top and bottom are measured along the build direction. 0 leaves that side open. Parameters SkinSide, SkinTop, SkinBottom."),
        en("Thickness: how the wall changes: not at all, along the build direction, by the distance from faces, near the skin (from Wall at the surface to Wall thickness at a depth), or from a kept field, which Lattice from Result makes of a stress."),
        en("Keep solid: as for TPMS Fill."),
    ],
    creates: en("Infill.N in the geometrical set; one undo step."),
    shortcuts: en("Double-click Infill.N in the tree to change it."),
    tips: en("Solid under the skin is counted at 60 000 places of the finished shape, so it also tells what changing walls and skins do; for the tree it is far less than the density asked for. Cells of walls in space and full skins trap powder and resin: use Lines to Cross there, leave the bottom open or add a hole. Wavy walls in all directions are TPMS Fill, struts Lattice Fill, irregular cells Voronoi Fill."),
    dev: Dev {
        code: "commands::gen_texture (GtTool::Infill), gen_texture_infill.rs; implicit::infill; kangal_implicit::infill",
        files: &[
            "crates/kangal-cmd-texture/src/commands/gen_texture_infill.rs",
            "crates/kangal-model/src/implicit/infill.rs",
            "crates/kangal-implicit/src/infill/mod.rs",
            "crates/kangal-implicit/src/infill/walls.rs",
            "crates/kangal-implicit/src/infill/outline.rs",
            "crates/kangal-implicit/src/infill/tree.rs",
        ],
        events: "run gt_infill; click (fills f_gt_input, f_gt_direction, f_gt_keep_out); set_field f_gt_type / f_gt_size_by / f_gt_density / f_gt_cell / f_gt_wall / f_gt_turn / f_gt_skin_side / f_gt_skin_top / f_gt_skin_bottom / f_gt_grade / f_gt_wall_near / f_gt_near / f_gt_keep_out / f_gt_sleeve; read f_gt_cell_used / f_gt_share_inside / f_gt_share_part; ok",
        data: "FeatureKind::Implicit(ImplicitBody { generator: Graph, graph with the member \"infill\", inputs, params, grading, keep_out })",
        kernel: "kangal_implicit::infill::{Infill, Depth, Outline, Tree} (distance to the middle of the nearest wall)",
        tests: &[
            "crates/kangal-commands/tests/texture/session_infill_tests.rs::a_block_is_filled_to_the_density_asked_for",
            "crates/kangal-implicit/src/infill/tests.rs::every_pattern_is_a_distance",
            "crates/kangal-implicit/src/infill/tests.rs::a_tree_holds_the_top_and_thins_downwards",
        ],
        notes: &["docs/design/infill.md", "docs/design/implicit-core.md"],
    },
}];
