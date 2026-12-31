// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library entry of Tolerance Chain (docs/design/tolerance-chain.md).

use super::{en, Dev, ToolHelp, NONE};

pub const ENTRIES: &[ToolHelp] = &[ToolHelp {
    id: "asm_tolerance_chain",
    summary: en("Adds up the sizes that make a gap and says how small and how large it can become with their tolerances."),
    when: en("Before parts are made: does the ring still go in its groove, does the shaft keep its end play, and which tolerance is worth tightening."),
    steps: &[
        en("Select the two faces of the gap. Its width in the model is shown."),
        en("Click Find the Chain: the sizes behind the gap come from the sketches, holes and constraints, with what each does to it. Or build the table by hand with the next step."),
        en("Select the two faces of each size, going from the first side of the gap to the second: every pair becomes a row. Or click Add a Size and type, or paste a table."),
        en("Type the tolerance of each size: 0.1, +0.2 -0.1, or a class such as H7."),
        en("Type what the gap must keep to, if anything, and read the results. Propose Tolerances shares it over the sizes; Take the Proposed puts them into the table."),
    ],
    inputs: &[
        en("Gap from, Gap to: flat faces, or points and axes. They can stay empty: then the sizes are typed."),
        en("Measured is: the distance between the two, or the angle."),
        en("General tolerance: for the lengths that carry none. Zone of flat faces: how far the faces held by constraints may shift and lean. Both are read by Find the Chain."),
        en("In round joints with room: whether the parts lie in the middle or are pushed to the bad side. Shown when a coincidence of a pin and a hole is part of the chain."),
        en("Sizes of the chain: name, effect on the gap (+ widens, - narrows, or a factor for a size that does not lie along it), size, tolerance, how the parts lie between the limits (about the middle as in a steady production, or anywhere), and the share each has in the likely spread."),
        en("Gap wanted at least and at most: either may stay empty."),
    ],
    creates: en("Nothing in the product. The table stays for the next time in this session; Export Table writes sizes and results (CSV)."),
    shortcuts: NONE,
    tips: en("The gap in the model beside the chain shows a size left out or with the wrong effect. The worst case holds always; the likely gap and the draw of 100 000 products rest on independent sizes that lie as the table says. The size with the largest share is the one to make more exactly. Sizes taken from two faces must lie along one line; Find the Chain also goes round corners. It changes copies of the parts, never the open documents. When the gap does not follow its sizes on a straight line, the ends are those of the parts put together at the limits."),
    dev: Dev {
        code: "commands::tolerance_chain::ToleranceChain; kangal_handcalc::chain::gap_of; asm_chain::SpaceChain; kangal_solve::rigid_chain::Chain",
        files: &[
            "crates/kangal-cmd-assembly/src/commands/tolerance_chain/mod.rs",
            "crates/kangal-cmd-assembly/src/commands/tolerance_chain/sizes.rs",
            "crates/kangal-cmd-assembly/src/commands/tolerance_chain/places.rs",
            "crates/kangal-cmd-assembly/src/commands/tolerance_chain/space.rs",
            "crates/kangal-cmd-assembly/src/commands/tolerance_chain/share.rs",
            "crates/kangal-core/src/workspace_chain.rs",
            "crates/kangal-model/src/asm_chain/mod.rs",
            "crates/kangal-solve/src/rigid_chain.rs",
            "crates/kangal-solve/src/rigid_room.rs",
            "crates/kangal-handcalc/src/shared.rs",
            "crates/kangal-handcalc/src/chain.rs",
        ],
        events: "run; click; set_field (f_chain_gap_from, f_chain_gap_to, f_chain_size_from, f_chain_size_to Slots; f_chain_measure, f_chain_play, f_chain_share_by Choice); set_field_text (f_chain_general, f_chain_zone, f_chain_sizes[row, column], f_chain_sizes a whole table, f_chain_least, f_chain_greatest); press (f_chain_find, f_chain_share, f_chain_share_take, f_chain_add, f_chain_remove, f_chain_clear, f_chain_save); ok",
        data: "ToolMemory::rows; Cx::chain (chain_bridge::Bridge)",
        kernel: "",
        tests: &[
            "crates/kangal-commands/tests/assembly/session_tolerance_chain_tests.rs::a_gap_between_two_jaws_is_added_up",
            "crates/kangal-commands/tests/assembly/session_tolerance_chain_tests.rs::the_chain_comes_from_the_constraints",
        ],
        notes: &["docs/design/tolerance-chain.md"],
    },
}];
