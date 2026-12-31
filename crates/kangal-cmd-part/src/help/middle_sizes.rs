// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool help of module `middle_sizes`.

use super::{en, Dev, ToolHelp, NONE};

#[rustfmt::skip]
pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "middle_sizes",
        summary: en("Opens a copy of the part in which every size with a tolerance is at the middle of its limits."),
        when: en("To see, measure or program the part as the workshop aims at it: a shaft of 20 with +0.3 / +0.1 is made at 20.2, not at 20."),
        steps: &[
            en("Click Copy with Middle Sizes in the menu of INSPECT. The window lists every size with a tolerance, as it is typed, its deviations and its middle."),
            en("Press OK (Enter): the copy opens beside the part. Measure it, export it or save it under a name of its own."),
            en("To go back, close the copy or change to the window of the part."),
        ],
        inputs: &[
            en("Sizes with a tolerance: dimensions of sketches with an upper and a lower deviation, and holes with deviations or a class of ISO 286."),
            en("Stay as typed: sizes set by a formula, a design table or a rule, each with the reason. They follow what sets them."),
        ],
        creates: en("A new part, not saved yet, with a part number of its own. The part itself is not touched. In the copy each of these sizes is plus-minus half its tolerance, so its limits stay the same."),
        shortcuts: NONE,
        tips: en("Middle = size + (upper + lower) / 2. A hole of 20 H7 becomes 20.0105. The copy does not follow later changes of the part: make a new one then. Drawings and products go on showing the part with its typed sizes."),
        dev: Dev {
            code: "commands::middle_sizes::MiddleSizes; middle_sizes::{toleranced, at_middle}; Workspace::apply_middle_copy",
            files: &[
                "crates/kangal-cmd-part/src/commands/middle_sizes.rs",
                "crates/kangal-model/src/middle_sizes.rs",
                "crates/kangal-core/src/workspace_middle_sizes.rs",
            ],
            events: "run; list_rows f_mid_sizes, f_mid_stay; ok",
            data: "none kept: the copy is a part like any other",
            kernel: "none",
            tests: &[
                "crates/kangal-commands/tests/part/session_middle_sizes_tests.rs::a_shaft_is_copied_at_the_middle_of_its_limits",
                "crates/kangal-model/src/middle_sizes.rs::the_middle_lies_between_the_limits",
            ],
            notes: &["docs/design/middle-sizes.md"],
        },
    },
];
