// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool help of Small Detail (module `part_design`).

use super::{en, Dev, ToolHelp};

pub const ENTRIES: &[ToolHelp] = &[ToolHelp {
    id: "small_detail",
    summary: en("Lists the holes, pockets, bosses, letters, rounds, chamfers and slivers of a body below a size, and takes those you choose away together."),
    when: en("To make a part simpler for a drawing, a mould or another program, or to clean an imported solid without a history. For an analysis alone use Small Detail there: the part then keeps its shape."),
    steps: &[
        en("Click Small Detail. The body in work is looked at."),
        en("Type the size up to which detail goes. The list shows what there is; what is marked goes. Click a row, or a face in the view, to mark it or to take the mark off; All go marks everything. Only slivers are marked at first."),
        en("Show what is left computes the body without it and tells the change of its volume. Click OK."),
    ],
    inputs: &[
        en("Not larger than: the diameter of a hole, the radius of a round, the width of a chamfer, the middle side of anything else. Proposed: a sixteenth of the longest side."),
        en("Holes, Pockets, Bosses, Rounds, Chamfers, Slivers: off leaves a kind out of the list, and it stays."),
        en("All go, or all stay: marks every row, or none when all are marked."),
        en("Zoom to it: the view goes to the row clicked last."),
    ],
    creates: en("Remove Face features under the body: one for all detail that goes together, another for what can only go after it. One undo step."),
    shortcuts: en("Each Remove Face is changed by a double-click in the tree."),
    tips: en("What cannot be healed over (a free-form face beside it, faces around it that never meet) is marked with the reason and stays; OK again takes the rest. Edges much shorter than the size that belong to no detail are counted, not removed. Rounds of a changing radius and threads shown only as a mark are not listed. Later features keep the faces they stand on, except those that went."),
    dev: Dev {
        code: "commands::small_detail_part (SmallDetailCommand); commands::small_detail (SmallDetail); detail (find, take_away)",
        files: &[
            "crates/kangal-cmd-part/src/commands/small_detail_part.rs",
            "crates/kangal-cmd-base/src/commands/small_detail.rs",
            "crates/kangal-model/src/detail.rs",
            "crates/kangal-kernel/src/detail/mod.rs",
        ],
        events: "run; select_row f_detail_list; click_sub; set_field f_detail_below / f_detail_holes ...; press f_detail_all / f_detail_show / f_detail_try; ok / cancel",
        data: "FeatureKind::RemoveFace(RemoveFace), one for each step",
        kernel: "kangal_kernel::detail::find; kangal_kernel::defeature::remove_faces",
        tests: &[
            "crates/kangal-commands/tests/part/session_small_detail_tests.rs::the_small_hole_goes_and_the_large_one_stays",
            "crates/kangal-commands/tests/part/session_small_detail_tests.rs::what_is_kept_stays_and_nothing_chosen_is_refused",
        ],
        notes: &["docs/design/small-detail.md", "docs/design/remove-face.md"],
    },
}];
