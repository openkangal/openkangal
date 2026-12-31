// SPDX-License-Identifier: AGPL-3.0-or-later
//! Screenshots of bodies, patterns, graphic properties and visibility.

use super::*;

/// The Translate Definition dialog: an L-shaped block moved along the zx
/// plane's normal, its preview beside it.
#[test]
fn translation_dialog_with_preview() {
    use kangal_core::command::FieldValue;
    use kangal_core::sketch::SketchEntity;
    use kangal_core::DVec2;
    let _gpu = gpu();
    let mut h = harness();
    let s = &mut h.state_mut().session;
    s.run("sketch");
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let sk = s.cx.active_sketch.unwrap();
    let p = |x: f64, y: f64| DVec2::new(x, y);
    let pts = [
        p(0.0, 0.0),
        p(40.0, 0.0),
        p(40.0, 12.0),
        p(14.0, 12.0),
        p(14.0, 30.0),
        p(0.0, 30.0),
    ];
    let sketch = s.cx.doc.sketch_mut(sk).unwrap();
    for i in 0..pts.len() {
        sketch.add(SketchEntity::Line {
            a: pts[i],
            b: pts[(i + 1) % pts.len()],
        });
    }
    s.run("exit_sketch");
    s.run("pad");
    s.set_field("f_length", FieldValue::Length(10.0));
    s.ok();
    s.click_empty();
    s.run("fit_all");
    h.run_steps(60);
    let s = &mut h.state_mut().session;
    s.run("part_translation");
    let zx = s.cx.doc.state.features[2].id;
    s.click(zx, false);
    s.set_field("f_tr_distance", FieldValue::Length(-20.0));
    assert!(s.preview.is_some());
    assert_eq!(s.active_id(), Some("part_translation"));
    snap(&mut h, "translation_dialog_with_preview");
}

/// PartBody (a 40 x 20 x 10 block) and Body.2 (a taller bar crossing it), two
/// standalone bodies; Body.2 in work.
fn two_bodies(s: &mut Session) {
    use kangal_core::command::FieldValue;
    super::shaft_tests::profile_sketch(s, [0.0, 0.0, 40.0, 20.0], false);
    s.run("pad");
    s.set_field("f_length", FieldValue::Length(10.0));
    s.ok();
    s.click_empty();
    s.run("insert_body");
    super::shaft_tests::profile_sketch(s, [20.0, 5.0, 60.0, 15.0], false);
    s.run("pad");
    s.set_field("f_length", FieldValue::Length(25.0));
    s.ok();
    s.click_empty();
    s.run("fit_all");
}

/// Two standalone bodies: both drawn, each in the tree with its features,
/// Body.2 underlined (in work).
#[test]
fn two_standalone_bodies() {
    let _gpu = gpu();
    let mut h = harness();
    two_bodies(&mut h.state_mut().session);
    h.run_steps(60);
    assert_eq!(h.state().session.visible().solids.len(), 2);
    snap(&mut h, "two_standalone_bodies");
}

/// The Add dialog with both boxes filled and the operated body's preview.
#[test]
fn add_dialog_with_both_boxes() {
    let _gpu = gpu();
    let mut h = harness();
    two_bodies(&mut h.state_mut().session);
    h.run_steps(60);
    let s = &mut h.state_mut().session;
    let body2 = s.cx.doc.bodies().into_iter().nth(1).expect("Body.2");
    s.click(body2, false);
    s.run("boolean_add");
    assert_eq!(s.active_id(), Some("boolean_add"));
    assert!(s.preview.is_some());
    snap(&mut h, "add_dialog_with_both_boxes");
}

/// The tree after Add: Body.2 under Add.1 in PartBody, one solid drawn.
#[test]
fn tree_after_add() {
    let _gpu = gpu();
    let mut h = harness();
    two_bodies(&mut h.state_mut().session);
    let s = &mut h.state_mut().session;
    let body2 = s.cx.doc.bodies().into_iter().nth(1).expect("Body.2");
    s.click(body2, false);
    s.run("boolean_add");
    s.ok();
    assert_eq!(s.error, None);
    s.click_empty();
    h.run_steps(60);
    assert_eq!(h.state().session.visible().solids.len(), 1);
    snap(&mut h, "tree_after_add");
}

/// A sketch on the xy plane: a closed polygon and circles.
pub(super) fn pattern_sketch(
    s: &mut Session,
    polygon: &[(f64, f64)],
    circles: &[((f64, f64), f64)],
) {
    use kangal_core::sketch::SketchEntity;
    use kangal_core::DVec2;
    s.click_empty();
    s.run("sketch");
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let sk = s.cx.active_sketch.unwrap();
    let sketch = s.cx.doc.sketch_mut(sk).unwrap();
    let p = |(x, y): (f64, f64)| DVec2::new(x, y);
    for i in 0..polygon.len() {
        sketch.add(SketchEntity::Line {
            a: p(polygon[i]),
            b: p(polygon[(i + 1) % polygon.len()]),
        });
    }
    for &(c, radius) in circles {
        sketch.add(SketchEntity::Circle {
            center: p(c),
            radius,
        });
    }
    s.run("exit_sketch");
}

/// The block 60 x 40 x 10 with a round pocket at (10, 10).
pub(super) fn block_with_one_hole(s: &mut Session) {
    use kangal_core::command::FieldValue;
    pattern_sketch(
        s,
        &[(0.0, 0.0), (60.0, 0.0), (60.0, 40.0), (0.0, 40.0)],
        &[],
    );
    s.run("pad");
    s.set_field("f_length", FieldValue::Length(10.0));
    s.ok();
    pattern_sketch(s, &[], &[((10.0, 10.0), 3.0)]);
    s.run("pocket");
    s.set_field("f_length", FieldValue::Length(5.0));
    s.set_field("f_reversed", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
}

/// The Rectangular Pattern dialog on a pocket, 3 x 2, with the preview of
/// the six holes drawn instead of the body.
#[test]
fn rect_pattern_dialog_with_preview() {
    use kangal_core::command::FieldValue;
    let _gpu = gpu();
    let mut h = harness();
    let s = &mut h.state_mut().session;
    block_with_one_hole(s);
    s.run("fit_all");
    h.run_steps(60);
    let s = &mut h.state_mut().session;
    s.run("rect_pattern");
    let (yz, zx) = (s.cx.doc.state.features[1].id, s.cx.doc.state.features[2].id);
    s.click(yz, false);
    s.set_field(
        "f_pat_instances2",
        FieldValue::Integer {
            value: 2,
            min: 1,
            max: 1000,
        },
    );
    s.set_field(
        "f_pat_reference2",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.click(zx, false);
    assert!(s.preview.is_some());
    assert_eq!(s.active_id(), Some("rect_pattern"));
    snap(&mut h, "rect_pattern_dialog_with_preview");
}

/// A disc with six holes in a complete crown, after OK.
#[test]
fn circular_pattern_result() {
    use kangal_core::command::FieldValue;
    use kangal_core::naming::{FaceName, Role, SubName};
    use kangal_core::sketch::ElementId;
    let _gpu = gpu();
    let mut h = harness();
    let s = &mut h.state_mut().session;
    // The disc below the xy plane, the hole from its top face down.
    pattern_sketch(s, &[], &[((0.0, 0.0), 30.0)]);
    s.run("pad");
    s.set_field("f_length", FieldValue::Length(10.0));
    s.set_field("f_reversed", FieldValue::Bool(true));
    s.ok();
    let disc = s.cx.doc.state.features.last().unwrap().id;
    pattern_sketch(s, &[], &[((20.0, 0.0), 4.0)]);
    s.run("pocket");
    s.set_field("f_length", FieldValue::Length(5.0));
    s.ok();
    assert_eq!(s.error, None);
    s.click_empty();
    s.run("circ_pattern");
    let part = s.cx.doc.main_body().unwrap();
    let rim = FaceName::new(disc, Role::Side, ElementId(1), 0);
    let sub =
        s.cx.build
            .shape(part)
            .unwrap()
            .resolve(&SubName::Face(rim))
            .unwrap();
    s.click_sub(part, sub, false);
    // The pocket, the last feature, is already the object.
    s.set_field(
        "f_cp_mode",
        FieldValue::Choice {
            options: kangal_commands::commands::ANGULAR_MODES,
            selected: 3,
        },
    );
    s.set_field(
        "f_cp_instances",
        FieldValue::Integer {
            value: 6,
            min: 1,
            max: 1000,
        },
    );
    s.ok();
    assert_eq!(s.error, None);
    assert!(s.cx.build.errors.is_empty());
    s.click_empty();
    s.run("fit_all");
    snap(&mut h, "circular_pattern_result");
}

/// The Mirror dialog on an L-shaped pad across its side face, with the
/// preview of both halves.
#[test]
fn mirror_dialog_with_preview() {
    use kangal_core::command::FieldValue;
    use kangal_core::naming::{FaceName, Role, SubName};
    use kangal_core::sketch::ElementId;
    let _gpu = gpu();
    let mut h = harness();
    let s = &mut h.state_mut().session;
    pattern_sketch(
        s,
        &[
            (0.0, 0.0),
            (40.0, 0.0),
            (40.0, 10.0),
            (10.0, 10.0),
            (10.0, 30.0),
            (0.0, 30.0),
        ],
        &[],
    );
    s.run("pad");
    s.set_field("f_length", FieldValue::Length(10.0));
    s.ok();
    let pad = s.cx.doc.state.features.last().unwrap().id;
    s.click_empty();
    s.run("fit_all");
    h.run_steps(60);
    let s = &mut h.state_mut().session;
    s.run("part_mirror");
    let part = s.cx.doc.main_body().unwrap();
    let face = FaceName::new(pad, Role::Side, ElementId(6), 0);
    let sub =
        s.cx.build
            .shape(part)
            .unwrap()
            .resolve(&SubName::Face(face))
            .unwrap();
    s.click_sub(part, sub, false);
    assert!(s.preview.is_some());
    assert_eq!(s.active_id(), Some("part_mirror"));
    snap(&mut h, "mirror_dialog_with_preview");
}

/// Update Diagnosis after a change made the pocket fail: the failed
/// feature with its reason, Edit..., Delete and Close.
#[test]
fn update_diagnosis_window() {
    let _gpu = gpu();
    let mut h = harness();
    super::update_tests::failing_part(&mut h);
    snap(&mut h, "update_diagnosis_window");
}

// ---- graphic properties ---------------------------------------------

/// Chooses row `key` of the open Properties window by its option index; a
/// colour row by the index of the palette list it replaced (1 to 10: the
/// standard colours of the colour picker).
fn choose(s: &mut Session, key: &str, selected: usize) {
    use kangal_core::command::FieldValue;
    let options = match key {
        "p_line_width" => kangal_commands::commands::LINE_WIDTHS,
        "p_line_type" => kangal_commands::commands::LINE_TYPES,
        _ => {
            let rgb = kangal_core::graphics::STANDARD_COLOURS[selected - 1].1;
            let value = FieldValue::Colour {
                rgb,
                default: false,
                mixed: false,
                can_default: true,
            };
            s.set_field(key, value);
            return;
        }
    };
    s.set_field(key, FieldValue::Choice { options, selected });
}

/// A 60 x 40 x 10 block (Pad.1) with a 20 x 20 boss on top (Pad.2, z 10 to 25).
fn block_with_boss(s: &mut Session) {
    use kangal_core::command::FieldValue;
    pattern_sketch(
        s,
        &[(0.0, 0.0), (60.0, 0.0), (60.0, 40.0), (0.0, 40.0)],
        &[],
    );
    s.run("pad");
    s.set_field("f_length", FieldValue::Length(10.0));
    s.ok();
    pattern_sketch(
        s,
        &[(20.0, 10.0), (40.0, 10.0), (40.0, 30.0), (20.0, 30.0)],
        &[],
    );
    s.run("pad");
    s.set_field("f_length", FieldValue::Length(25.0));
    s.set_field("f_length2", FieldValue::Length(-10.0));
    s.ok();
    assert_eq!(s.error, None);
    s.click_empty();
}

/// The Properties window on a boss, a colour and a transparency chosen: the
/// preview is drawn live (the selection is not painted over it).
#[test]
fn properties_dialog_graphic() {
    use kangal_core::command::FieldValue;
    let _gpu = gpu();
    let mut h = harness();
    let s = &mut h.state_mut().session;
    block_with_boss(s);
    let boss = s.cx.doc.state.features.last().unwrap().id;
    s.run("fit_all");
    s.click(boss, false);
    assert!(s.run("object_properties"));
    choose(s, "p_fill", 7);
    s.set_field(
        "p_transparency",
        FieldValue::Integer {
            value: 30,
            min: 0,
            max: 100,
        },
    );
    assert!(s.cx.doc.state.graphics.is_empty(), "previewed, not stored");
    snap(&mut h, "properties_dialog_graphic");
}

/// A body colour, a feature coloured differently, a face override, a half
/// transparent second body and a dashed sketch, after OK.
#[test]
fn coloured_faces_result() {
    use kangal_core::command::FieldValue;
    use kangal_core::naming::{Role, SubName};
    let _gpu = gpu();
    let mut h = harness();
    let s = &mut h.state_mut().session;
    block_with_boss(s);
    let body = s.cx.doc.main_body().unwrap();
    let pads: Vec<_> =
        s.cx.doc
            .state
            .features
            .iter()
            .filter(|f| f.name.starts_with("Pad."))
            .map(|f| f.id)
            .collect();
    // The body orange, the boss green, one side face of the block red.
    s.click(body, false);
    assert!(s.run("object_properties"));
    choose(s, "p_fill", 5);
    s.ok();
    s.click(pads[1], false);
    assert!(s.run("object_properties"));
    choose(s, "p_fill", 7);
    s.ok();
    let shape = s.cx.build.shape(body).unwrap();
    let side = shape
        .faces
        .iter()
        .copied()
        .find(|f| f.feature == pads[0] && f.role == Role::Side && f.element.0 == 3)
        .unwrap();
    let sub = shape.resolve(&SubName::Face(side)).unwrap();
    s.click_empty();
    s.click_sub(body, sub, false);
    assert!(s.run("object_properties"));
    choose(s, "p_fill", 4);
    s.ok();
    // A second body, half transparent blue.
    s.run("insert_body");
    pattern_sketch(
        s,
        &[(70.0, 0.0), (100.0, 0.0), (100.0, 30.0), (70.0, 30.0)],
        &[],
    );
    s.run("pad");
    s.set_field("f_length", FieldValue::Length(20.0));
    s.ok();
    assert_eq!(s.error, None);
    let body2 = s.cx.doc.bodies()[1];
    s.click_empty();
    s.click(body2, false);
    assert!(s.run("object_properties"));
    choose(s, "p_fill", 9);
    s.set_field(
        "p_transparency",
        FieldValue::Integer {
            value: 50,
            min: 0,
            max: 100,
        },
    );
    s.ok();
    // A dashed, thick, green sketch of its own.
    pattern_sketch(s, &[], &[((-30.0, 20.0), 12.0)]);
    let sketch = s.cx.doc.state.features.last().unwrap().id;
    s.click_empty();
    s.click(sketch, false);
    assert!(s.run("object_properties"));
    choose(s, "p_line_color", 7);
    choose(s, "p_line_width", 3);
    choose(s, "p_line_type", 2);
    s.ok();
    assert_eq!(s.error, None);
    s.click_empty();
    s.run("fit_all");
    snap(&mut h, "coloured_faces_result");
}

/// Swap Visible Space: Body.2 is hidden, the swapped view shows it alone on
/// the green background of the no-show space (the navigation bar's button is
/// checked).
#[test]
fn swap_visible_space() {
    let _gpu = gpu();
    let mut h = harness();
    two_bodies(&mut h.state_mut().session);
    h.run_steps(60);
    let s = &mut h.state_mut().session;
    let body2 = s.cx.doc.bodies().into_iter().nth(1).expect("Body.2");
    s.click(body2, false);
    assert!(s.run("hide_show"));
    s.click_empty();
    assert_eq!(s.visible().solids.len(), 1, "Body.1 is shown");
    press(&mut h, "Swap Visible Space");
    let s = &h.state().session;
    assert!(s.space_swapped());
    let solids = s.visible().solids;
    assert_eq!(solids.len(), 1, "only the hidden body");
    assert_eq!(solids[0].feature, body2);
    snap(&mut h, "swap_visible_space");
}

/// The Point tool in its Using Coordinates mode, in a sketch: the settings
/// are the dialog (mode row, reference note, coordinates, H and V), and the
/// point to be made shows in the view.
#[test]
fn point_coordinates_window() {
    use kangal_core::command::FieldValue;
    let _gpu = gpu();
    let mut h = harness();
    rectangle_sketch(&mut h);
    h.run_steps(30);
    press(&mut h, "Point by Using Coordinates");
    assert_eq!(h.state().session.active_id(), Some("point_coordinates"));
    let s = &mut h.state_mut().session;
    s.set_field("pc_h", FieldValue::Length(25.0));
    s.set_field("pc_v", FieldValue::Length(12.0));
    snap(&mut h, "point_coordinates_window");
}
