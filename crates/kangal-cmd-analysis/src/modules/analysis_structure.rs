// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part of module `analysis` for several bodies
//! (docs/design/analysis-bodies.md): Bodies, Find Connections, Connection
//! and Face Group, with their texts.

use crate::analysis::Behaviour;
use crate::command::Command;
use crate::commands::all_items::AllItems;
use crate::commands::analysis_bodies::Bodies;
use crate::commands::analysis_connection::ConnectionSetup;
use crate::commands::analysis_find::FindConnections;
use crate::commands::analysis_group::GroupSetup;
use crate::commands::contact_check::ContactCheck;
use crate::commands::symmetry::HalfModel;
use crate::registry::{Cmd, Factory, Group, Place, Registrar};
use crate::ribbon::MAX_SMALL;
use crate::workbench::WorkbenchId::Analysis as ANA;

const GROUP: &str = "tb_ana_connections";
const LARGE: &[&str] = &["ana_find", "ana_connection"];
const SMALL: &[&str] = &[
    "ana_bolt",
    "ana_weld",
    "ana_joint",
    "ana_strut",
    "ana_bodies",
    "ana_face_group",
    "ana_all_items",
    "ana_half_model",
    "ana_contact_check",
];
/// Connection opened with one of its behaviours: what the commands are
/// called and the rows of `Behaviour::KEYS`.
const WITH_BEHAVIOUR: [(&str, Factory); 4] = [
    ("ana_bolt", |_| with("ana_bolt", 5)),
    ("ana_weld", |_| with("ana_weld", 7)),
    ("ana_joint", |_| with("ana_joint", 9)),
    ("ana_strut", |_| with("ana_strut", 10)),
];

fn with(id: &'static str, row: usize) -> Box<dyn Command> {
    Box::new(ConnectionSetup::starting(id, Behaviour::of_index(row)))
}

pub(super) fn register(r: &mut Registrar, tab: &'static str) {
    r.command(
        Cmd::new("ana_bodies")
            .on(ANA)
            .create(|cx| Box::new(Bodies::new(cx))),
    );
    r.command(
        Cmd::new("ana_find")
            .on(ANA)
            .create(|_| Box::new(FindConnections::default())),
    );
    r.command(
        Cmd::new("ana_connection")
            .on(ANA)
            .create(|_| Box::new(ConnectionSetup::default())),
    );
    for (id, create) in WITH_BEHAVIOUR {
        r.command(Cmd::new(id).on(ANA).create(create));
    }
    r.command(
        Cmd::new("ana_face_group")
            .on(ANA)
            .create(|_| Box::new(GroupSetup::default())),
    );
    r.command(
        Cmd::new("ana_all_items")
            .on(ANA)
            .create(|_| Box::new(AllItems::default())),
    );
    r.command(
        Cmd::new("ana_half_model")
            .on(ANA)
            .create(|_| Box::new(HalfModel::default())),
    );
    r.command(
        Cmd::new("ana_contact_check")
            .on(ANA)
            .create(|_| Box::new(ContactCheck::default())),
    );
    r.group(Group {
        name: GROUP,
        place: Place::Ribbon(ANA, tab),
        // Between the model and the cases.
        order: 15,
        large: LARGE,
        // The rest is in the list of the group.
        small: &SMALL[..MAX_SMALL],
    });
    for (i, id) in LARGE.iter().chain(SMALL).enumerate() {
        r.item(GROUP, 10 * (i as u32 + 1), id);
    }
    r.help(crate::help::analysis_structure::ENTRIES);
    r.strings(TEXT);
    r.strings(super::analysis_joining_text::TEXT);
    r.strings(super::analysis_rule_text::TEXT);
}

/// `(key, English, Turkish)`; English only for now.
const TEXT: &[(&str, &str, &str)] = &[
    ("tb_ana_connections", "CONNECTIONS", ""),
    ("ana_bodies", "Bodies", ""),
    ("ana_find", "Find Connections", ""),
    ("ana_connection", "Connection", ""),
    ("ana_face_group", "Face Group", ""),
    ("ana_contact_check", "Check Contacts", ""),
    // Check Contacts.
    (
        "prompt_ana_contact_check",
        "Choose a pair to see its gap on the faces; nothing is computed",
        "",
    ),
    (
        "err_ana_no_pairs_study",
        "No study here is computed on meshes of the bodies",
        "",
    ),
    ("f_ana_pairs", "Pairs of faces", ""),
    ("f_ana_pairs_alone", "Bodies without a connection", ""),
    ("f_ana_pairs_twice", "Held twice", ""),
    ("f_ana_pairs_look", "Make the meshes and look", ""),
    ("f_ana_pair_start", "At the start", ""),
    ("f_ana_pair_fault", "Not usable", ""),
    ("f_ana_pair_area", "Common area (of either side)", ""),
    ("f_ana_pair_gap", "Gap the study begins with: least, mean, largest", ""),
    ("f_ana_pair_drawn", "Gap of the meshes: least, mean, largest", ""),
    ("f_ana_pair_nodes", "Nodes that touch, of all", ""),
    ("f_ana_pair_sizes", "Element faces of either side", ""),
    ("ana_pair_tied", "held together", ""),
    ("ana_pair_touching", "touching", ""),
    ("ana_pair_apart", "apart", ""),
    ("ana_pair_pressed", "in each other: they press", ""),
    ("ana_pair_fault", "cannot be met", ""),
    ("ana_pair_gap_title", "Gap, below 0 an overlap", ""),
    // New Analysis.
    ("f_ana_body_count", "Bodies", ""),
    ("f_ana_join", "Find the connections", ""),
    ("ana_note_found", "{} connections between the bodies", ""),
    ("ana_note_found_one", "{} connection between the bodies", ""),
    // Bodies.
    (
        "prompt_ana_bodies",
        "Click bodies in the list or in the view to mark them",
        "",
    ),
    (
        "prompt_ana_bodies_set",
        "What is set now goes to all marked bodies; OK when done",
        "",
    ),
    ("f_ana_bodies", "Bodies", ""),
    ("f_ana_mark_all", "Mark all or none", ""),
    ("f_ana_body_on", "Takes part", ""),
    ("f_ana_body_own_size", "Element size of its own", ""),
    ("f_ana_body_size", "Element size", ""),
    ("f_ana_body_own_mesh", "Mesh settings of its own", ""),
    ("f_ana_grain_from", "Material axes", ""),
    ("f_ana_grain_first", "Its x axis (grain, fibres)", ""),
    ("f_ana_grain_angle", "Turned about its z axis", ""),
    ("f_ana_grain_line", "Round the line", ""),
    ("f_ana_grain_x", "Line through X", ""),
    ("f_ana_grain_y", "Line through Y", ""),
    ("f_ana_grain_z", "Line through Z", ""),
    ("f_ana_grain_along_x", "Line along X", ""),
    ("f_ana_grain_along_y", "Line along Y", ""),
    ("f_ana_grain_along_z", "Line along Z", ""),
    ("ana_grain_none", "Not given", ""),
    ("ana_grain_document", "Along X, Y and Z", ""),
    ("ana_grain_line", "Round a line", ""),
    ("ana_grain_own_line", "Its round faces", ""),
    ("ana_grain_outwards", "Outwards", ""),
    ("ana_grain_round", "Round it", ""),
    ("ana_grain_along", "Along it", ""),
    ("ana_body_gone", "no longer there", ""),
    ("ana_left_out", "left out", ""),
    ("ana_as_beam", "computed as a bolt", ""),
    // Find Connections.
    (
        "prompt_ana_find",
        "OK finds the faces that touch and joins them; Find shows them first",
        "",
    ),
    ("prompt_ana_found", "OK takes over what was found", ""),
    ("f_ana_find_tolerance", "Largest gap", ""),
    ("f_ana_find_contacts", "Faces that touch", ""),
    ("f_ana_find_bolts", "Bolts", ""),
    ("ana_bolts_beams", "As beams that can be tightened", ""),
    ("ana_bolts_solids", "As solids", ""),
    ("f_ana_find", "Find", ""),
    ("f_ana_find_report", "Found", ""),
    ("f_ana_find_behaviour", "New connections are", ""),
    ("ana_as_proposed", "As proposed", ""),
    ("ana_found", "New connections: {}, known ones kept: {}", ""),
    (
        "ana_found_gone",
        "{} is no longer found; it stays until deleted",
        "",
    ),
    // Connection.
    (
        "prompt_ana_side_first",
        "Click the faces of the first side",
        "",
    ),
    (
        "prompt_ana_side_second",
        "Click the faces of the second side",
        "",
    ),
    (
        "prompt_ana_connection",
        "Choose what the sides can do to each other, then OK",
        "",
    ),
    (
        "prompt_ana_connections",
        "What is set goes to all chosen connections",
        "",
    ),
    ("f_ana_side_first", "First side", ""),
    ("f_ana_side_second", "Second side", ""),
    ("f_ana_side_groups", "Face groups on this side", ""),
    ("f_ana_swap", "Swap the sides", ""),
    ("f_ana_connection_count", "Connections", ""),
    ("f_ana_behaviour", "Behaviour", ""),
    ("ana_bonded", "Bonded", ""),
    ("ana_sliding", "Sliding, never parting", ""),
    ("ana_touching", "Touching, free to part", ""),
    ("ana_friction", "Touching with friction", ""),
    ("ana_rough", "Touching without sliding", ""),
    ("ana_bolt", "Bolt", ""),
    ("ana_spring", "Spring", ""),
    ("ana_weld", "Weld", ""),
    ("ana_glued", "Glued", ""),
    ("ana_joint", "Joint", ""),
    ("ana_strut", "Spring and Damper", ""),
    ("f_ana_friction", "Friction", ""),
    ("f_ana_friction_most", "It holds no more than, MPa (0: no limit)", ""),
    ("f_ana_wear_first", "Wear of the first side, 10\u{207b}\u{2076} mm\u{b3}/(N m) (0: none)", ""),
    ("f_ana_wear_second", "Wear of the second side, 10\u{207b}\u{2076} mm\u{b3}/(N m) (0: none)", ""),
    ("f_ana_wear_repeats", "The way is gone so many times", ""),
    ("err_ana_wear_repeats", "The way has to be gone more than 0 times", ""),
    ("f_ana_pressure_enters", "A pressure beside it enters where it opens", ""),
    ("f_ana_pressure_factor", "It is kept out by so many times its pressure", ""),
    ("err_ana_pressure_factor", "The pressure is kept out by a number above 0", ""),
    ("f_ana_preload", "Tightened to", ""),
    ("f_ana_bolt_class", "As its class allows", ""),
    ("f_ana_bolt_torque", "Tightening torque", ""),
    ("f_ana_bolt_class_note", "Rests on", ""),
    ("ana_bolt_class_none", "Force typed", ""),
    ("ana_bolt_class_note", "90 % of the yield strength, friction 0.12, coarse thread unless ordered otherwise", ""),
    ("f_ana_bolt_diameter", "Diameter", ""),
    ("f_ana_bolt_head", "Head diameter", ""),
    ("f_ana_stiff_x", "Stiffness X (N/mm)", ""),
    ("f_ana_stiff_y", "Stiffness Y (N/mm)", ""),
    ("f_ana_stiff_z", "Stiffness Z (N/mm)", ""),
    ("f_ana_turn_x", "Turning stiffness X (N\u{b7}m/rad)", ""),
    ("f_ana_turn_y", "Turning stiffness Y (N\u{b7}m/rad)", ""),
    ("f_ana_turn_z", "Turning stiffness Z (N\u{b7}m/rad)", ""),
    ("f_ana_alike", "The alike ones too", ""),
    ("f_ana_connection_on", "In use", ""),
    ("f_ana_measured", "Measured", ""),
    ("ana_measured", "{} touching, gap {} to {}", ""),
    ("f_ana_reason", "Why", ""),
    ("f_ana_start", "At the start", ""),
    ("ana_start_closed", "Just touching", ""),
    ("ana_start_drawn", "As drawn", ""),
    ("ana_start_gap", "With this gap", ""),
    ("f_ana_start_gap", "Gap, below zero a press fit", ""),
    ("f_ana_reach", "Joins up to a gap of (0: by the mesh)", ""),
    ("f_ana_same_size", "Same element size on both sides", ""),
    ("f_ana_same_mesh", "Same elements on both sides", ""),
    ("f_ana_mesh_body", "Body", ""),
    ("ana_all_bodies", "All bodies", ""),
    (
        "ana_warn_together",
        "{}: in a vibration its faces stay together and do not slide. Choose Bonded or Sliding to say otherwise",
        "",
    ),
    (
        "ana_warn_together_slides",
        "{}: in a vibration its faces stay together but slide on each other. Choose Bonded if they hold",
        "",
    ),
    (
        "ana_warn_friction",
        "{} has friction: on large faces computing takes minutes. Touching without friction is faster",
        "",
    ),
    // Face groups.
    ("f_ana_groups", "Face groups", ""),
    ("f_ana_group_name", "Name", ""),
    ("f_ana_fill", "Add", ""),
    ("ana_fill_picked", "Nothing", ""),
    ("ana_fill_size", "Faces of the same size", ""),
    ("ana_fill_radius", "Cylinders of the same radius", ""),
    ("ana_fill_pattern", "The copies of a pattern", ""),
    ("f_ana_group_count", "Faces in the group", ""),
    // The tree.
    ("ana_tree_bodies", "Bodies.1", ""),
    ("ana_tree_connections", "Connections.1", ""),
    ("ana_tree_groups", "Face Groups.1", ""),
    ("ana_tree_alike", "{} like {}", ""),
    ("ana_off", "not in use", ""),
    ("ana_joint_holding", "Holding", ""),
    ("ana_joint_sliding", "Sliding", ""),
    ("ana_joint_partly_open", "Partly open", ""),
    ("ana_joint_open", "Open", ""),
    // States.
    (
        "ana_missing_material_of",
        "{} has no material with the values this study needs",
        "",
    ),
    (
        "ana_missing_body",
        "the body {} is no longer there: leave it out or delete it",
        "",
    ),
    ("ana_missing_bodies", "every body is left out", ""),
    (
        "ana_missing_left_out",
        "{} stands on {}, which is left out",
        "",
    ),
    (
        "ana_missing_bolt",
        "the holes of {} moved: run Find Connections again",
        "",
    ),
    (
        "ana_warn_loose",
        "Nothing holds {}: join it to the others or restrain it",
        "",
    ),
    ("ana_warn_not_here", "Not all of the product is here. {}", ""),
    (
        "ana_warn_new_body",
        "{} is new and takes no part yet: open Bodies and click OK",
        "",
    ),
    (
        "ana_warn_joins_nothing",
        "{} joins nothing: a side is empty or on a body that takes no part",
        "",
    ),
    (
        "ana_warn_apart",
        "The sides of {} are {} mm apart, more than it reaches",
        "",
    ),
    // Refusals.
    ("err_ana_no_part", "Open the analysed document first", ""),
    (
        "err_ana_one_body",
        "The analysis has a single body: there is nothing to join",
        "",
    ),
    ("err_ana_no_body", "One body at least takes part", ""),
    (
        "err_ana_tolerance",
        "The largest gap must be above zero",
        "",
    ),
    (
        "err_ana_two_sides",
        "Click faces for both sides; only a spring or a joint can have one",
        "",
    ),
    (
        "err_ana_same_body",
        "Both sides are on one body: a connection joins two",
        "",
    ),
    ("err_ana_negative", "The value cannot be below zero", ""),
    ("err_ana_bolt_diameter", "Give the diameter of the bolt", ""),
    (
        "err_ana_bolt_head",
        "The head must be larger than the shank",
        "",
    ),
    ("err_ana_spring_none", "Give the spring a stiffness", ""),
    (
        "err_ana_group_name",
        "A group needs a name no other group has",
        "",
    ),
];
