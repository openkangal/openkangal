// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library entries of the even shaft joint, the joints on curves, belts
//! and Clashes in Motion
//! (docs/design/kinematics.md).

use super::{en, Dev, ToolHelp};

const NOTES: &[&str] = &["docs/design/kinematics.md", "docs/format/kproduct.md"];

/// How a joint on curves is written.
const fn on_curve(data: &'static str, tests: &'static [&'static str]) -> Dev {
    Dev {
        code: "commands::kinematics::CurveDialog; kinematics::on_curve; kinematics::edge_track",
        files: &[
            "crates/kangal-solve/src/track.rs",
            "crates/kangal-model/src/kinematics/edge_track.rs",
            "crates/kangal-model/src/kinematics/on_curve.rs",
            "crates/kangal-cmd-assembly/src/commands/kinematics/on_curve.rs",
        ],
        events: "run, click_sub, set_field, ok",
        data,
        kernel: "kangal_solve::track::{OnTrack, Touching}",
        tests,
        notes: NOTES,
    }
}

pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "kin_even",
        summary: en("Joins two shafts at an angle so that both turn alike at every moment (a constant-velocity joint)."),
        when: en("For the drive shaft of a steered wheel, or wherever a single universal joint would make the driven shaft run ahead and behind."),
        steps: &[
            en("Click Even Shaft Joint."),
            en("Select the point on each shaft where their axes meet, then on each the line it turns about, and OK."),
        ],
        inputs: &[
            en("Point 1, Point 2: brought onto each other."),
            en("Line 1, Line 2: the axes of the two shafts. They may be bent to each other, also while the mechanism moves."),
        ],
        creates: en("A joint and the Coincidence that holds the points. One undo step."),
        shortcuts: en("None."),
        tips: en("It holds the turn of one shaft to that of the other; what holds the shafts in their bearings are joints of their own. The balls or crosses inside are not told, nor how far the shafts may be bent. A mechanism study of forces does not know this joint."),
        dev: Dev {
            code: "commands::kinematics::JointDialog; kinematics::even::relation",
            files: &[
                "crates/kangal-solve/src/rigid.rs",
                "crates/kangal-model/src/kinematics/even.rs",
                "crates/kangal-cmd-assembly/src/commands/kinematics/joint.rs",
            ],
            events: "run, click_sub, ok",
            data: "Joint { kind: Even { shafts } }",
            kernel: "kangal_solve::rigid::Relation::Untwisted",
            tests: &["crates/kangal-commands/tests/assembly/session_motion_laws_tests.rs::an_even_shaft_joint_leaves_a_bend_and_no_twist"],
            notes: NOTES,
        },
    },
    ToolHelp {
        id: "kin_point_curve",
        summary: en("Keeps a point of one part on a curve of another."),
        when: en("For a pin in a curved slot, a follower with a sharp tip on a cam, a carriage on a bent rail."),
        steps: &[
            en("Click Point on Curve Joint and select the point: a vertex, or a round edge for its middle."),
            en("Select an edge of the other part. All edges that go on from it smoothly are one curve with it."),
            en("Choose Length under Command to drive the point along the curve, and OK. The parts are brought together."),
        ],
        inputs: &[
            en("Point: of the one part. For a pin in a slot take the middle of the pin and the middle line of the slot, not its border."),
            en("Curve: an edge of the other part, of any kind. The window shows its whole length."),
            en("Command: none, or the length of the curve up to the point, from the start of the curve, mm; on a closed curve it goes round as often as the limits say."),
        ],
        creates: en("A joint that keeps the two elements, without constraints. One undo step."),
        shortcuts: en("Double-click the joint in the tree to change its command and limits."),
        tips: en("It leaves the way along the curve and three turns: hold those by other joints. The point stops at the end of an open curve. A mechanism study does not know the forces of this joint."),
        dev: on_curve("JointKind::PointCurve, on: [point, edge]", &["crates/kangal-commands/tests/assembly/session_on_curve_tests.rs::a_pin_goes_round_an_edge_by_its_length"]),
    },
    ToolHelp {
        id: "kin_rolling",
        summary: en("Lets the curve of one part roll on that of another."),
        when: en("For a wheel on a rail or in a ring, a cam against a round or a curved follower."),
        steps: &[
            en("Make the joints first that keep the two parts in parallel planes, such as revolute joints about parallel axes or a planar joint."),
            en("Click Rolling Joint and select an edge of each part. All edges that go on from it smoothly are one curve with it."),
            en("Switch May slip on for a cam and its follower, and OK."),
            en("Give another joint a command to simulate the mechanism."),
        ],
        inputs: &[
            en("Curve 1 and 2: edges that lie in planes. Not both straight."),
            en("May slip: the curves only touch. Off: they roll, and the way made on both is the same."),
        ],
        creates: en("A joint that keeps the two edges, without constraints. One undo step."),
        shortcuts: en("Double-click the joint in the tree to let it slip or not."),
        tips: en("The curves touch at the place nearest to where the parts stand when the joint is made, and roll from there. They touch as curves do, on whichever side: nothing keeps one part out of the other elsewhere; Clashes in Motion tells that. Where both are bent alike, as a pin in the round end of its own slot, there is no one place: use Point on Curve there."),
        dev: on_curve("JointKind::Rolling { slips }, on: [edge, edge]", &["crates/kangal-commands/tests/assembly/session_on_curve_tests.rs::a_disc_rolls_round_another_and_comes_back"]),
    },
    ToolHelp {
        id: "kin_belt",
        summary: en("Couples the wheels of a belt or a chain, and says how long it is."),
        when: en("For a belt drive, a chain with its tensioner, a rope over pulleys whose axes stand still."),
        steps: &[
            en("Make the revolute joint of each wheel first, all on one frame."),
            en("Click Belt Joint and select the round faces of the wheels in the order the belt runs over them."),
            en("Choose a wheel in the list to change its radius or to put it outside, read the length, and OK."),
            en("Give one of the joints a command to simulate the drive."),
        ],
        inputs: &[
            en("Round face or circular edge: gives the wheel and its radius, which is to be that of the line that does not stretch; for a chain that of the pins. Another face of the same wheel changes its radius."),
            en("Outside: the wheel presses on the belt from outside and turns the other way. With two wheels that is a crossed belt."),
            en("The length is given: a belt as it is sold; the window says how far the last wheel would have to move for it, square to the line of its neighbours, or away from the only other one."),
        ],
        creates: en("A joint without constraints of its own. One undo step. The length wanted is not kept."),
        shortcuts: en("Double-click the joint in the tree to change the first two radii, or whether it is crossed."),
        tips: en("It does not slip and does not stretch: for its pull and its slip run a mechanism study. The wheels need a common part that holds their axes; a tensioner that moves while the belt runs is not known here. A belt that lies round a wheel by less than 120 degrees is told."),
        dev: Dev {
            code: "commands::kinematics::BeltDialog; kinematics::belt::{round, moved_for}",
            files: &[
                "crates/kangal-model/src/kinematics/belt.rs",
                "crates/kangal-cmd-assembly/src/commands/kinematics/belt.rs",
            ],
            events: "run, click_sub, select_row, set_field, press, ok",
            data: "Joint { kind: Belt { first, second, radii, crossed, phase }, wheels }",
            kernel: "kangal_solve::joint::Linked",
            tests: &["crates/kangal-commands/tests/assembly/session_motion_laws_tests.rs::a_belt_turns_its_wheels_by_their_radii_and_tells_its_length"],
            notes: NOTES,
        },
    },
    ToolHelp {
        id: "kin_clashes",
        summary: en("Lists which parts run into each other while the mechanism moves, from where to where, and how deep."),
        when: en("To find every place where a mechanism is in its own way in one go, without stopping at the first."),
        steps: &[
            en("Click Clashes in Motion."),
            en("Choose the command that moves the mechanism and in how many steps, then Compute."),
            en("Click a row to see its two parts. Export Table writes the list."),
        ],
        inputs: &[
            en("Commands: the one that goes from its lower to its upper limit, the others held."),
            en("Number of steps: at how many places it looks. Where a clash begins and ends is then found to 0.01 mm or a thousandth of a degree."),
            en("Also between the steps: for each two parts their gap is held against the way they go to the next step; where they could have met, the places between are looked at as well. Takes longer, the more parts slide on each other."),
        ],
        creates: en("Nothing in the product: a list, and on request a table (CSV)."),
        shortcuts: en("None."),
        tips: en("The depth is the least move that would take the two parts apart. Parts that only touch do not count, nor a screw in its thread. A clash that begins and ends between two places is not seen unless Also between the steps is on: the window says how far apart they are. Simulation with Commands has Show clashes on the way, which lights the parts up while it plays."),
        dev: Dev {
            code: "commands::kinematics::ClashesInMotion; kinematics::clashing::clashing, kinematics::clashing_between::clashing_between",
            files: &[
                "crates/kangal-model/src/kinematics/range.rs",
                "crates/kangal-model/src/kinematics/clashing.rs",
                "crates/kangal-model/src/kinematics/clashing_between.rs",
                "crates/kangal-model/src/kinematics/between.rs",
                "crates/kangal-cmd-assembly/src/commands/kinematics/range.rs",
                "crates/kangal-cmd-assembly/src/commands/kinematics/clashes.rs",
            ],
            events: "run, set_field, select_row, press, ok",
            data: "none",
            kernel: "clash::depths_after, kangal_solve::joint",
            tests: &["crates/kangal-commands/tests/assembly/session_motion_laws_tests.rs::a_clash_on_the_way_is_told_from_where_to_where"],
            notes: NOTES,
        },
    },
];
