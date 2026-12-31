// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: joining components quickly (docs/design/quick-joining.md).

use super::{en, Dev, ToolHelp, NONE};

const NOTES: &[&str] = &["docs/design/quick-joining.md", "docs/design/assembly.md"];
const FILES: &[&str] = &[
    "crates/kangal-model/src/asm_seats.rs",
    "crates/kangal-model/src/asm_constraint.rs",
    "crates/kangal-cmd-assembly/src/commands/asm_constraints.rs",
];

pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "asm_middle",
        summary: en("Keeps a component in the middle between two faces of another one."),
        when: en("For a tongue in a slot, a wheel between two cheeks, a block centred on a plate."),
        steps: &[
            en("Click Middle Constraint and select what is to lie in the middle: a face, an axis, an edge or a point."),
            en("Select the two faces of the other component; press OK, then Update."),
            en("To put middle on middle, select the other face of the first component as well."),
        ],
        inputs: &[
            en("First element; Second element and Its other face: two planar faces of one component, parallel or a wedge."),
            en("Other face of the first (optional); Orientation, between two middles."),
        ],
        creates: en("A Middle constraint (one undo step). Both middles are read from the faces at each Update: a slot made wider keeps the part centred."),
        shortcuts: NONE,
        tips: en("For a wedge the middle halves its angle."),
        dev: Dev {
            code: "commands::asm_constraints::ConstraintDialog::middle; asm_seats::middle",
            files: FILES,
            events: "run; click_sub x3 or x4; ok",
            data: "asm_constraint::ConstraintKind::Middle, three or four elements",
            kernel: "",
            tests: &["crates/kangal-commands/tests/assembly/session_quick_joining_tests.rs::a_block_stays_in_the_middle_of_a_plate"],
            notes: NOTES,
        },
    },
    ToolHelp {
        id: "asm_frame",
        summary: en("Puts an axis system of one component on an axis system of another: nothing is left free."),
        when: en("For parts drawn in place, and for connections that were given an axis system."),
        steps: &[en("Click Axis System Constraint, select the two axis systems in the tree, press OK, then Update.")],
        inputs: &[en("First element and Second element: axis systems, on two components.")],
        creates: en("A Frame constraint (one undo step): origin on origin, each axis along its like."),
        shortcuts: NONE,
        tips: en("One constraint in place of three."),
        dev: Dev {
            code: "commands::asm_constraints::ConstraintDialog::frame; asm_seats::on_frame",
            files: FILES,
            events: "run; pick_element x2; ok",
            data: "asm_constraint::ConstraintKind::Frame; asm_datum::Datum without a part",
            kernel: "",
            tests: &["crates/kangal-model/src/asm_seats.rs::a_frame_on_a_frame_leaves_nothing_free_and_never_ends_turned"],
            notes: NOTES,
        },
    },
    ToolHelp {
        id: "asm_copy_constraints",
        summary: en("Copies components with the constraints that hold them, and asks what the copy is held to."),
        when: en("For the second lever, the next bolt, one more bearing of the same kind."),
        steps: &[
            en("Select the components, then click Copy with Constraints."),
            en("The list names each element outside them once, with the constraints on it. Select what takes the place of the element marked, or press Keep the Same."),
            en("Press OK. With And another copy after OK the list is asked again for the next one."),
        ],
        inputs: &[en("Components; Held to: the list; Keep the Same; And another copy after OK; Update at OK.")],
        creates: en("New instances and new constraints with the same values, limits and formulas. Constraints between the components copied are made between the copies. A Fix is not copied. One undo step."),
        shortcuts: NONE,
        tips: en("With every partner kept the copies lie where the originals are; the note says so."),
        dev: Dev {
            code: "commands::asm_copy::CopyWithConstraints; asm_copy::{partners, takes_place, copy_with}",
            files: &["crates/kangal-model/src/asm_copy.rs", "crates/kangal-cmd-assembly/src/commands/asm_copy.rs"],
            events: "run; set_field(f_asm_copy_partners); click_sub; press(f_asm_copy_same); ok",
            data: "product::Component, asm_constraint::Constraint",
            kernel: "",
            tests: &["crates/kangal-commands/tests/assembly/session_quick_joining_tests.rs::a_bolt_is_copied_with_its_constraints"],
            notes: NOTES,
        },
    },
];
