// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library entry of Drill Through Parts (docs/design/product-cuts.md).

use super::{en, Dev, ToolHelp};

pub const ENTRIES: &[ToolHelp] = &[ToolHelp {
    id: "asm_drill",
    summary: en("Drills a hole through several parts of a product in one go, after they are put together."),
    when: en("Plates bolted together, pins set at mounting, a cover whose holes must meet those of the frame: one hole instead of one in every part file."),
    steps: &[
        en("Click the flat face where the hole begins. Click more places for more holes of the same kind, or a hole that is there already to follow it through the parts below."),
        en("Choose a screw, or None and type the diameter."),
        en("Look at the list of parts on the way and set Drilled to no for those that stay whole, such as a seal."),
        en("Press OK (Enter) or Cancel (Esc)."),
    ],
    inputs: &[
        en("Places: flat faces, the hole goes in square to them; or round holes, the drill follows their axis (From the Other End turns it). All places of one go run the same way."),
        en("For a screw and Fit: the clearance hole of the size. Thread in the last part gives that part the hole for the thread (diameter less pitch, metric coarse). Seat for the head sinks the head into the first part."),
        en("Not through the last part: a blind hole of the depth typed, measured from where the drill touches the part, with a point of 118 degrees beyond."),
        en("Parts on the way: each with its diameter, which can be typed over, and from where to where the drill goes through it. A part the rim only grazes and a hidden part begin with no."),
        en("Put the holes into the files of the parts (under More): off, only this product has the holes. On, every part gets an ordinary Hole and the product none."),
    ],
    creates: en("A Drilling.n in the tree of the product, one undo step. The files of the parts stay as they are; the view, clash checks, sections, drawings, masses and the STEP file of the product have the parts with the hole."),
    shortcuts: en("Double-click it in the tree to change it; Delete makes the parts whole again."),
    tips: en("The hole stands in the product: when a part is moved, the hole goes through another place of it, and the tree says so. OK in the dialog takes the new place as meant. Equal parts drilled alike are kept once. The list of parts counts a part with its mass before drilling; the mass of the product is that after. A hole can only go into the files when it begins square on a flat face of each part and every instance of a part has the same holes. Standard Parts takes the holes for its screws like any others."),
    dev: Dev {
        code: "commands::drill::DrillThrough; product_cuts; workspace_cuts, workspace_cuts_into_files",
        files: &[
            "crates/kangal-cmd-assembly/src/commands/drill/mod.rs",
            "crates/kangal-cmd-assembly/src/commands/drill/plan.rs",
            "crates/kangal-model/src/product_cuts/mod.rs",
            "crates/kangal-model/src/product_cuts/shape.rs",
            "crates/kangal-model/src/product_cuts/stack.rs",
            "crates/kangal-core/src/workspace_cuts.rs",
            "crates/kangal-core/src/workspace_cuts_into_files.rs",
        ],
        events: "run; click / click_sub_at; set_field f_pcut_on (Slot), f_pcut_screw, f_pcut_fit (Choice), f_pcut_diameter, f_pcut_depth (Length), f_pcut_tapped, f_pcut_head, f_pcut_blind, f_pcut_files (Bool); set_field_text f_pcut_parts[#row, #1] (yes, no), f_pcut_parts[#row, #2] (diameter); press f_pcut_turn; ok / cancel; activate a Drilling to change it",
        data: "Product::cuts: ProductCut { id, name, points, direction, targets: Vec<CutTarget { path, diameter, depth, head, at }>, screw, tapped }",
        kernel: "kangal_kernel::boolean::{subtract, intersect}; revolve; extents::along",
        tests: &[
            "crates/kangal-model/src/product_cuts/tests.rs::a_cover_and_a_frame_are_drilled_and_the_seal_is_not",
            "crates/kangal-model/src/product_cuts/tests.rs::equal_parts_drilled_alike_share_a_shape",
            "crates/kangal-commands/tests/assembly/session_drill_tests.rs::two_plates_are_drilled_and_their_files_stay",
            "crates/kangal-commands/tests/assembly/session_drill_tests.rs::the_holes_go_into_the_files_when_asked",
        ],
        notes: &["docs/design/product-cuts.md"],
    },
}];
