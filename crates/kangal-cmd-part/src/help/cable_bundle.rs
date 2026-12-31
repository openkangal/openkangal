// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool help of module `cable_bundle`.

use super::{en, Dev, ToolHelp};

#[rustfmt::skip]
pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "cable_bundle",
        summary: en("Lays a bundle of wires through a part: from plug to plug over clamps and branches, with the length of every wire. It looks after room, bends and lengths, not after currents."),
        when: en("When cables have to fit between parts, and to know how long each wire is cut. For one stiff pipe use Tube or Bar."),
        steps: &[
            en("Click Cable Bundle and select the points the bundle passes, one after the other: vertices, sketch points or reference points. Each two get a run between them."),
            en("Type a diameter for each run, or list the wires: name, from, to, diameter. Branches are more rows in the table Runs."),
            en("Choose a point in its table to give it a direction, such as the axis of a plug. Press OK (Enter) or Cancel (Esc)."),
        ],
        inputs: &[
            en("Points: a name, the place typed or picked, the direction (x, -z or three numbers, or picked) and, at an end, how far the bundle goes straight on before it bends. A point that was picked moves with the part. Between two runs without a direction the bundle goes on smoothly."),
            en("Runs: from and to by the names of points. The fourth column says how long: tight; a slack such as 2 %; or a length such as 350 mm. Diameter left empty: it follows from the wires. Sleeve wall: what a sleeve or tape adds all round. Not for groups: groups of wires that must go another way, parted by commas."),
            en("Wires: name, from, to, diameter over the insulation, mass of a metre and a group. Each takes the shortest way through the runs. A list from a spreadsheet can be pasted into the table; it takes the place of the old one."),
            en("Least Bend Radius / Thickness: where a run is bent more it is red and named under To Look At. The usual 10 suits most bundles; see the data of the cable."),
            en("Added to a Wire at Each End, and the step its length goes up to: for the plug and the stripping."),
            en("More: the looseness of the bundle (1.25 is as tight as wires can lie; by hand it is looser), which way is down, the stiffness, and tape wound round all runs: its length to buy is told, and the runs get thicker by its layers."),
            en("Corners When Laid Flat, Radius: 0 draws sharp corners. With a radius every arm leaves its branch on an arc, and what follows lies as much further out as the arc saves, so all lengths stay true. Choose the point at one end in the table Points first: the drawing starts there."),
        ],
        creates: en("A feature named Cable Bundle.N: round bars added to the body, with a knot where runs branch. Save the Lengths writes the list of wires and runs; Save It Laid Flat draws the bundle in true size for the board it is made on. Parameters: Packing, LeastBend, Allowance, Step, Stiffness, TapeWidth, TapeThickness, TapeOverlap. One undo step."),
        shortcuts: en("Double-click the bundle, or Definition... in its context menu, to change it."),
        tips: en("The shape of a run with slack is a proposal: a real bundle keeps the bends it had. Without the masses of the wires it has no weight and only bends. The stiffness 0 takes each wire as one round copper core; type a measured one if you have it. Put the bundle in a body of its own: it is then hidden, weighed and checked for clashes alone. Set the points of a bundle over several parts in a part of the product that refers to them."),
        dev: Dev {
            code: "commands::cable_bundle (CableBundleCommand), tables; cable_bundle::{worked, made, lengths, flat}; kangal_cable::{Line, Hanging, Net, of_wires, lay, lay_round}",
            files: &[
                "crates/kangal-cable/src/line.rs",
                "crates/kangal-cable/src/net.rs",
                "crates/kangal-cable/src/thickness.rs",
                "crates/kangal-cable/src/flat.rs",
                "crates/kangal-cable/src/round.rs",
                "crates/kangal-model/src/cable_bundle/mod.rs",
                "crates/kangal-model/src/cable_bundle/worked.rs",
                "crates/kangal-model/src/cable_bundle/solid.rs",
                "crates/kangal-model/src/cable_bundle/sheets.rs",
                "crates/kangal-cmd-part/src/commands/cable_bundle/mod.rs",
                "crates/kangal-cmd-part/src/commands/cable_bundle/tables.rs",
            ],
            events: "run; click / click_sub for points (SelFilter::RefPoint) or a direction (SelFilter::Direction); set_field f_cable_points, f_cable_runs, f_cable_wires (Table: the chosen row); set_field_text f_cable_runs[#0,#3] for one cell, f_cable_wires for a whole pasted table; f_cable_place, f_cable_direction (Slot), f_cable_reversed, f_cable_bend, f_cable_allowance, f_cable_step, f_cable_packing, f_cable_down, f_cable_stiffness, f_cable_tape, f_cable_tape_thickness, f_cable_tape_overlap; press f_cable_remove_point, f_cable_remove_run, f_cable_remove_wire, f_cable_lengths, f_cable_flat (its corners: set_field f_cable_flat_radius); ok",
            data: "FeatureKind::CableBundle(CableBundle { points, runs, wires, packing, least_bend, allowance, step, stiffness, down, tape, board_radius })",
            kernel: "kangal_kernel::rib::sweep along lines and BsplineCurve::through_points; primitive::make_sphere; boolean::unite",
            tests: &[
                "crates/kangal-cable/src/line.rs::a_u_between_parallel_ends",
                "crates/kangal-cable/src/net.rs::ways_lengths_and_thicknesses_by_hand",
                "crates/kangal-cable/src/flat.rs::trees_lie_flat_with_true_lengths",
                "crates/kangal-cable/src/round.rs::a_corner_pushes_what_follows_out_by_what_it_saves",
                "crates/kangal-model/src/cable_bundle/tests.rs::a_tree_of_straight_runs_by_hand",
                "crates/kangal-commands/tests/part/session_cable_bundle_tests.rs::a_bundle_of_typed_points_and_pasted_wires",
            ],
            notes: &["docs/design/cable-bundles.md"],
        },
    },
];
