// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library entries of what is measured over a motion: Graph, Distance in
//! Motion and Swept Volume (docs/design/kinematics.md).

use super::{en, Dev, ToolHelp};

const NOTES: &[&str] = &["docs/design/kinematics.md"];

pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "kin_graph",
        summary: en("Draws the way, the speed and the acceleration of a joint or a point while the mechanism moves."),
        when: en("To see how fast a slide goes, where it turns round, and what a cam or a crank asks of the parts, before any study."),
        steps: &[
            en("Click Graph. The curves of a joint are shown at once."),
            en("Choose another joint in the list, or select a point of a part."),
            en("Type the seconds for the motion, and choose what the curves are drawn over: the time or a joint."),
            en("Read the greatest speed and acceleration and where they are: they are looked for between the steps too. Export Table writes all of it."),
        ],
        inputs: &[
            en("Motion, when commands have laws: the laws, or one command that goes evenly over its range with the others held."),
            en("Seconds for the motion and number of steps."),
            en("Curves of: the angle or length of a joint; or of a point, along its path or in x, y or z."),
            en("Over: the time, or the angle or length of a joint."),
        ],
        creates: en("Nothing in the product: three curves, and on request a table (CSV)."),
        shortcuts: en("None."),
        tips: en("For one turn a second with the range -360 to 360 degrees type 2 seconds. No material and no study is needed. Where the parts stand in line and could go two ways, the joints tell no speed: the curve has a gap there and the window says so. The mechanism must be ready to be simulated."),
        dev: Dev {
            code: "commands::kinematics::Graph; kinematics::graph::graph; kangal_solve::rigid_rates",
            files: &[
                "crates/kangal-solve/src/rigid_rates.rs",
                "crates/kangal-model/src/kinematics/graph.rs",
                "crates/kangal-cmd-assembly/src/commands/kinematics/range.rs",
                "crates/kangal-cmd-assembly/src/commands/kinematics/graph.rs",
            ],
            events: "run, click, set_field, select_row, press, ok",
            data: "none",
            kernel: "kangal_solve::rigid_rates",
            tests: &["crates/kangal-commands/tests/assembly/session_motion_graph_tests.rs::the_piston_goes_as_fast_as_its_formula"],
            notes: NOTES,
        },
    },
    ToolHelp {
        id: "kin_distance",
        summary: en("Shows how near two components come to each other while the mechanism moves."),
        when: en("To see that a moving part keeps clear of its neighbour, and where it comes nearest."),
        steps: &[
            en("Click Distance in Motion and select the two components."),
            en("Choose the command that moves the mechanism and in how many steps, then Compute."),
            en("Read the least distance and where the command is there; the curve shows all of the motion. Export Table writes it."),
        ],
        inputs: &[
            en("Component 1 and 2."),
            en("Commands: the one that goes from its lower to its upper limit, the others held."),
            en("Number of steps: at how many places it is measured. The least distance may lie between two of them: more steps come nearer to it."),
        ],
        creates: en("Nothing in the product: a curve, and on request a table (CSV) of the command's value, the distance and whether the two overlap."),
        shortcuts: en("None."),
        tips: en("The distance is the exact one of the solids at each position, 0 where they touch or overlap. Where the kernel cannot work it out it is measured on the triangles of the two, and the window and the table say how accurate that is."),
        dev: Dev {
            code: "commands::kinematics::DistanceInMotion; kinematics::distance::distances",
            files: &[
                "crates/kangal-model/src/kinematics/range.rs",
                "crates/kangal-model/src/kinematics/distance.rs",
                "crates/kangal-cmd-assembly/src/commands/kinematics/range.rs",
                "crates/kangal-cmd-assembly/src/commands/kinematics/distance.rs",
            ],
            events: "run, click, set_field, select_row, press, ok",
            data: "none",
            kernel: "measure::solids_within, kangal_solve::joint",
            tests: &["crates/kangal-commands/tests/assembly/session_motion_range_tests.rs::the_piston_and_the_crank_come_nearest_at_half_a_turn"],
            notes: NOTES,
        },
    },
    ToolHelp {
        id: "kin_swept",
        summary: en("Makes the space a component takes while the mechanism moves."),
        when: en("To design a housing or a guard around a moving part, or to keep other parts out of its way."),
        steps: &[
            en("Click Swept Volume and select the component."),
            en("Choose the command that moves the mechanism, in how many steps, and the size of a cell, then Compute."),
            en("Look at the space in the view, read its volume and extent, and save it as an STL file, which a part can import."),
        ],
        inputs: &[
            en("Component: the one whose space is made."),
            en("Commands: the one that goes from its lower to its upper limit, the others held."),
            en("Number of steps: how many positions are joined. What lies between two of them is not filled; the window says how far the component goes from one to the next."),
            en("Cell: the size of the grid the surface is found on: smaller shows finer detail and takes longer. It is made larger when there would be too many, and the window says so."),
        ],
        creates: en("Nothing in the product: a mesh shown in the view, and on request an STL file of it in the frame of the product."),
        shortcuts: en("None."),
        tips: en("The volume is of the mesh, so it is approximate. Halve the cell and double the steps to see how much it still changes."),
        dev: Dev {
            code: "commands::kinematics::SweptVolume; kinematics::swept::sweep",
            files: &[
                "crates/kangal-model/src/kinematics/range.rs",
                "crates/kangal-model/src/kinematics/swept.rs",
                "crates/kangal-cmd-assembly/src/commands/kinematics/range.rs",
                "crates/kangal-cmd-assembly/src/commands/kinematics/swept.rs",
            ],
            events: "run, click, set_field, select_row, press, ok",
            data: "none",
            kernel: "kangal_implicit::BrepDistance, kangal_mesh::convert",
            tests: &["crates/kangal-commands/tests/assembly/session_motion_range_tests.rs::a_crank_sweeps_the_disc_its_far_corners_draw"],
            notes: NOTES,
        },
    },
];
