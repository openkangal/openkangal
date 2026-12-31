// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool help of Weld Edge.

use super::{en, Dev, ToolHelp, NONE};

pub const ENTRIES: &[ToolHelp] = &[ToolHelp {
    id: "weld_edge",
    summary: en("Bevels the narrow side of a plate for a butt weld, from one side or from both, and leaves a blunt land."),
    when: en("Before two plates are welded edge to edge. Do it to both plates for a V, to one of them for a half V."),
    steps: &[
        en("Click the arrow under Modify and choose Weld Edge, then click the narrow side of the plate."),
        en("Choose whether it is bevelled from one side or from both, and type the angle and the land."),
        en("The window says how much is taken off. Press OK."),
    ],
    inputs: &[
        en("Angle of This Plate: from the straight cut. A V of 60 degrees takes 30 on each plate."),
        en("Land Left Blunt: what stays of the straight cut. Bevelled from both sides it lies in the middle."),
        en("From the Other Side: the bevel goes to the other face of the plate."),
    ],
    creates: en("A chamfer named WeldEdge.N with the sizes worked out from the thickness. Its two lengths are parameters. When the thickness of the plate changes, prepare the edge anew: the lengths stay."),
    shortcuts: NONE,
    tips: en("Which form suits which thickness is not proposed: that stands in your welding standard. The Weld of a product takes the same angle, land and gap and tells the metal. Round roots (J and U) and curved edges are not made."),
    dev: Dev {
        code: "commands::weld_edge (WeldEdge); weld_edge::worked; dress_up::chamfer",
        files: &[
            "crates/kangal-cmd-part/src/commands/weld_edge.rs",
            "crates/kangal-model/src/weld_edge.rs",
        ],
        events: "run; click_sub (a face); set_field f_weld_edge_sides (Choice), f_weld_edge_other (Bool), f_weld_edge_angle (Angle), f_weld_edge_land (Length); ok / cancel",
        data: "FeatureKind::Chamfer (TwoLengths)",
        kernel: "chamfer::chamfer_edges",
        tests: &["crates/kangal-commands/tests/part/session_weld_edge_tests.rs::a_v_takes_what_the_weld_fills"],
        notes: &["docs/design/welds.md"],
    },
}];
