// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool help of module `standard_part`.

use super::{en, Dev, ToolHelp};

#[rustfmt::skip]
pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "standard_part",
        summary: en("Adds a part of the standard library to the body as one feature: screws, nuts, washers, stand-offs, sleeves, rivets, threaded inserts, grommets, pins, retaining rings, keys, seals, bearings, steel profiles, springs, gears and toothed pulleys, exact and in the size you choose. It keeps the size, not only the solid: a double-click changes it."),
        when: en("To start a frame from a length of beam, to make the part document of a screw or a bearing, or to put a pin or a stud on a part. In a product, Standard Parts places whole parts."),
        steps: &[
            en("Click Standard Part and type what you need in Search (M8x30 hex, 6204, ipe 100), or choose a Group and a part from the list with its pictures."),
            en("Set the size, the length and the class. What you set stays when you choose another part, as far as that part has it."),
            en("Pick a hole, a shaft, a line or a point for the axis: a hole or a shaft also gives the size. Then pick the plane or face the part sits on; without one it sits where the axis starts, or on the XY plane."),
            en("Press OK (Enter) or Cancel (Esc)."),
        ],
        inputs: &[
            en("Length in stock: the lengths it is sold in, for screws also those beyond the present standard. Length: any length the part can be made in."),
            en("Class or material: the property class of a screw or nut, the material of a stand-off or an insert, the usual one first."),
            en("Diameter of the hole, Outer diameter, Width across the flats and the like: a part that follows no standard starts with usual sizes. Set those of the part you have."),
            en("Designation: how the part is ordered."),
            en("Turn over: the head looks to the other side."),
            en("Turn about its axis: from the x direction of the plane, seen from the head. For profiles, keys, nuts and eye bolts."),
            en("Springs: a pull spring stays closed below the force that opens its coils. The load or the moment to look at gives way, angle and stresses under Data."),
            en("Teeth of the other gear: gives the distance of the axes and how many teeth are in touch, under Data."),
            en("More > Threads and teeth: drawn plain, which is light, or cut into the solid. A plain gear is a disc of the pitch diameter."),
            en("More > Data: dimensions with their limits, strength, tightening torque, holes, grooves, load ratings and mass. Values marked \"to be checked\" were compared with fewer than two sources."),
        ],
        creates: en("A Standard Part feature. The size, the length and the free values are parameters a formula can drive. The first solid of a body brings its material."),
        shortcuts: en("Double-click the part in the tree to change its size."),
        tips: en("Dimensions follow the standard named in the designation. Load ratings of bearings and tightening torques are estimates computed from the dimensions; take the maker's values for the final choice."),
        dev: Dev {
            code: "commands::standard_part (StandardPartCommand); kangal_cmd_base::commands::standard_chooser (StandardChooser); standard_part (StandardPart, tool); kangal_standard (catalogue, families)",
            files: &[
                "crates/kangal-cmd-part/src/commands/standard_part.rs",
                "crates/kangal-cmd-base/src/commands/standard_chooser/mod.rs",
                "crates/kangal-model/src/standard_part.rs",
                "crates/kangal-standard/src/catalogue.rs",
            ],
            events: "run; set_field_text f_std_search; set_field f_std_group, f_std_list (row), f_std_size, f_std_stock, f_std_class, f_std_thread (Choice), f_std_length (Length), the free values f_std_wire, f_std_mean, f_std_coils, f_std_across, f_std_stud, f_std_bore, f_std_outer, f_std_hole, f_std_head, f_std_panel, f_std_height (Length, coils Number), f_std_bend, f_std_first_leg, f_std_second_leg, f_std_module, f_std_width, f_std_pitch, f_std_below (Length), f_std_opening, f_std_load, f_std_moment, f_std_teeth, f_std_mate (Number), f_std_reversed, f_std_turn (Angle); click_sub / click_feature for f_std_axis (SelFilter::RefAxis) and f_std_plane (SelFilter::Plane); ok / cancel",
            data: "FeatureKind::StandardPart(StandardPart { choice: Choice { family, size, length, class, thread, values }, plane, axis, reversed, turn })",
            kernel: "kangal_standard::shape: revolve, extrude and booleans; the last solids are kept (kangal_kernel::recent)",
            tests: &[
                "crates/kangal-commands/tests/part/session_standard_part_tests.rs::a_hole_gives_the_place_and_the_size",
            ],
            notes: &["docs/design/standard-parts.md"],
        },
    },
];
