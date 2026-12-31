// SPDX-License-Identifier: AGPL-3.0-or-later
//! The usage logic of every sketch and part command with inputs,
//! driven through `Session` on an L-bracket (pad, two counterbored holes, a
//! slot pocket, a rib, a fillet, a chamfer): the dialog opens at once with
//! its selection boxes, an empty selection is never an error, OK without
//! input says what is missing and keeps the dialog, pre-selection fills the
//! boxes, a command is one undo step, a redefinition from the tree opens
//! the stored values.

#[path = "support/complex.rs"]
mod complex;
#[path = "support/parts.rs"]
mod parts;

use complex::*;
use kangal_core::command::{FieldValue, Pick};
use kangal_core::i18n::{tr, Lang};
use kangal_core::naming::SubRef;
use kangal_core::session::Session;
use parts::*;

kangal_commands::install_for_tests!();

/// Commands of Part Design whose dialog needs a selection to finish, with
/// the key OK says when nothing was chosen.
const PART_DESIGN: &[(&str, &str)] = &[
    ("pad", "err_no_profile"),
    ("pocket", "err_no_profile"),
    ("shaft", "err_no_profile"),
    ("groove", "err_no_profile"),
    ("hole", "err_hole_no_face"),
    ("edge_fillet", "err_fillet_no_objects"),
    ("edge_chamfer", "err_chamfer_no_objects"),
    ("part_translation", "err_no_direction"),
    ("part_rotation", "err_no_rotation_axis"),
    ("part_symmetry", "err_no_symmetry_reference"),
    ("part_mirror", "err_mirror_no_element"),
    ("part_scaling", "err_no_scaling_reference"),
    ("rect_pattern", "err_pattern_no_direction"),
    ("circ_pattern", "err_pattern_no_axis"),
    ("user_pattern", "err_pattern_no_positions"),
    ("boolean_add", "err_bool_no_body"),
    ("boolean_remove", "err_bool_no_body"),
    ("boolean_intersect", "err_bool_no_body"),
    ("boolean_assemble", "err_bool_no_body"),
    ("ref_line", "err_ref_box_empty"),
    ("ref_plane", "err_ref_box_empty"),
    ("reorder", "err_reorder_no_feature"),
    ("deactivate", "err_deact_none"),
    ("activate", "err_act_none"),
];

/// Sketcher commands with a dialog, the same way.
const SKETCHER: &[(&str, &str)] = &[
    ("mirror", "err_modify_elements"),
    ("symmetry", "err_modify_elements"),
    ("translate", "err_modify_elements"),
    ("rotate", "err_modify_elements"),
    ("scale", "err_modify_elements"),
    ("offset", "err_modify_elements"),
    ("constraint_dialog", "err_select_to_constrain"),
];

fn has_empty_active_box(s: &Session) -> bool {
    s.dialog().unwrap().iter().any(|f| {
        matches!(
            f.value,
            FieldValue::Slot {
                filled: None,
                active: true
            }
        )
    })
}

fn sweep(s: &mut Session, commands: &[(&str, &str)]) {
    for &(id, missing) in commands {
        s.click_empty();
        let (features, depth) = (feature_count(s), s.cx.doc.undo_depth());
        assert!(s.run(id), "{id} starts with nothing selected");
        assert_eq!(s.error, None, "{id}: an empty selection is no error");
        assert!(s.dialog().is_some(), "{id}: the dialog opens at once");
        assert!(
            has_empty_active_box(s),
            "{id}: an empty selection box waits for the first pick"
        );
        s.ok();
        assert_eq!(s.error, Some(missing), "{id}: what OK says");
        assert_eq!(s.active_id(), Some(id), "{id}: the dialog stays open");
        assert_eq!(feature_count(s), features, "{id}");
        assert_eq!(s.cx.doc.undo_depth(), depth, "{id}: nothing to undo");
        s.cancel();
    }
}

#[test]
fn every_part_design_dialog_opens_at_once_and_ok_without_input_names_what_is_missing() {
    let mut s = Session::new();
    bracket(&mut s);
    sweep(&mut s, PART_DESIGN);
}

#[test]
fn every_sketcher_dialog_opens_at_once_and_ok_without_input_names_what_is_missing() {
    let mut s = Session::new();
    bracket_base(&mut s);
    sketch_on_face(&mut s, v3(40.0, 4.0, 40.0));
    rectangle(&mut s, v2(10.0, 10.0), v2(30.0, 20.0));
    sweep(&mut s, SKETCHER);
}

/// The messages OK gives without input speak like the status bar: an
/// instruction ("Select ..."), one style, no full stop.
#[test]
fn the_missing_input_messages_are_instructions_in_one_style() {
    for &(id, key) in PART_DESIGN.iter().chain(SKETCHER) {
        let text = tr(Lang::En, key);
        assert!(text.starts_with("Select"), "{id}: {key} = {text:?}");
        assert!(!text.ends_with('.'), "{id}: {key} = {text:?}");
    }
}

/// Selection -> command (0.2): what is selected before the command
/// fills the matching box.
#[test]
fn a_selection_made_before_the_command_fills_its_box() {
    let mut s = Session::new();
    bracket(&mut s);
    let hole = id(&s, "Hole.1");
    let plane = id(&s, "yz plane");
    let body = id(&s, "PartBody");
    let edge = v3(80.0, 0.0, 20.0);

    s.click_empty();
    click_edge(&mut s, edge, false);
    run(&mut s, "edge_fillet");
    assert!(matches!(
        slot(&s, "f_fillet_objects"),
        Some(Pick::Sub(_, SubRef::Edge(_)))
    ));
    s.cancel();

    s.click_empty();
    click_face(&mut s, v3(40.0, 8.0, 30.0), false);
    run(&mut s, "hole");
    assert!(matches!(slot(&s, "f_hole_face"), Some(Pick::Face(_))));
    assert!(matches!(slot(&s, "f_hole_position"), Some(Pick::Point(_))));
    s.cancel();

    for command in ["rect_pattern", "circ_pattern", "user_pattern"] {
        s.click_empty();
        s.click(hole, false);
        run(&mut s, command);
        assert_eq!(
            slot(&s, "f_pat_objects"),
            Some(Pick::Feature(hole)),
            "{command}"
        );
        s.cancel();
    }

    s.click_empty();
    s.click(plane, false);
    run(&mut s, "part_mirror");
    assert_eq!(slot(&s, "f_mirror_element"), Some(Pick::Feature(plane)));
    s.cancel();

    s.click_empty();
    s.click(body, false);
    run(&mut s, "boolean_add");
    assert_eq!(slot(&s, "f_bool_add"), Some(Pick::Feature(body)));
    s.cancel();

    // A planar face selected before Sketch: the Sketcher opens on it.
    s.click_empty();
    click_face(&mut s, v3(40.0, 4.0, 40.0), false);
    run(&mut s, "sketch");
    assert!(s.cx.active_sketch.is_some());
}

/// The hole position after a face was selected first.
fn preselected_hole_position(at: kangal_core::DVec3) -> kangal_core::DVec3 {
    let mut s = Session::new();
    bracket(&mut s);
    s.click_empty();
    click_face(&mut s, at, false);
    run(&mut s, "hole");
    match slot(&s, "f_hole_position") {
        Some(Pick::Point(p)) => p,
        other => panic!("{other:?}"),
    }
}

/// A hole is placed where the face was clicked, also when the face was
/// selected before the command: the session keeps the click point with the
/// selected face.
#[test]
fn a_face_selected_before_hole_places_the_hole_where_it_was_clicked() {
    let at = v3(40.0, 8.0, 30.0);
    let p = preselected_hole_position(at);
    assert!(p.distance(at) < 1e-6, "{p}");
}

/// The usual defaults: Pad 20 mm (Pocket opens with 10), Hole
/// diameter and depth 10 mm, Edge Fillet radius 5 mm, Circular Pattern
/// four instances every 45 degrees, Offset plane 20 mm.
#[test]
fn new_dialogs_open_with_their_defaults() {
    let mut s = Session::new();
    bracket(&mut s);
    let check = |s: &mut Session, id: &str, key: &str, want: FieldValue| {
        s.click_empty();
        run(s, id);
        assert_eq!(row(s, key), want, "{id} {key}");
        s.cancel();
    };
    check(&mut s, "pad", "f_length", FieldValue::Length(20.0));
    check(&mut s, "pocket", "f_length", FieldValue::Length(10.0));
    // The bracket's own holes are remembered for the next Hole; the
    // defaults are what a session starts with.
    s.cx.memory.hole = None;
    check(&mut s, "hole", "f_hole_diameter", FieldValue::Length(10.0));
    check(&mut s, "hole", "f_hole_depth", FieldValue::Length(10.0));
    check(
        &mut s,
        "edge_fillet",
        "f_fillet_radius",
        FieldValue::Length(5.0),
    );
    check(&mut s, "ref_plane", "f_pl_offset", FieldValue::Length(20.0));
    s.click_empty();
    run(&mut s, "circ_pattern");
    assert!(matches!(
        row(&s, "f_cp_instances"),
        FieldValue::Integer { value: 4, .. }
    ));
    assert_eq!(row(&s, "f_cp_angle"), FieldValue::Angle(45f64.to_radians()));
}

/// One command, one undo step: a chamfer added to the finished bracket is
/// undone by one Undo and comes back with one Redo.
#[test]
fn a_feature_is_one_undo_step() {
    let mut s = Session::new();
    let b = bracket(&mut s);
    let body = b.pad;
    let body = s.cx.doc.body_of(body).unwrap();
    let (depth, v) = (s.cx.doc.undo_depth(), volume(&s, body));
    chamfer(&mut s, &[v3(0.0, 0.0, 20.0)], 1.0).expect("chamfer");
    assert_eq!(s.cx.doc.undo_depth(), depth + 1);
    let v2_ = volume(&s, body);
    assert!(v2_ < v);
    run(&mut s, "undo");
    assert!(rel_close(volume(&s, body), v, 1e-12));
    run(&mut s, "redo");
    assert!(rel_close(volume(&s, body), v2_, 1e-12));
}

/// Redefinition from the tree opens the stored values; Cancel changes
/// nothing; OK without a change is no modification (the Undo list
/// does not grow).
#[test]
fn ok_in_an_unchanged_definition_adds_no_undo_step() {
    let mut s = Session::new();
    let b = bracket(&mut s);
    let fillet = b.fillet.expect("fillet");
    for f in [
        b.pad,
        b.holes[0],
        b.slot,
        fillet,
        b.chamfer.expect("chamfer"),
    ] {
        s.click_empty();
        let (depth, text) = (s.cx.doc.undo_depth(), s.cx.doc.to_json_at(None));
        s.activate(f);
        assert!(s.active_id().is_some(), "{} opens its dialog", name(&s, f));
        s.ok();
        assert_eq!(s.cx.doc.to_json_at(None), text);
        assert_eq!(
            s.cx.doc.undo_depth(),
            depth,
            "{}: an empty undo step",
            name(&s, f)
        );
    }
}

/// A plate 60 x 30 x 8 with a pocket sketch larger than the plate on its
/// top face, the Pocket dialog open on it, 20 deep.
fn pocket_removing_everything(s: &mut Session) {
    let sk = sketch_on(s, "xy plane");
    rectangle(s, v2(0.0, 0.0), v2(60.0, 30.0));
    exit(s);
    pad(s, sk, 8.0);
    sketch_on_face(s, v3(30.0, 15.0, 8.0));
    rectangle(s, v2(-50.0, -50.0), v2(150.0, 150.0));
    let sk2 = exit(s);
    start_on(s, "pocket", sk2);
    length(s, "f_length", 20.0);
}

/// One rule for OK: a result that cannot be made now is refused in the dialog
/// with the reason, as Pad (length 0), Edge Fillet and Chamfer (do not fit) do;
/// only a later change fails in the tree. A Pocket that removes all the
/// material is refused too: the dialogs combine their tool with the body as the
/// update will.
#[test]
fn ok_on_a_pocket_that_removes_all_material_is_refused_like_the_others() {
    let mut s = Session::new();
    pocket_removing_everything(&mut s);
    let depth = s.cx.doc.undo_depth();
    s.ok();
    assert_eq!(s.active_id(), Some("pocket"), "the dialog stays open");
    assert_eq!(s.error, Some("err_pocket_empty"));
    assert_eq!(s.cx.doc.undo_depth(), depth);
    assert!(errors(&s).is_empty());
    s.cancel();
    // Pad with length 0 is refused in its dialog.
    let sk = sketch_on(&mut s, "yz plane");
    rectangle(&mut s, v2(0.0, 0.0), v2(5.0, 5.0));
    exit(&mut s);
    start_on(&mut s, "pad", sk);
    s.set_field("f_length", FieldValue::Length(0.0));
    s.ok();
    assert_eq!((s.error, s.active_id()), (Some("err_length"), Some("pad")));
}

#[test]
fn redefinition_opens_the_stored_values_and_cancel_changes_nothing() {
    let mut s = Session::new();
    let b = bracket(&mut s);
    let fillet = b.fillet.expect("fillet");
    s.click_empty();
    let (depth, text) = (s.cx.doc.undo_depth(), s.cx.doc.to_json_at(None));
    s.activate(fillet);
    assert_eq!(row(&s, "f_fillet_radius"), FieldValue::Length(5.0));
    length(&mut s, "f_fillet_radius", 4.0);
    s.cancel();
    assert_eq!(s.cx.doc.to_json_at(None), text);
    assert_eq!(s.cx.doc.undo_depth(), depth);
    s.activate(b.holes[0]);
    assert_eq!(row(&s, "f_hole_diameter"), FieldValue::Length(8.0));
    s.cancel();
}
