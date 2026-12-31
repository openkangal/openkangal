// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool help of module `pipes`.

use super::{en, Dev, ToolHelp};

#[rustfmt::skip]
pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "pipe_run",
        summary: en("Lays a run of pipe, air duct, cable tray or conduit through its corners with elbows, flanges and valves of one class, says where it is held, and lists every part with the length it is cut to."),
        when: en("For piping that is bought and welded: water, steam, air, oil; for ducts of sheet, cable trays, and conduits that are bent. For one bent tube without parts use Tube or Bar, for a flexible line Hose."),
        steps: &[
            en("Click Pipe Run and select the ends and corners one after the other: vertices, sketch points or reference points. Or type them, or paste a table of x, y, z."),
            en("Type a size of your pipe class, or paste the table of the class. The chosen row is the size the run takes."),
            en("Choose the corners and the flanges at the ends, type what stands in the run, then press OK (Enter) or Cancel (Esc)."),
        ],
        inputs: &[
            en("Points: a picked one moves with the part. The last column says where the point lies with the fall of the run."),
            en("Sizes of the Class: name, outer diameter, wall, the radius of the middle line of a long and a short elbow, length, diameter and thickness of a flange, gasket, weld gap, longest piece, bolts, material, pressure. The numbers are those of the standard or the shop you buy from; the program brings none. An empty cell means the class does not have the part, and a run that needs it says so."),
            en("Ducts and trays: a size with a Height is rectangular, and Outer is its width; with Above on open it is a cable tray. Its height begins upwards. The flange diameter is then the width of the frame, which goes as far beyond the height. A conduit is a round size with the corners bent."),
            en("Holders at Most Apart: marks H on the run show as few places as will do, evenly, half a spacing at most from both ends and 50 mm clear of elbows, flanges and valves."),
            en("Flange length: from its face to the pipe, with the gap of its weld."),
            en("Corners: long or short elbows of the class, or the pipe itself bent to a radius; then it stays one piece."),
            en("Valves, Flanges and Welds: a name, the leg (1 is that from the first to the second point), where it begins, its length, and whether it stands between flanges or is welded in. Without a name and length it is a pair of flanges or a weld alone. The room of a valve stays open; put its part there."),
            en("Fall: the drop over the LEVEL length, 0.01 for 1 %. Legs that are drawn level fall from the first point on; others keep their own height."),
            en("More: which way is down, how far an elbow gives way at its welds before the run warns (preset 1 degree), a layer round the pipe that is drawn and counts for clashes, and the saw cut."),
        ],
        creates: en("A feature named Pipe Run.N: hollow pipes with their elbows and flanges, added to the body. Save the List of Parts writes pipes by length, elbows, flanges, gaskets, bolt sets, valves and welds, the places of the holders, and which piece is cut from which bar. Parameters: Fall, Give, Cover, SawCut, HolderSpacing. One undo step."),
        shortcuts: en("Double-click the run, or Definition... in its context menu, to change it."),
        tips: en("Holders are told and listed, not drawn, and their spacing is yours: what the run weighs and may bend is not looked at. A tray that goes up and then sideways lies on its side there: the run warns, and does not twist it back. No way is searched round obstacles: the corners are yours. An elbow of 90 degrees does not fit where a falling leg meets one straight down: the run names the angle. A branch is a run of its own that begins at the pipe; its hole and its tee are not made. Put the run in a body of its own: it is then weighed and checked for clashes alone. The wall a bend needs under pressure is told by Hand Check, Bend of a pipe under pressure. What piping codes ask for is not looked at."),
        dev: Dev {
            code: "commands::pipe_run (PipeRunCommand), tables; pipe_run::{worked, made, parts}; kangal_pipe::{Run::walk, falling, nearest_elbow, laid, holders}",
            files: &[
                "crates/kangal-pipe/src/walk.rs",
                "crates/kangal-pipe/src/fall.rs",
                "crates/kangal-pipe/src/bars.rs",
                "crates/kangal-pipe/src/holders.rs",
                "crates/kangal-model/src/pipe_run/mod.rs",
                "crates/kangal-model/src/pipe_run/worked.rs",
                "crates/kangal-model/src/pipe_run/solid.rs",
                "crates/kangal-model/src/pipe_run/section.rs",
                "crates/kangal-model/src/pipe_run/sheets.rs",
                "crates/kangal-cmd-part/src/commands/pipe_run/mod.rs",
                "crates/kangal-cmd-part/src/commands/pipe_run/tables.rs",
            ],
            events: "run; click / click_sub for points (SelFilter::RefPoint); set_field f_pipe_points, f_pipe_items (Table: the chosen row), f_pipe_class (Table: the chosen row is the size); set_field_text f_pipe_class[#0,#1] for one cell, f_pipe_points, f_pipe_class, f_pipe_items for a whole pasted table; f_pipe_place (Slot), f_pipe_corners, f_pipe_radius, f_pipe_flange_first, f_pipe_flange_last, f_pipe_fall, f_pipe_holders, f_pipe_down, f_pipe_give, f_pipe_cover, f_pipe_saw; press f_pipe_remove_point, f_pipe_remove_size, f_pipe_remove_item, f_pipe_parts; ok",
            data: "FeatureKind::PipeRun(PipeRun { points, items, class, size, corners, flanged, fall, down, give, cover, saw, holders })",
            kernel: "kangal_kernel::rib::{through, with_corners, sweep} by rib::tool; boolean::unite",
            tests: &[
                "crates/kangal-pipe/src/walk_tests.rs::cut_lengths_and_parts_by_hand",
                "crates/kangal-pipe/src/fall.rs::corners_of_a_run_that_falls",
                "crates/kangal-pipe/src/holders.rs::a_straight_run_is_held_evenly",
                "crates/kangal-model/src/pipe_run/tests.rs::the_list_of_parts_is_the_walk",
                "crates/kangal-model/src/pipe_run/tests.rs::a_duct_weighs_what_its_middle_line_says",
                "crates/kangal-model/src/pipe_run/tests.rs::a_tray_is_open_above",
                "crates/kangal-commands/tests/part/session_pipes_tests.rs::a_cable_tray_with_its_holders",
                "crates/kangal-commands/tests/part/session_pipes_tests.rs::a_run_of_a_pasted_class_with_its_list_of_parts",
            ],
            notes: &["docs/design/pipes.md"],
        },
    },
    ToolHelp {
        id: "hose",
        summary: en("Lays a hose of a fixed length between two couplings, in every place the second one goes to, and says how far it is bent, pulled and twisted there."),
        when: en("For hydraulic and pneumatic hoses on parts that move, and to find the length a hose needs. For bundles of wires use Cable Bundle."),
        steps: &[
            en("Click Hose and select the points of the two couplings, or type them."),
            en("Give each coupling its direction: select an axis or a face, or type x, -z or three numbers. Type the length and the diameters."),
            en("Type the places the second coupling goes to, or paste them. Choose a row to make the hose in that place, then press OK (Enter) or Cancel (Esc)."),
        ],
        inputs: &[
            en("Couplings: the place, the direction out of the coupling into the hose, and a mark: any direction across the hose that is fixed to the coupling. With marks at both, the twist is told. A coupling without a direction turns freely."),
            en("Length: from coupling to coupling along the middle. It stays the same in every place."),
            en("Least Bend Radius and Most Twist: from the data of the hose. What goes beyond is named under To Look At, and too tight a bend is red."),
            en("Places of the Second Coupling: x, y, z, and where it turns its direction and mark. Behind them stand the least radius, the distance over the length (above 0.95 the hose pulls at its couplings) and how far it is twisted against the first row."),
            en("More: how far the hose goes straight on at a coupling with a direction (preset: once its diameter), how much longer it gets under pressure, its mass and stiffness, and which way is down."),
        ],
        creates: en("A feature named Hose.N: a hollow bar in the chosen place, added to the body. The other places are drawn as lines while the window is open. Parameters: Length, LengthChange, Outer, Inner, LeastRadius, MostTwist, Mass, Stiffness. One undo step."),
        shortcuts: en("Double-click the hose, or Definition... in its context menu, to change it."),
        tips: en("As long as a hose moves in its own plane it is not twisted. The shape is that of an even bar at rest: a real hose keeps old bends, and its stiffness changes with the pressure. Without a mass the stiffness does not matter. How much shorter a hose gets under pressure is known to its maker only. Hand Check, Hose in a U tells the radius for a length and a distance at once."),
        dev: Dev {
            code: "commands::hose (HoseCommand), tables; hose::{worked, made}; kangal_cable::Line::{at_rest, moved, tightest, ways}; kangal_pipe::twist",
            files: &[
                "crates/kangal-pipe/src/twist.rs",
                "crates/kangal-cable/src/line.rs",
                "crates/kangal-model/src/hose/mod.rs",
                "crates/kangal-model/src/hose/worked.rs",
                "crates/kangal-model/src/hose/solid.rs",
                "crates/kangal-cmd-part/src/commands/hose/mod.rs",
                "crates/kangal-cmd-part/src/commands/hose/tables.rs",
            ],
            events: "run; click / click_sub for the places (SelFilter::RefPoint) or a direction (SelFilter::Direction); set_field f_hose_ends (Table: the coupling a pick goes to), f_hose_places (Table: the place that is made); set_field_text f_hose_ends[#1,#4], f_hose_places[#1,#1] for one cell, f_hose_places for a whole pasted table; f_hose_place, f_hose_direction (Slot), f_hose_reversed, f_hose_length, f_hose_outer, f_hose_inner, f_hose_least, f_hose_twist, f_hose_straight, f_hose_change, f_hose_mass, f_hose_stiffness, f_hose_down; press f_hose_remove_place; ok",
            data: "FeatureKind::Hose(Hose { ends, places, shown, length, change, outer, inner, straight, least, twist, mass, stiffness, down })",
            kernel: "BsplineCurve::through_points; kangal_kernel::rib::sweep",
            tests: &[
                "crates/kangal-pipe/src/twist.rs::three_quarter_circles_turn_the_frame_by_ninety_degrees",
                "crates/kangal-cable/src/line.rs::a_hose_follows_its_moving_end",
                "crates/kangal-model/src/hose/tests.rs::a_hose_keeps_its_length_in_every_place",
                "crates/kangal-commands/tests/part/session_pipes_tests.rs::a_hose_between_couplings_that_move",
            ],
            notes: &["docs/design/pipes.md"],
        },
    },
];
