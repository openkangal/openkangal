// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library entries of the joints of the second round and of Trace
//! (docs/design/kinematics.md).

use super::{en, Dev, ToolHelp};

const FILES: &[&str] = &[
    "crates/kangal-model/src/kinematics/mod.rs",
    "crates/kangal-model/src/kinematics/axis.rs",
    "crates/kangal-model/src/kinematics/machine.rs",
    "crates/kangal-cmd-assembly/src/commands/kinematics/joint.rs",
    "crates/kangal-cmd-assembly/src/commands/kinematics/couple.rs",
    "crates/kangal-cmd-assembly/src/modules/kinematics.rs",
];

const TRACE_FILES: &[&str] = &[
    "crates/kangal-model/src/kinematics/trace.rs",
    "crates/kangal-cmd-assembly/src/commands/kinematics/trace.rs",
    "crates/kangal-cmd-assembly/src/modules/kinematics.rs",
];

const NOTES: &[&str] = &["docs/design/kinematics.md", "docs/format/kproduct.md"];

/// How a command that joins two parts is written.
const fn pair(events: &'static str, data: &'static str, tests: &'static [&'static str]) -> Dev {
    Dev {
        code: "commands::kinematics::JointDialog; kinematics::axis::kind_of",
        files: FILES,
        events,
        data,
        kernel: "kangal_solve::rigid",
        tests,
        notes: NOTES,
    }
}

/// How a command that couples two joints is written.
const fn couple(data: &'static str, tests: &'static [&'static str]) -> Dev {
    Dev {
        code: "commands::kinematics::CoupleDialog; Machine::couple",
        files: FILES,
        events: "run, set_field, ok",
        data,
        kernel: "kangal_solve::joint::Linked",
        tests,
        notes: NOTES,
    }
}

pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "kin_spherical",
        summary: en("Joins two parts so that they turn any way about a common point (a ball joint)."),
        when: en("For a ball stud, a tie rod end, a rod with a ball at each end."),
        steps: &[en("Click Spherical Joint."), en("Select a point on each part: a corner or a spherical face, and OK.")],
        inputs: &[en("Point 1, Point 2: brought onto each other.")],
        creates: en("A joint and the Coincidence that holds it. The parts are brought together. One undo step."),
        shortcuts: en("None."),
        tips: en("It has three degrees of freedom and no command of its own: the other joints of the mechanism decide how the part stands."),
        dev: pair("run, click_sub, ok", "Joint { kind: Spherical }", &["crates/kangal-commands/tests/assembly/session_joints_tests.rs::the_joints_without_an_axis_leave_their_freedoms"]),
    },
    ToolHelp {
        id: "kin_planar",
        summary: en("Joins two parts so that one slides and turns on a plane of the other."),
        when: en("For a part that lies on a table, a washer between two faces."),
        steps: &[en("Click Planar Joint."), en("Select a planar face on each part; their distance stays as it is, or type it, and OK.")],
        inputs: &[en("Plane 1, Plane 2: kept parallel; Distance between the planes: measured until typed.")],
        creates: en("A joint and the Offset that holds it. One undo step."),
        shortcuts: en("None."),
        tips: en("It has three degrees of freedom and no command of its own."),
        dev: pair("run, click_sub, set_field, ok", "Joint { kind: Planar }", &["crates/kangal-commands/tests/assembly/session_joints_tests.rs::the_joints_without_an_axis_leave_their_freedoms"]),
    },
    ToolHelp {
        id: "kin_universal",
        summary: en("Joins two shafts at an angle so that one turns the other (a universal joint)."),
        when: en("For a drive shaft that is not in line with the next."),
        steps: &[en("Click Universal Joint."), en("Select the point on each shaft where their axes meet, then on each a line across its axis (the arms of the cross), and OK.")],
        inputs: &[en("Point 1, Point 2: brought onto each other."), en("Line 1, Line 2: kept at a right angle to each other.")],
        creates: en("A joint, and the Coincidence and the Angle that hold it. One undo step."),
        shortcuts: en("None."),
        tips: en("The driven shaft does not turn evenly: the more the shafts are bent, the more it runs ahead and behind within a turn."),
        dev: pair("run, click_sub, ok", "Joint { kind: Universal }", &["crates/kangal-commands/tests/assembly/session_joints_tests.rs::the_joints_without_an_axis_leave_their_freedoms"]),
    },
    ToolHelp {
        id: "kin_screw",
        summary: en("Joins two parts so that one moves along an axis as it turns about it (a thread)."),
        when: en("For a nut on its bolt, a lead screw, the jaw of a vice."),
        steps: &[en("Click Screw Joint."), en("Select the axis on each part (a cylindrical face, a circular or straight edge)."), en("Type the pitch, choose Angle driven or Length driven when the simulation is to move this joint, and OK.")],
        inputs: &[en("Line 1, Line 2: the axes brought onto each other."), en("Pitch: mm along the axis per turn; a negative one is a left-hand thread."), en("Command and limits, as of a cylindrical joint.")],
        creates: en("A joint and the Coincidence that holds it. One undo step."),
        shortcuts: en("Double-click the joint in the tree to change its pitch, command and limits."),
        tips: en("It has one degree of freedom: either motion drives the other."),
        dev: pair("run, click_sub, set_field, ok", "Joint { kind: Screw { pitch } }", &["crates/kangal-commands/tests/assembly/session_joints_tests.rs::a_nut_climbs_by_its_pitch_and_a_rack_and_a_cable_by_their_ratio"]),
    },
    ToolHelp {
        id: "kin_rack",
        summary: en("Couples a revolute joint and a prismatic one: a pinion moves its rack."),
        when: en("For a rack and pinion, a wheel that rolls on a rail."),
        steps: &[en("Make the revolute joint of the pinion and the prismatic joint of the rack first."), en("Click Rack Joint, choose the two, type how far the rack moves per turn (the circumference of the pitch circle), and OK."), en("Give one of the two joints a command to simulate the pair.")],
        inputs: &[en("Pinion: the revolute joints of the mechanism."), en("Rack: its prismatic joints."), en("Travel per turn: mm; a negative one moves the rack the other way.")],
        creates: en("A joint without constraints of its own. One undo step."),
        shortcuts: en("Double-click the joint in the tree to change the travel."),
        tips: en("The two mesh as they stand when the joint is made."),
        dev: couple("JointKind::Rack { turn, slide, travel, phase }", &["crates/kangal-commands/tests/assembly/session_joints_tests.rs::a_nut_climbs_by_its_pitch_and_a_rack_and_a_cable_by_their_ratio"]),
    },
    ToolHelp {
        id: "kin_cable",
        summary: en("Couples two prismatic joints: one part moves as far as a cable between them lets it."),
        when: en("For two weights over a pulley, a pulley block, the stages of a telescopic slide."),
        steps: &[en("Make the two prismatic joints first."), en("Click Cable Joint, choose them, type the ratio, and OK."), en("Give one of the two joints a command to simulate the pair.")],
        inputs: &[en("Prismatic joint 1 and 2: the lists of the mechanism's prismatic joints."), en("Ratio: how many times as far the second one moves; a negative one moves it the other way.")],
        creates: en("A joint without constraints of its own. One undo step."),
        shortcuts: en("Double-click the joint in the tree to change the ratio."),
        tips: en("The lengths count from where the two joints were made."),
        dev: couple("JointKind::Cable { first, second, ratio, phase }", &["crates/kangal-commands/tests/assembly/session_joints_tests.rs::a_nut_climbs_by_its_pitch_and_a_rack_and_a_cable_by_their_ratio"]),
    },
    ToolHelp {
        id: "kin_trace",
        summary: en("Shows the path a point of a part takes while the mechanism moves, and measures it."),
        when: en("To design a linkage by the curve it draws, or to see how much room a part needs."),
        steps: &[en("Click Trace and select the point: a corner, a circular edge (its centre) or a spherical face."), en("Choose the command that moves the mechanism; the path appears in the view."), en("Read its length and extent, or export its points as a table.")],
        inputs: &[en("Point: the point that is followed."), en("Seen from: a component; the path is drawn as if that one stood still. Empty: the product."), en("Make it a curve of that part: OK gives the path to the part it is seen from, in its axes. With the borders of a slot: two curves beside it at the radius of a round pin."), en("Commands: the one that goes from its lower to its upper limit, the others held."), en("Number of steps: how many pieces the path has.")],
        creates: en("Nothing in the product: a path in the view, and on request a table (CSV) of the command's value, x, y, z and the way along the path. On request a feature Trace in the part, and two named Slot Border: curves from tables, one undo step together."),
        shortcuts: en("None."),
        tips: en("The path ends early where the mechanism can go no further or a joint meets its limit. The curve in the part stays as it is when the mechanism changes: make it anew then. A path that goes round twice, or to and fro, is given once. A pin wider than the path bends is refused."),
        dev: Dev {
            code: "commands::kinematics::Trace; kinematics::trace::trace; kinematics::way::{once, Way}",
            files: TRACE_FILES,
            events: "run, click_sub, set_field, press, ok",
            data: "none",
            kernel: "kangal_solve::joint",
            tests: &["crates/kangal-commands/tests/assembly/session_joints_tests.rs::a_four_bar_follows_its_law_and_its_trace_is_measured", "crates/kangal-commands/tests/assembly/session_motion_range_tests.rs::a_trace_becomes_a_curve_and_a_slot_of_the_part"],
            notes: NOTES,
        },
    },
];
