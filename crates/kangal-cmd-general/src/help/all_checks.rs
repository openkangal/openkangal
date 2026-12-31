// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool help of module `all_checks`.

use super::{en, Dev, ToolHelp, NONE};

#[rustfmt::skip]
pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "know_all_checks",
        summary: en("Asks all checks of a part, or of every part of a product, and lists those that do not hold."),
        when: en("Before a part is given out: the rules it has to keep, such as a least wall or a largest width, are looked at together."),
        steps: &[
            en("Write the rules with Tools > Check in the parts they belong to."),
            en("Tools > All Checks... lists the violated ones first, then those that cannot be evaluated. Each row says the part, the condition and the values it reads now."),
            en("Click a row: the features the check is about are selected; in a product, the part it stands in."),
        ],
        inputs: &[
            en("Show those that hold too: off, only what needs a look is listed. The line above the list counts all three kinds."),
        ],
        creates: en("Nothing."),
        shortcuts: NONE,
        tips: en("A check over a value that is gone says so and never counts as satisfied. A check that is switched off is not asked. In a product a part counts once, however often it stands there. The parts are asked when the window opens."),
        dev: Dev {
            code: "commands::knowledge::AllChecksCommand; Document::judged_checks; Workspace::feed_checks",
            files: &[
                "crates/kangal-cmd-general/src/commands/knowledge/all_checks.rs",
                "crates/kangal-model/src/params/judged.rs",
                "crates/kangal-core/src/workspace_checks.rs",
            ],
            events: "run; list_rows f_chk_list; select_row; set_field f_chk_all (Bool)",
            data: "Parameters::checks, read only",
            kernel: "none",
            tests: &[
                "crates/kangal-commands/tests/general/session_all_checks_tests.rs::three_checks_with_one_broken_give_one_row",
                "crates/kangal-commands/tests/assembly/session_all_checks_tests.rs::a_product_lists_the_broken_checks_of_its_parts",
            ],
            notes: &["docs/design/check-list.md"],
        },
    },
];
