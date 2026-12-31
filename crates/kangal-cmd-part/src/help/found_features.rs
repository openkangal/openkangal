// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool help of module `found_features`.

use super::{en, Dev, ToolHelp};

#[rustfmt::skip]
pub const ENTRIES: &[ToolHelp] = &[ToolHelp {
    id: "found_features",
    summary: en("Finds the holes, pockets, bosses, rounds and chamfers of a solid without a history, and makes those you choose ordinary features again, on a plain solid."),
    when: en("For a solid read from a file whose holes, pockets or rounds are to be changed by their sizes. To change one width or one bore alone, Move Face is quicker. To simplify a solid, use Small Detail."),
    steps: &[
        en("Put the body to look at in work and click Find Features."),
        en("Click Find. Each find is taken out of the solid and made again; it counts only when the solid is then the same, face by face."),
        en("Click rows, or faces in the view, to mark what becomes a feature. All proved rows are marked at first."),
        en("Click OK. A new body holds the plain solid and the features; the old body is hidden."),
    ],
    inputs: &[
        en("Rounds and Chamfers Up to: the largest radius or width looked for. Proposed: a quarter of the smallest side; larger rounds belong to the outline."),
        en("Holes, Pockets and Bosses, Rounds and Chamfers: off takes a kind out of the list; it stays faces of the solid."),
        en("Found: kind, count and sizes. A row that stays says why; it cannot be marked. Holes alike on one face, and rounds or chamfers of one size, are one row and one feature, so that one value changes them all."),
        en("All, or None: marks every proved row, or none when all are marked."),
    ],
    creates: en("A body with an imported solid named Solid.N and, above it, Hole, Pocket, Pad, Edge Fillet and Chamfer features with hidden sketches. The body looked at is kept and hidden. One undo step."),
    shortcuts: en("Each feature is changed by a double-click in the tree, like any other."),
    tips: en("This is one way the solid can be drawn, not the way it was drawn. Threads are never guessed: a bore as wide as a tap drill stays a plain hole. Leaning holes, leaning walls, outlines on curved faces, free-form outlines, rounds of a changing radius and pockets open to the side stay faces of the solid. The sketches have no dimensions; add those you need. What stood on the old body, such as constraints and drawings, still names the old one."),
    dev: Dev {
        code: "commands::found_features (FoundFeaturesCommand); found (find, make); kernel detail (find_features, read_bore, read_prism, read_cut, is_same)",
        files: &[
            "crates/kangal-cmd-part/src/commands/found_features.rs",
            "crates/kangal-model/src/found/mod.rs",
            "crates/kangal-model/src/found/plan.rs",
            "crates/kangal-model/src/found/place.rs",
            "crates/kangal-kernel/src/detail/bore.rs",
            "crates/kangal-kernel/src/detail/raised.rs",
            "crates/kangal-kernel/src/detail/equal.rs",
        ],
        events: "run; set_field f_found_round (Length); press f_found_find; select_row f_found_list; click_sub; set_field f_found_holes / f_found_outlines / f_found_edges (Bool); press f_found_all; ok / cancel",
        data: "FeatureKind::{DatumSolid, Sketch, Hole, Pad, Pocket, EdgeFillet, Chamfer} in a new body",
        kernel: "kangal_kernel::detail::find_features; kangal_kernel::defeature::remove_faces",
        tests: &[
            "crates/kangal-model/src/found/tests.rs::the_features_give_the_solid_again_and_can_be_changed",
            "crates/kangal-commands/tests/part/session_found_features_tests.rs::a_read_block_gets_its_holes_back",
        ],
        notes: &["docs/design/found-features.md", "docs/design/small-detail.md"],
    },
}];
