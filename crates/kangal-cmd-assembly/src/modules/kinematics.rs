// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `kinematics`: mechanisms of a product (docs/design/kinematics.md), a
//! tab of Assembly Design: the joints, the fixed part, Mechanism Analysis and
//! Simulation with Commands.

use crate::commands::kinematics as c;
use crate::kinematics::JointKind;
use crate::registry::{Cmd, Group, Place, Registrar};
use crate::workbench::WorkbenchId::Assembly as ASM;

/// Its shafts are taken from the lines picked.
const EVEN: JointKind = JointKind::Even {
    shafts: [[0.0, 0.0, 1.0]; 2],
};

/// It may slip once the dialog says so.
const ROLLS: JointKind = JointKind::Rolling { slips: false };

pub fn register(r: &mut Registrar) {
    let cmd = |id| Cmd::new(id).on(ASM).order(1251);
    r.command(cmd("kin_mechanism").create(|_| Box::new(c::NewMechanism)));
    r.command(cmd("kin_revolute").create(|_| Box::new(c::JointDialog::new(JointKind::Revolute))));
    r.command(cmd("kin_prismatic").create(|_| Box::new(c::JointDialog::new(JointKind::Prismatic))));
    r.command(
        cmd("kin_cylindrical").create(|_| Box::new(c::JointDialog::new(JointKind::Cylindrical))),
    );
    r.command(cmd("kin_rigid").create(|_| Box::new(c::JointDialog::new(JointKind::Rigid))));
    r.command(cmd("kin_spherical").create(|_| Box::new(c::JointDialog::new(JointKind::Spherical))));
    r.command(cmd("kin_planar").create(|_| Box::new(c::JointDialog::new(JointKind::Planar))));
    r.command(cmd("kin_universal").create(|_| Box::new(c::JointDialog::new(JointKind::Universal))));
    r.command(cmd("kin_even").create(|_| Box::new(c::JointDialog::new(EVEN))));
    r.command(
        cmd("kin_screw").create(|_| Box::new(c::JointDialog::new(JointKind::Screw { pitch: 1.0 }))),
    );
    r.command(cmd("kin_gear").create(|_| Box::new(c::CoupleDialog::new(c::Couple::Gear))));
    r.command(cmd("kin_rack").create(|_| Box::new(c::CoupleDialog::new(c::Couple::Rack))));
    r.command(cmd("kin_cable").create(|_| Box::new(c::CoupleDialog::new(c::Couple::Cable))));
    r.command(cmd("kin_belt").create(|_| Box::new(c::BeltDialog::new())));
    r.command(
        cmd("kin_point_curve").create(|_| Box::new(c::CurveDialog::new(JointKind::PointCurve))),
    );
    r.command(cmd("kin_rolling").create(|_| Box::new(c::CurveDialog::new(ROLLS))));
    r.command(cmd("kin_from_constraints").create(|_| Box::new(c::JointsFromConstraints)));
    r.command(cmd("kin_joint_edit").create(|_| Box::new(c::EditJoint::new())));
    r.command(cmd("kin_fixed").create(|_| Box::new(c::FixedPart::new())));
    r.command(cmd("kin_analysis").create(|_| Box::new(c::MechanismAnalysis::new())));
    r.command(cmd("kin_simulation").create(|_| Box::new(c::Simulation::new())));
    r.command(cmd("kin_trace").create(|_| Box::new(c::Trace::new())));
    r.command(cmd("kin_distance").create(|_| Box::new(c::DistanceInMotion::new())));
    r.command(cmd("kin_clashes").create(|_| Box::new(c::ClashesInMotion::new())));
    r.command(cmd("kin_graph").create(|_| Box::new(c::Graph::new())));
    r.command(cmd("kin_swept").create(|_| Box::new(c::SweptVolume::new())));
    r.group(Group {
        name: "tb_kin_joints",
        place: Place::Ribbon(ASM, "tab_kinematics"),
        order: 100,
        large: &[
            "kin_revolute",
            "kin_prismatic",
            "kin_cylindrical",
            "kin_gear",
        ],
        small: &[
            "kin_rigid",
            "kin_spherical",
            "kin_planar",
            "kin_from_constraints",
            "kin_joint_edit",
            "kin_mechanism",
        ],
    });
    for (order, id) in [
        (10, "kin_revolute"),
        (20, "kin_prismatic"),
        (30, "kin_cylindrical"),
        (40, "kin_gear"),
        (50, "kin_rigid"),
        (51, "kin_spherical"),
        (52, "kin_planar"),
        (53, "kin_universal"),
        (54, "kin_screw"),
        (55, "kin_rack"),
        (56, "kin_cable"),
        (57, "kin_even"),
        (58, "kin_belt"),
        (59, "kin_point_curve"),
        (60, "kin_rolling"),
        (65, "kin_from_constraints"),
        (70, "kin_joint_edit"),
        (80, "kin_mechanism"),
    ] {
        r.item("tb_kin_joints", order, id);
    }
    r.group(Group {
        name: "tb_kin_simulation",
        place: Place::Ribbon(ASM, "tab_kinematics"),
        order: 110,
        large: &["kin_fixed", "kin_analysis", "kin_simulation"],
        small: &[
            "kin_trace",
            "kin_graph",
            "kin_distance",
            "kin_clashes",
            "kin_swept",
        ],
    });
    r.item("tb_kin_simulation", 10, "kin_fixed");
    r.item("tb_kin_simulation", 20, "kin_analysis");
    r.item("tb_kin_simulation", 30, "kin_simulation");
    r.item("tb_kin_simulation", 40, "kin_trace");
    r.item("tb_kin_simulation", 45, "kin_graph");
    r.item("tb_kin_simulation", 50, "kin_distance");
    r.item("tb_kin_simulation", 55, "kin_clashes");
    r.item("tb_kin_simulation", 60, "kin_swept");
    r.help(crate::help::kinematics_joints::ENTRIES);
    r.help(crate::help::kinematics::ENTRIES);
    r.help(crate::help::kinematics_more::ENTRIES);
    r.help(crate::help::kinematics_range::ENTRIES);
    r.strings(TEXT);
    r.strings(super::kinematics_range::TEXT);
    r.strings(super::kinematics_more::TEXT);
}

/// `(key, English, second language)`: English in both columns until there
/// is a translation.
const TEXT: &[(&str, &str, &str)] = &[
    ("tab_kinematics", "KINEMATICS", "KINEMATICS"),
    ("tb_kin_joints", "JOINTS", "JOINTS"),
    ("tb_kin_simulation", "SIMULATION", "SIMULATION"),
    ("kin_mechanism", "New Mechanism", "New Mechanism"),
    ("kin_revolute", "Revolute Joint", "Revolute Joint"),
    ("kin_revolute_title", "Revolute Joint Definition", "Revolute Joint Definition"),
    ("kin_prismatic", "Prismatic Joint", "Prismatic Joint"),
    ("kin_prismatic_title", "Prismatic Joint Definition", "Prismatic Joint Definition"),
    ("kin_cylindrical", "Cylindrical Joint", "Cylindrical Joint"),
    ("kin_cylindrical_title", "Cylindrical Joint Definition", "Cylindrical Joint Definition"),
    ("kin_rigid", "Rigid Joint", "Rigid Joint"),
    ("kin_rigid_title", "Rigid Joint Definition", "Rigid Joint Definition"),
    ("kin_gear", "Gear Joint", "Gear Joint"),
    ("kin_gear_title", "Gear Joint Definition", "Gear Joint Definition"),
    ("kin_from_constraints", "Joints from Constraints", "Joints from Constraints"),
    ("kin_joint_edit", "Edit Joint", "Edit Joint"),
    ("kin_joint_edit_title", "Edit Joint", "Edit Joint"),
    ("kin_fixed", "Fixed Part", "Fixed Part"),
    ("kin_fixed_title", "Fixed Part Definition", "Fixed Part Definition"),
    ("kin_analysis", "Mechanism Analysis", "Mechanism Analysis"),
    ("kin_analysis_title", "Mechanism Analysis", "Mechanism Analysis"),
    ("kin_simulation", "Simulation with Commands", "Simulation with Commands"),
    ("kin_simulation_title", "Kinematics Simulation", "Kinematics Simulation"),
    ("prompt_kin_line", "Select a line or an axis: a straight or circular edge or a cylindrical face, in turn of the two parts", "Select a line or an axis: a straight or circular edge or a cylindrical face, in turn of the two parts"),
    ("prompt_kin_plane", "Select a planar face, in turn of the two parts", "Select a planar face, in turn of the two parts"),
    ("prompt_kin_part", "Select a component", "Select a component"),
    ("prompt_kin_gear", "Choose two revolute joints with a common part and the wheels, then OK", "Choose two revolute joints with a common part and the wheels, then OK"),
    ("prompt_kin_joint", "Choose a joint, set its command and OK", "Choose a joint, set its command and OK"),
    ("prompt_kin_analysis", "Read what the mechanism has and what it lacks", "Read what the mechanism has and what it lacks"),
    ("prompt_kin_simulation", "Move a command with its slider, or play it; Keep Position keeps where the parts are", "Move a command with its slider, or play it; Keep Position keeps where the parts are"),
    ("f_kin_line_1", "Line 1", "Line 1"),
    ("f_kin_line_2", "Line 2", "Line 2"),
    ("f_kin_plane_1", "Plane 1", "Plane 1"),
    ("f_kin_plane_2", "Plane 2", "Plane 2"),
    ("f_kin_part_1", "Part 1", "Part 1"),
    ("f_kin_part_2", "Part 2", "Part 2"),
    ("f_kin_offset", "Distance between the planes", "Distance between the planes"),
    ("f_kin_drive", "Command", "Command"),
    ("f_kin_lower", "Lower limit", "Lower limit"),
    ("f_kin_upper", "Upper limit", "Upper limit"),
    ("f_kin_reversed", "Reverse direction", "Reverse direction"),
    ("f_kin_gear_1", "Revolute joint 1", "Revolute joint 1"),
    ("f_kin_gear_2", "Revolute joint 2", "Revolute joint 2"),
    ("f_kin_teeth_1", "Teeth or radius of wheel 1", "Teeth or radius of wheel 1"),
    ("f_kin_teeth_2", "Teeth or radius of wheel 2", "Teeth or radius of wheel 2"),
    ("f_kin_mesh", "Meshing", "Meshing"),
    ("kin_external", "External", "External"),
    ("kin_internal", "Internal (one inside the other)", "Internal (one inside the other)"),
    ("f_kin_joint", "Joint", "Joint"),
    ("f_kin_fixed", "Fixed part", "Fixed part"),
    ("f_kin_mechanism", "Mechanism", "Mechanism"),
    ("f_kin_ready", "Can be simulated", "Can be simulated"),
    ("f_kin_dof", "Degrees of freedom without commands", "Degrees of freedom without commands"),
    ("f_kin_dof_commands", "Degrees of freedom with commands", "Degrees of freedom with commands"),
    ("f_kin_joints", "Joints", "Joints"),
    ("f_kin_lacks", "To be done", "To be done"),
    ("f_kin_spare", "Held twice, may be left out", ""),
    ("f_kin_partly", "Held twice in part", ""),
    ("kin_spare_as", "{}: holds the same as {}", ""),
    ("kin_partly", "{} hold the same between them in {} directions, and each is needed. That is usual where parts move in one plane, and harmless in the model; the real parts must then be made true, or have play", ""),
    ("f_kin_commands", "Commands", "Commands"),
    ("f_kin_value", "Value", "Value"),
    ("f_kin_state", "State", "State"),
    ("f_kin_play", "Play", "Play"),
    ("f_kin_pause", "Pause", "Pause"),
    ("f_kin_seconds", "Seconds for the whole range", "Seconds for the whole range"),
    ("f_kin_back", "Step Back", "Step Back"),
    ("f_kin_forward", "Step Forward", "Step Forward"),
    ("f_kin_steps", "Number of steps", "Number of steps"),
    ("f_kin_reset", "Reset", "Reset"),
    ("f_kin_keep", "Keep Position", "Keep Position"),
    ("kin_drive_none", "None", "None"),
    ("kin_drive_angle", "Angle driven", "Angle driven"),
    ("kin_drive_length", "Length driven", "Length driven"),
    ("kin_stuck", "The mechanism can go no further", "The mechanism can go no further"),
    ("kin_kept", "Position kept", "Position kept"),
    ("kin_part_gone", "A part of the joint is no longer in the product", "A part of the joint is no longer in the product"),
    ("kin_constraint_off", "A constraint of the joint is deactivated", "A constraint of the joint is deactivated"),
    ("kin_constraint_gone", "A constraint of the joint was deleted", "A constraint of the joint was deleted"),
    ("kin_joint_freedom", "The constraints of the joint leave another motion than its own", "The constraints of the joint leave another motion than its own"),
    ("kin_gear_joints", "The revolute joints of the gear do not work", "The revolute joints of the gear do not work"),
    ("kin_lack_joints", "The mechanism has no joint yet", "The mechanism has no joint yet"),
    ("kin_lack_fixed", "Choose the fixed part", "Choose the fixed part"),
    ("kin_lack_tied", "No chain of joints ties a part to the fixed part", "No chain of joints ties a part to the fixed part"),
    ("kin_lack_joint", "A joint does not work", "A joint does not work"),
    ("kin_lack_assembled", "The joints cannot all hold together", "The joints cannot all hold together"),
    ("kin_lack_command", "Degrees of freedom without a command", "Degrees of freedom without a command"),
    ("kin_lack_over", "Commands more than there are degrees of freedom", "Commands more than there are degrees of freedom"),
    ("kin_lack_locked", "The joints leave no motion", "The joints leave no motion"),
    ("err_kin_pick_line", "Select a line or an axis: a straight or circular edge or a cylindrical face", "Select a line or an axis: a straight or circular edge or a cylindrical face"),
    ("err_kin_pick_plane", "Select a planar face", "Select a planar face"),
    ("err_kin_pick_part", "Select a component of the active product", "Select a component of the active product"),
    ("err_kin_other_part", "This element belongs to another part than the first one picked on this side of the joint", "This element belongs to another part than the first one picked on this side of the joint"),
    ("err_kin_same_part", "The two sides of a joint must be on two different parts", "The two sides of a joint must be on two different parts"),
    ("err_kin_elements", "Select every element of the joint first", "Select every element of the joint first"),
    ("err_kin_two_parts", "Select two parts first", "Select two parts first"),
    ("err_kin_limits", "The lower limit must be less than the upper limit", "The lower limit must be less than the upper limit"),
    ("err_kin_not_assembled", "With this joint the joints of the mechanism cannot all hold", "With this joint the joints of the mechanism cannot all hold"),
    ("err_kin_no_mechanism", "The product has no mechanism yet: make a joint first", "The product has no mechanism yet: make a joint first"),
    ("err_kin_gear_two", "Choose two different revolute joints", "Choose two different revolute joints"),
    ("err_kin_gear_common", "The two revolute joints have no part in common", "The two revolute joints have no part in common"),
    ("err_kin_sizes", "The sizes of the wheels must be greater than 0", "The sizes of the wheels must be greater than 0"),
    ("err_kin_none_made", "No two parts have constraints between them that make a joint", "No two parts have constraints between them that make a joint"),
    ("err_kin_update_first", "The constraints do not hold now: update the product first", "The constraints do not hold now: update the product first"),
    ("err_kin_not_ready", "The mechanism cannot be simulated yet: Mechanism Analysis says what is missing", "The mechanism cannot be simulated yet: Mechanism Analysis says what is missing"),
    ("note_kin_converted", "{} joints made from the constraints", "{} joints made from the constraints"),
    ("note_kin_skipped", "{} pairs of parts got no joint: their constraints leave a motion no joint has", "{} pairs of parts got no joint: their constraints leave a motion no joint has"),
    ("chk_mechanism_id", "the id {} of a mechanism or joint is used twice or not below next_id", "the id {} of a mechanism or joint is used twice or not below next_id"),
    ("chk_mechanism_joint", "{} does not hold together", "{} does not hold together"),
    ("kin_spherical", "Spherical Joint", ""),
    ("kin_spherical_title", "Spherical Joint Definition", ""),
    ("kin_planar", "Planar Joint", ""),
    ("kin_planar_title", "Planar Joint Definition", ""),
    ("kin_universal", "Universal Joint", ""),
    ("kin_universal_title", "Universal Joint Definition", ""),
    ("kin_screw", "Screw Joint", ""),
    ("kin_screw_title", "Screw Joint Definition", ""),
    ("kin_rack", "Rack Joint", ""),
    ("kin_rack_title", "Rack Joint Definition", ""),
    ("kin_cable", "Cable Joint", ""),
    ("kin_cable_title", "Cable Joint Definition", ""),
    ("kin_trace", "Trace", ""),
    ("kin_trace_title", "Trace of a Point", ""),
    ("prompt_kin_point", "Select a corner or a spherical face, in turn of the two parts", ""),
    ("prompt_kin_rack", "Choose the joints of the pinion and of the rack and the travel per turn, then OK", ""),
    ("prompt_kin_cable", "Choose two prismatic joints and their ratio, then OK", ""),
    ("prompt_kin_pinion_open", "Choose the revolute joint of the pinion in its list, then OK", ""),
    ("prompt_kin_rack_open", "Choose the prismatic joint of the rack in its list, then OK", ""),
    ("prompt_kin_first_open", "Choose the first joint in its list, then OK", ""),
    ("prompt_kin_second_open", "Choose the second joint in its list, then OK", ""),
    ("prompt_kin_trace", "Select the point to follow: a corner, a circular edge or a spherical face", ""),
    ("prompt_kin_trace_from", "Select the component the path is seen from", ""),
    ("f_kin_point_1", "Point 1", ""),
    ("f_kin_point_2", "Point 2", ""),
    ("f_kin_pitch", "Pitch", ""),
    ("f_kin_pinion", "Pinion (revolute joint)", ""),
    ("f_kin_rack", "Rack (prismatic joint)", ""),
    ("f_kin_travel", "Travel per turn", ""),
    ("f_kin_cable_1", "Prismatic joint 1", ""),
    ("f_kin_cable_2", "Prismatic joint 2", ""),
    ("f_kin_ratio", "Ratio of the second to the first", ""),
    ("f_kin_stop_angle", "Limit the angle", ""),
    ("f_kin_angle_lower", "Least angle", ""),
    ("f_kin_angle_upper", "Greatest angle", ""),
    ("f_kin_stop_length", "Limit the length", ""),
    ("f_kin_length_lower", "Least length", ""),
    ("f_kin_length_upper", "Greatest length", ""),
    ("f_kin_law", "Law of t in seconds", ""),
    ("f_kin_law_note", "State", ""),
    ("f_kin_zero", "Zero Here", ""),
    ("f_kin_clash", "Stop at a clash", ""),
    ("kin_laws", "Time of the laws", ""),
    ("kin_at_limit", "{} is at its limit", ""),
    ("kin_at_clash", "{} would run into {}", ""),
    ("f_kin_trace_point", "Point", ""),
    ("f_kin_trace_from", "Seen from", ""),
    ("f_kin_trace_steps", "Number of steps", ""),
    ("f_kin_trace_length", "Length of the path", ""),
    ("f_kin_trace_low", "Least x, y, z", ""),
    ("f_kin_trace_high", "Greatest x, y, z", ""),
    ("f_kin_trace_export", "Export Table", ""),
    ("kin_couple_joints", "The two joints it couples do not work", ""),
    ("err_kin_pick_point", "Select a corner or a spherical face", ""),
    ("err_kin_pitch", "The pitch must not be 0", ""),
    ("err_kin_ratio", "The ratio must not be 0", ""),
    ("err_kin_rack_two", "Choose a revolute joint and a prismatic joint", ""),
    ("err_kin_cable_two", "Choose two different prismatic joints", ""),
    ("err_kin_law", "The law of a command cannot be read: Edit Joint says why", ""),
    ("f_kin_trace_into", "Make it a curve of that part", ""),
    ("f_kin_trace_slot", "With the borders of a slot", ""),
    ("f_kin_trace_pin", "Radius of the pin", ""),
    ("f_kin_trace_note", "Note", ""),
    ("kin_trace_once", "The path runs over itself; the curve has it once.", ""),
    ("err_kin_trace_part", "Select the point and the part the path is seen from", ""),
    ("err_kin_trace_still", "Seen from this part the point does not move", ""),
    ("err_kin_slot_pin", "The pin needs a radius", ""),
    ("err_kin_slot_straight", "The path is straight and lies in many planes: draw the slot as an elongated hole", ""),
    ("err_kin_slot_bent", "The path does not lie in a plane; a slot for a round pin needs one", ""),
    ("err_kin_slot_wide", "The pin is wider than the path bends: the slot would cut into itself", ""),
    ("err_kin_slot_failed", "The borders of the slot could not be computed", ""),
    ("err_kin_trace_point", "Select a corner, a circular edge or a spherical face", ""),
];
