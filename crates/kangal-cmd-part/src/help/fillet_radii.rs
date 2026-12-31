// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool help of the command Fillet Radii.

use super::{en, Dev, ToolHelp, NONE};

#[rustfmt::skip]
pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "fillet_radii",
        summary: en("Colours the fillets of the part by radius and lists each radius with the number of its fillets."),
        when: en("To see which radii a part has, drawn here or read from a file: before cutters are chosen, or to find the one fillet that differs from the others."),
        steps: &[
            en("Click Fillet Radii. Each radius has its colour in the view, with the radius written at one of its fillets."),
            en("Click a row: its fillets are selected in the view. Click it again to let them go."),
            en("Press OK (Enter) or Cancel (Esc): the colours go, the selection stays after OK."),
        ],
        inputs: &[
            en("Radius: in mm. A changing radius is a row of its own, from the least to the largest."),
            en("Count: the fillets of this radius. Edges that run on into each other smoothly are one fillet; the ball in a corner is counted with none."),
        ],
        creates: en("Nothing; the part is not changed."),
        shortcuts: NONE,
        tips: en("Radii within 0.001 mm are one row. A round drawn in a sketch looks the same in the solid and counts too. A rounded end that turns by half a circle, as of a slot, is no fillet, and neither is a blend whose section is no arc."),
        dev: Dev {
            code: "commands::fillet_radii (FilletRadiiCommand); kangal_kernel::detail::{fillets, by_radius}",
            files: &[
                "crates/kangal-cmd-part/src/commands/fillet_radii.rs",
                "crates/kangal-kernel/src/detail/radii.rs",
            ],
            events: "run; list_rows f_fr_list; select_row; ok / cancel",
            data: "none",
            kernel: "kangal_kernel::detail::fillets",
            tests: &[
                "crates/kangal-commands/tests/part/session_fillet_radii_tests.rs::each_radius_is_a_row_with_its_count_and_colour",
                "crates/kangal-kernel/src/detail/tests_radii.rs::four_edges_of_three_and_two_of_five_are_two_rows",
            ],
            notes: &["docs/design/small-detail.md"],
        },
    },
];
