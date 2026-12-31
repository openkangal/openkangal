// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool help of module `asm_standard_parts`.

use super::{en, Dev, ToolHelp};

#[rustfmt::skip]
pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "asm_standard_parts",
        summary: en("Puts screws, nuts, washers, stand-offs, sleeves, rivets, threaded inserts, grommets, pins, retaining rings, keys, seals, bearings, profiles, springs, gears and toothed pulleys into the product. Pick the holes or shafts: they give the size and the place, and a screw can bring its washers and nut and the length that reaches through the parts below; a stand-off takes the length of the gap it fills."),
        when: en("To bolt parts together, to put a bearing on a shaft, to fill all holes of a flange at once, to hold two boards apart."),
        steps: &[
            en("Click Standard Parts and type what you need in Search (M8x30 hex, 6204), or choose a Group and a part from the list with its pictures."),
            en("Pick a hole or a shaft: its round face near the end the part goes to, or the edge at that end. The size that belongs to it is taken. Pick more, or tick And all like them in the part."),
            en("For a bolted joint tick With washer and With nut: the holes in line below are followed through all parts, the nut goes to the far side and the length in stock that reaches it is taken."),
            en("For a stand-off or a sleeve pick a hole in one of the two plates: it stands on the side where a hole of the other plate is in line, and is as long as the gap. A blind rivet or a rivet nut takes the length made for the thickness of the sheets below it, an insert one its hole is deep enough for, a grommet the thickness of its panel. A Note says when no such length is in stock."),
            en("Look at the preview; Other end turns the part to the other side. Press OK (Enter) or Cancel (Esc). Without a hole or shaft one part goes to the origin."),
        ],
        inputs: &[
            en("Size, Length, Class or material: changed after the pick, they stay as you set them."),
            en("Diameter of the hole, Outer diameter, Width across the flats and the like: parts that follow no standard start with usual sizes. Set those of the part you have; they keep your values when the size changes."),
            en("Group > Your own parts: the part files in a folder of yours, and in the folders below it, set in Folder of your own parts or in Options > Files. Search finds them by name, by what their properties say and by the folder. Draw such a part with its seat at the origin and its axis along Z, away from the seat."),
            en("Take all empty holes of this size: finds the holes of the chosen screw in all parts that nothing stands in, and picks each stack of them once, from above."),
            en("More > Below the head, Below the nut: plain, large or spring washer, a spring washer on a plain one, or none. Second, thin nut: it goes below the nut and holds it. Turns of thread out of the nut: with them the length in stock is found."),
            en("More > Stands on face: the part stands on this face where the axis meets it, for a bearing at a shoulder."),
            en("More > Away from it: the distance from the face or the end."),
            en("More > Hold with constraints: the axis of each part stays in the hole and its seat on the face, so it follows when the parts move."),
            en("More > Make the holes fit: the holes take the clearance diameter of the screw, fine, medium or coarse, or the diameter of the pin, the rivet or the insert, in their own parts. An insert changes only the hole it is in, a stand-off the holes on both sides of it. Tapped holes stay."),
        ],
        creates: en("One part document for every kind and size, used by all its instances, with the designation as part number: the bill of material lists it. The instances and their constraints come in one undo step."),
        shortcuts: en("Double-click a placed part, then its feature in the tree, to change the size or the kind, a socket head for a hexagon: all its instances follow."),
        tips: en("The new documents are saved beside the product when it is saved."),
        dev: Dev {
            code: "commands::standard_parts (StandardParts; bores, sites, set, reach); Workspace::apply_standard; kangal_cmd_base::commands::standard_chooser",
            files: &[
                "crates/kangal-cmd-assembly/src/commands/standard_parts/mod.rs",
                "crates/kangal-cmd-assembly/src/commands/standard_parts/sites.rs",
                "crates/kangal-cmd-assembly/src/commands/standard_parts/set.rs",
                "crates/kangal-cmd-assembly/src/commands/standard_parts/reach.rs",
                "crates/kangal-core/src/workspace_standard.rs",
                "crates/kangal-model/src/asm_requests.rs",
            ],
            events: "run; set_field_text f_std_search; set_field f_std_* as in standard_part; click_sub / click_sub_at holes, shafts and their edges (f_stdp_on, SelFilter::AsmElement); set_field f_stdp_alike, f_stdp_washer, f_stdp_nut, f_stdp_hold, f_stdp_drill (Bool), f_stdp_offset (Length), f_stdp_face (Slot); f_stdp_below_head, f_stdp_below_nut, f_stdp_clearance (Choice), f_stdp_second_nut (Bool), f_stdp_turns (Number); press f_stdp_other_end, f_stdp_empty; ok",
            data: "asm_requests::StandardRequest; part documents with one FeatureKind::StandardPart; Constraint",
            kernel: "kangal_standard::shape; the edges of the round faces of the solids shown",
            tests: &[
                "crates/kangal-commands/tests/assembly/session_standard_parts_tests.rs::a_flange_is_bolted_through_its_counterpart",
                "crates/kangal-commands/tests/assembly/session_standard_gaps_tests.rs::a_stand_off_fills_the_gap_between_two_boards",
            ],
            notes: &["docs/design/standard-parts.md"],
        },
    },
];
