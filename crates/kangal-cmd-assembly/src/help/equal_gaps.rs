// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library entry of Equal Gaps (docs/design/assembly.md, "Equal Gaps").

use super::{en, Dev, ToolHelp, NONE};

pub const ENTRIES: &[ToolHelp] = &[ToolHelp {
    id: "asm_equal_gaps",
    summary: en("Moves components in a row until the gaps between them are alike."),
    when: en("Boards in a rack, rollers on a bed, parts laid out for a picture: things of different size that are to stand evenly."),
    steps: &[
        en("Select three or more components."),
        en("Choose the direction: X, Y or Z of the product, or an edge, an axis or a flat face."),
        en("Read the gap; the new places are drawn. OK moves the components in one undo step."),
    ],
    inputs: &[
        en("Components: one picked again, or its row clicked, goes out. The first and the last one along the direction stay where they are."),
        en("Along: an axis of the product. Along an element: that direction instead."),
        en("Gap: the room between the first and the last one, less the sizes of all, shared out. Below 0 they overlap by so much."),
    ],
    creates: en("Nothing new: the placements of the components change."),
    shortcuts: NONE,
    tips: en("It is done once: no constraint keeps the gaps. A component between the ends that is fixed, constrained or in a joint is marked Held, and nothing moves."),
    dev: Dev {
        code: "commands::asm_equal_gaps::Gaps; equal_gaps::equal_gaps",
        files: &[
            "crates/kangal-cmd-assembly/src/commands/asm_equal_gaps.rs",
            "crates/kangal-cmd-assembly/src/equal_gaps.rs",
        ],
        events: "run; click; set_field (f_asm_gap_axis Choice; f_asm_gap_element Slot); select_row (f_asm_gap_components); ok",
        data: "product::Component::placement",
        kernel: "extents::along",
        tests: &["crates/kangal-commands/tests/assembly/session_equal_gaps_tests.rs::blocks_of_different_size_get_equal_gaps"],
        notes: &["docs/design/assembly.md"],
    },
}];
