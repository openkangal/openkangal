// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library entry of Mould Halves (docs/design/mould-halves.md).

use super::{en, Dev, ToolHelp};

pub const ENTRIES: &[ToolHelp] = &[ToolHelp {
    id: "mould_halves",
    summary: en("Makes the cavity and the core of a mould around a body, larger by the shrinkage."),
    when: en("A part that is moulded or cast: the two blocks to be milled, which follow the part when it changes."),
    steps: &[
        en("Click the tool (MOULDS group of Manufacturing). The only body of the part is taken at once; else click the body."),
        en("Click a line, an edge, an axis or a plane for the pull when it is not z, and type the shrinkage of the material."),
        en("Choose which half makes the upright walls. The preview shows both halves, the row Volumes what they weigh in the balance."),
        en("Press OK (Enter) or Cancel (Esc)."),
    ],
    inputs: &[
        en("Body: any body with volume. It stays as it is."),
        en("Pull and The other way: the cavity goes off along it, the core against it."),
        en("Shrinkage in percent of the length in the mould, one value or one for each of x, y and z. Under More: divide by one less the shrinkage, or multiply by one more."),
        en("Upright walls: in the core, in the cavity, or parted at a height (measured along the pull from the zero of the part, in the enlarged part)."),
        en("Parting surface: in place of the flat face a surface or a plane that goes through the whole block, drawn for the part as it is; it grows with it."),
        en("Block: a box or round, with its border at the sides, above and below."),
    ],
    creates: en("Two bodies, Cavity and Core, in one undo step. Cavity begins with MouldHalves.n, Core with a Piece of it. Both follow the part; a later feature in either stays in it."),
    shortcuts: en("Double-click MouldHalves.n or the Piece to change the mould."),
    tips: en("Openings along the pull are shut by the flat face or by the surface. Only what opens is made: a face that looks the wrong way is named and refused, as an undercut or as a line at the wrong height. Moulding Check shows the faces of an undercut first. Round faces take an uneven shrinkage only when it is the same across them. A surface that leans less than five degrees against the pull rubs when the mould closes; this is not checked. No slides, ejectors, cooling or several cavities."),
    dev: Dev {
        code: "commands::mould_halves::MouldHalvesCommand; mould_halves::halves; Document::add_mould",
        files: &[
            "crates/kangal-cmd-part/src/commands/mould_halves.rs",
            "crates/kangal-model/src/mould_halves/mod.rs",
            "crates/kangal-model/src/mould_halves/making.rs",
            "crates/kangal-model/src/mould_halves/opening.rs",
            "crates/kangal-model/src/pieces.rs",
        ],
        events: "run; click (SelFilter::BodyNode, Direction, Wireframe); set_field f_mould_body, f_mould_pull, f_mould_surface (Slot), f_mould_flip, f_mould_each (Bool), f_mould_shrink, f_mould_shrink_x, f_mould_shrink_y, f_mould_shrink_z (Number), f_mould_walls, f_mould_block, f_mould_factor (Choice), f_mould_height, f_mould_side, f_mould_above, f_mould_below (Length); ok / cancel; activate to redefine",
        data: "FeatureKind::MouldHalves(MouldHalves { body, pull, reversed, shrinkage, times, walls, height, surface, round, side, above, below }); FeatureKind::Piece { of, behind: [0] }",
        kernel: "kangal_kernel::boolean::{subtract, split::split}; gsd_wire::reflect_lines; extents::{along, faces_along}; Solid::scaled",
        tests: &[
            "crates/kangal-model/src/mould_halves/tests.rs::the_walls_of_a_box_go_where_they_are_asked",
            "crates/kangal-model/src/mould_halves/tests.rs::a_ball_is_parted_at_its_middle",
            "crates/kangal-model/src/mould_halves/tests.rs::a_hole_across_the_pull_is_refused",
            "crates/kangal-commands/tests/part/session_mould_halves_tests.rs::a_mould_follows_its_part",
        ],
        notes: &["docs/design/mould-halves.md", "docs/adr/0013-several-bodies.md"],
    },
}];
