// SPDX-License-Identifier: AGPL-3.0-or-later
//! Shaft and Groove, driven through the session like a user.

use crate::command::{FieldValue, FileRequest, Pick, SelFilter};
use crate::doc::{Document, FeatureId, FeatureKind, Revolution};
use crate::export;
use crate::naming::{FaceName, Role, SubName, SubRef};
use crate::session::Session;
use crate::sketch::{ElementId, ElementRole, SketchEntity};
use glam::{DVec2, DVec3};
use kangal_kernel::brep::Surface;
use std::f64::consts::{PI, TAU};

fn id_of(s: &Session, name: &str) -> FeatureId {
    s.cx.doc
        .state
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no {name}"))
        .id
}

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn line(a: DVec2, b: DVec2) -> SketchEntity {
    SketchEntity::Line { a, b }
}

/// The rectangle [x0, x1] x [y0, y1] in sketch coordinates.
fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<SketchEntity> {
    let p = [v(x0, y0), v(x1, y0), v(x1, y1), v(x0, y1)];
    (0..4).map(|i| line(p[i], p[(i + 1) % 4])).collect()
}

/// A sketch on the plane feature `plane` with `curves` (element ids 1, 2,
/// ... in order) and, when `axis` is given, an Axis line from `axis.0` to
/// `axis.1` (the last element). Leaves the Sketcher with it selected.
fn sketch(
    s: &mut Session,
    plane: &str,
    curves: &[SketchEntity],
    axis: Option<(DVec2, DVec2)>,
) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    let p = id_of(s, plane);
    s.click(p, false);
    let id = s.cx.active_sketch.expect("the plane was accepted");
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    for c in curves {
        sk.add((c).clone());
    }
    if let Some((a, b)) = axis {
        let e = sk.add(line(a, b));
        sk.set_role(e, ElementRole::Axis);
    }
    assert!(s.run("exit_sketch"));
    id
}

/// The sketch y axis (world y on the xy plane), from 0 to 100.
const Y_AXIS: Option<(DVec2, DVec2)> = Some((DVec2::ZERO, DVec2::new(0.0, 100.0)));

/// Runs Shaft or Groove on the selected sketch with these fields, then OK.
fn revolve(s: &mut Session, command: &str, fields: &[(&str, FieldValue)]) -> FeatureId {
    assert!(s.run(command));
    for (key, value) in fields {
        s.set_field(key, *value);
    }
    s.ok();
    assert_eq!(s.error, None, "{command} was refused");
    assert_eq!(s.active_id(), None);
    s.cx.doc.state.features.last().unwrap().id
}

fn deg(d: f64) -> FieldValue {
    FieldValue::Angle(d.to_radians())
}

fn field(s: &Session, key: &str) -> Option<FieldValue> {
    s.dialog()?
        .into_iter()
        .find(|f| f.key == key)
        .map(|f| f.value)
}

/// After a direct edit of the document (as a test may make it): update.
fn rebuild(s: &mut Session) {
    s.cx.build = crate::build::build(&s.cx.doc);
}

/// The body's volume; checks the solid first.
fn volume(s: &Session) -> f64 {
    assert_eq!(s.cx.build.shapes.len(), 1, "one solid per body");
    let shape = &s.cx.build.shapes[0];
    assert_eq!(kangal_kernel::check_solid(&shape.solid), Ok(()));
    shape.mesh.volume()
}

/// Mesh volumes of curved faces are a little short of the exact ones.
fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 5e-3 * b.abs().max(1.0)
}

fn face_named(s: &Session, feature: FeatureId, role: Role, element: u32) -> Option<usize> {
    let shape = s.cx.build.shape(feature)?;
    let name = SubName::Face(FaceName {
        feature,
        role,
        element: ElementId(element),
        piece: 0,
        instance: None,
        seen: None,
    });
    match shape.resolve(&name) {
        Ok(SubRef::Face(f)) => Some(f),
        _ => None,
    }
}

fn bounds(s: &Session) -> (DVec3, DVec3) {
    s.cx.build.shapes[0].mesh.bounds().unwrap()
}

/// A tube profile: [10, 20] x [0, 30] beside the y axis (elements 1..=4:
/// bottom, outer side, top, inner side; the axis is element 5).
fn tube_sketch(s: &mut Session) -> FeatureId {
    sketch(s, "xy plane", &rect(10.0, 0.0, 20.0, 30.0), Y_AXIS)
}

const TUBE: f64 = PI * (400.0 - 100.0) * 30.0;

#[test]
fn shaft_both_flows_full_turn_and_partial_angles() {
    // Selection -> command: the sketch is selected after Finish Sketch, and
    // its Axis fills the Axis box.
    let mut s = Session::new();
    let sk = tube_sketch(&mut s);
    assert!(s.run("shaft"));
    assert_eq!(
        field(&s, "f_profile"),
        Some(FieldValue::Slot {
            filled: Some(Pick::Feature(sk)),
            active: true
        })
    );
    assert_eq!(
        field(&s, "f_revolve_axis"),
        Some(FieldValue::Slot {
            filled: Some(Pick::Element(sk, ElementId(5))),
            active: false
        })
    );
    assert_eq!(field(&s, "f_first_angle"), Some(FieldValue::Angle(TAU)));
    assert_eq!(
        s.pick_name(&Pick::Element(sk, ElementId(5))),
        "Sketch.1\\Axis.5"
    );
    let preview = s.preview.as_ref().expect("a preview");
    assert!(close(preview.volume(), TUBE));
    s.ok();
    assert_eq!(s.error, None);
    let shaft = id_of(&s, "Shaft.1");
    assert!(close(volume(&s), TUBE));
    assert!(s.cx.doc.feature(sk).unwrap().hidden, "the sketch is hidden");
    assert_eq!(s.cx.doc.tree().last(), Some(&(sk, 3)), "under the shaft");
    // A full turn: two cylinders and two annuli, no caps.
    let shape = s.cx.build.shape(shaft).unwrap();
    assert_eq!(shape.solid.faces.len(), 4);
    assert!(shape.faces.iter().all(|f| f.role == Role::Side));

    // Command -> selection, partial: 90 degrees, then 90 + 45 on both sides.
    let mut s = Session::new();
    let sk = tube_sketch(&mut s);
    s.click_empty();
    assert!(s.run("shaft"));
    assert_eq!(s.request().pick, Some(SelFilter::Profile));
    assert_eq!(s.prompt(), "Select a sketch as the profile");
    assert!(s.preview.is_none());
    s.click(sk, false);
    s.set_field("f_first_angle", deg(90.0));
    s.ok();
    assert_eq!(s.error, None);
    assert!(close(volume(&s), TUBE / 4.0));
    let shaft = id_of(&s, "Shaft.1");
    assert!(face_named(&s, shaft, Role::StartCap, 1).is_some());
    assert!(face_named(&s, shaft, Role::EndCap, 1).is_some());

    // Redefine by double-click: the dialog opens with the stored values.
    s.activate(shaft);
    assert_eq!(s.active_id(), Some("shaft"));
    assert_eq!(field(&s, "f_first_angle"), Some(deg(90.0)));
    s.set_field("f_second_angle", deg(45.0));
    s.ok();
    assert!(close(volume(&s), TUBE * 135.0 / 360.0));
    // Undo goes back to 90 degrees, redo to 135.
    s.run("undo");
    assert!(close(volume(&s), TUBE / 4.0));
    s.run("redo");
    assert!(close(volume(&s), TUBE * 135.0 / 360.0));
}

#[test]
fn the_angles_turn_right_handed_and_reverse_swaps_them() {
    // About +y a positive turn takes +x towards -z.
    let side = |first: f64, second: f64, reversed: bool| {
        let mut s = Session::new();
        tube_sketch(&mut s);
        revolve(
            &mut s,
            "shaft",
            &[
                ("f_first_angle", deg(first)),
                ("f_second_angle", deg(second)),
                ("f_reversed", FieldValue::Bool(reversed)),
            ],
        );
        let (lo, hi) = bounds(&s);
        assert!(close(volume(&s), TUBE * (first + second) / 360.0));
        (lo.z, hi.z)
    };
    let (lo, hi) = side(90.0, 0.0, false);
    assert!(lo < -19.0 && hi.abs() < 1e-9, "{lo} {hi}");
    let (lo, hi) = side(90.0, 0.0, true);
    assert!(lo.abs() < 1e-9 && hi > 19.0, "{lo} {hi}");
    let (lo, hi) = side(0.0, 90.0, false);
    assert!(
        lo.abs() < 1e-9 && hi > 19.0,
        "the second angle turns the other way"
    );
    let (lo, hi) = side(30.0, 90.0, false);
    assert!(lo < -9.9 && hi > 19.0, "{lo} {hi}");
}

#[test]
fn a_profile_touching_the_axis_makes_a_closed_solid() {
    // A solid cylinder (one side on the axis), and a dome: a quarter disc
    // whose arc ends on the axis (a sphere with a pole).
    let mut s = Session::new();
    sketch(&mut s, "xy plane", &rect(0.0, 0.0, 15.0, 40.0), Y_AXIS);
    revolve(&mut s, "shaft", &[]);
    assert!(close(volume(&s), PI * 225.0 * 40.0));
    let surfaces: Vec<_> = s.cx.build.shapes[0]
        .solid
        .faces
        .iter()
        .map(|f| std::mem::discriminant(&f.surface))
        .collect();
    assert_eq!(surfaces.len(), 3, "a cylinder and two discs");

    // The axis is not part of the profile: a standard line along it closes
    // the quarter disc.
    let mut s = Session::new();
    let curves = [
        line(v(0.0, 0.0), v(20.0, 0.0)),
        SketchEntity::Arc {
            center: v(0.0, 0.0),
            start: v(20.0, 0.0),
            end: v(0.0, 20.0),
        },
        line(v(0.0, 20.0), v(0.0, 0.0)),
    ];
    sketch(&mut s, "xy plane", &curves, Y_AXIS);
    revolve(&mut s, "shaft", &[]);
    assert!(close(volume(&s), 2.0 / 3.0 * PI * 8000.0));
    assert!(s.cx.build.shapes[0]
        .solid
        .faces
        .iter()
        .any(|f| matches!(f.surface, Surface::Sphere(_))));
}

/// An open chain whose two ends lie on the axis is closed along it.
#[test]
fn an_open_profile_ending_on_the_axis_is_closed_along_it() {
    let mut s = Session::new();
    let open = [
        line(v(0.0, 0.0), v(10.0, 0.0)),
        line(v(10.0, 0.0), v(10.0, 20.0)),
        line(v(10.0, 20.0), v(0.0, 20.0)),
    ];
    sketch(&mut s, "xy plane", &open, Y_AXIS);
    revolve(&mut s, "shaft", &[]);
    assert!(close(volume(&s), PI * 100.0 * 20.0), "{}", volume(&s));
}

#[test]
fn a_groove_in_a_pad_removes_a_ring() {
    // A block [-20, 20]^2 x [0, 40], then a ring r in [15, 30], z in [15, 25]
    // about the world z axis, drawn on the zx plane (sketch x = world z,
    // sketch y = world x).
    let mut s = Session::new();
    sketch(&mut s, "xy plane", &rect(-20.0, -20.0, 20.0, 20.0), None);
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(40.0));
    s.ok();
    let block = 40.0 * 40.0 * 40.0;
    assert!(close(volume(&s), block));
    let z_axis = Some((DVec2::ZERO, DVec2::new(100.0, 0.0)));
    sketch(&mut s, "zx plane", &rect(15.0, 15.0, 25.0, 30.0), z_axis);
    let groove = revolve(&mut s, "groove", &[]);
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let removed = (1600.0 - PI * 225.0) * 10.0;
    assert!(close(volume(&s), block - removed), "{}", volume(&s));
    let shape = s.cx.build.shape(groove).unwrap();
    assert_eq!(shape.solid.lumps.len(), 1, "the core holds the two halves");
    // The floor of the groove is the r = 15 cylinder, named after the
    // groove's element 1 (the profile side at sketch y = 15).
    let floor = face_named(&s, groove, Role::Side, 1).expect("the inner wall");
    assert!(matches!(
        shape.solid.faces[floor].surface,
        Surface::Cylinder(c) if (c.radius - 15.0).abs() < 1e-9
    ));
    // The block's side faces are cut in two: pieces with numbers.
    let pad = id_of(&s, "Pad.1");
    assert!(shape.faces.iter().any(|f| f.feature == pad && f.piece == 1));
    // Clicking a groove face highlights the groove; double-click redefines.
    s.click_sub(groove, SubRef::Face(floor), false);
    assert!(s.cx.involves(groove));
    s.activate(groove);
    assert_eq!(s.active_id(), Some("groove"));
    s.cancel();
}

#[test]
fn the_axis_box_takes_a_line_of_the_profile_sketch() {
    // No Axis element: the Axis box waits and the dialog says what to do.
    let mut s = Session::new();
    let mut curves = rect(10.0, 0.0, 20.0, 30.0);
    curves.push(line(v(-5.0, -10.0), v(-5.0, 50.0)));
    let sk = sketch(&mut s, "xy plane", &curves, None);
    s.cx.doc
        .sketch_mut(sk)
        .unwrap()
        .set_role(ElementId(5), ElementRole::Construction);
    assert!(s.run("shaft"));
    assert_eq!(s.request().pick, Some(SelFilter::SketchLine));
    assert_eq!(
        s.prompt(),
        "Select the axis: a line of the profile's sketch, a reference line, a straight edge or a cylindrical face"
    );
    // A missing input is not an error while the dialog is open: the prompt
    // says what to pick, OK says what is missing (features.md §11).
    assert_eq!(field(&s, "f_revolve_state"), None);
    s.ok();
    assert_eq!(
        s.error,
        Some("err_no_axis"),
        "OK explains, the dialog stays"
    );
    assert_eq!(s.active_id(), Some("shaft"));
    // A click on the sketch as a whole is not an axis; a line of another
    // sketch is not taken either.
    s.click(sk, false);
    assert_eq!(s.request().pick, Some(SelFilter::SketchLine));
    assert!(!s.pickable(&crate::command::SelItem::Feature(sk)));
    // The construction line x = -5: a hollow tube r in [15, 25].
    s.click_sketch_element(sk, ElementId(5), false);
    assert_eq!(
        field(&s, "f_revolve_axis"),
        Some(FieldValue::Slot {
            filled: Some(Pick::Element(sk, ElementId(5))),
            active: false
        })
    );
    assert_eq!(field(&s, "f_revolve_state"), None);
    s.ok();
    assert_eq!(s.error, None);
    assert!(close(volume(&s), PI * (625.0 - 225.0) * 30.0));
    // A profile line is a line too: the outer side (x = 20) touches the
    // profile, so it revolves the rectangle about its own edge.
    let shaft = id_of(&s, "Shaft.1");
    s.activate(shaft);
    s.set_field(
        "f_revolve_axis",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    assert!(s.preview.is_none(), "no axis, no preview");
    // The sketch is hidden now (consumed): the agent path still works.
    s.click_sketch_element(sk, ElementId(2), false);
    s.ok();
    assert_eq!(s.error, None);
    assert!(close(volume(&s), PI * 100.0 * 30.0));
}

#[test]
fn the_sketch_is_shown_while_a_shaft_is_redefined() {
    let mut s = Session::new();
    let sk = tube_sketch(&mut s);
    s.click(sk, false);
    let shaft = revolve(&mut s, "shaft", &[]);
    assert!(s.cx.doc.feature(sk).unwrap().hidden, "consumed: hidden");
    assert!(!s.sketch_shown(sk, true), "nothing runs: still hidden");
    // The dialog shows its sketch, so a line of it can be picked as the
    // axis; the stored hidden flag is untouched.
    s.activate(shaft);
    assert!(s.sketch_shown(sk, true));
    assert!(s.cx.doc.feature(sk).unwrap().hidden);
    // The view draws it.
    assert!(s.visible().sketches.iter().any(|v| v.id == sk && !v.active));
    // Cancel hides it again.
    s.cancel();
    assert_eq!(s.active_id(), None);
    assert!(!s.sketch_shown(sk, true));
    assert!(s.visible().sketches.iter().all(|v| v.id != sk));
    // So does OK.
    s.activate(shaft);
    assert!(s.sketch_shown(sk, true));
    s.ok();
    assert_eq!(s.error, None);
    assert!(!s.sketch_shown(sk, true));
    assert!(s.cx.doc.feature(sk).unwrap().hidden);
}

#[test]
fn failed_shafts_and_grooves_explain_why() {
    // A profile crossing the axis is refused in the dialog with a note.
    let mut s = Session::new();
    sketch(&mut s, "xy plane", &rect(-5.0, 0.0, 10.0, 20.0), Y_AXIS);
    assert!(s.run("shaft"));
    // The note names the element.
    assert_eq!(field(&s, "f_revolve_state"), Some(FieldValue::Text));
    let note = s.field_text("f_revolve_state");
    let reason = crate::i18n::tr(s.lang, "err_revolve_crosses_axis");
    assert!(note.starts_with(reason), "{note}");
    assert!(note.contains("(element "), "{note}");
    assert!(s.preview.is_none());
    s.ok();
    assert_eq!(s.error, Some("err_revolve_crosses_axis"));
    s.cancel();

    // An open profile with an end off the axis (refused): Sketch
    // Analysis rows, as for Pad.
    let mut s = Session::new();
    let open = [
        line(v(10.0, 0.0), v(20.0, 0.0)),
        line(v(20.0, 0.0), v(20.0, 10.0)),
    ];
    sketch(&mut s, "xy plane", &open, Y_AXIS);
    assert!(s.run("shaft"));
    assert!(field(&s, "f_sketch_state").is_some());
    assert!(field(&s, "f_analyse_sketch").is_some());
    s.ok();
    assert_eq!(s.error, Some("err_revolve_open_off_axis"));
    s.press("f_analyse_sketch");
    assert_eq!(s.active_id(), Some("sketch_analysis"));
    s.cancel();

    // Angles beyond a full turn.
    let mut s = Session::new();
    tube_sketch(&mut s);
    assert!(s.run("shaft"));
    s.set_field("f_second_angle", deg(10.0));
    s.ok();
    assert_eq!(s.error, Some("err_revolve_angle"));
    s.set_field("f_first_angle", deg(0.0));
    s.set_field("f_second_angle", deg(0.0));
    s.ok();
    assert_eq!(s.error, Some("err_revolve_angle"));
    s.cancel();

    // A groove in an empty body begins negative material.
    let mut s = Session::new();
    tube_sketch(&mut s);
    assert!(s.run("groove"));
    s.ok();
    assert_eq!(s.error, None);
    assert!(close(volume(&s), TUBE), "{}", volume(&s));

    // A groove removing everything: the dialog says it and refuses OK, as the
    // update would fail (the class of Pad, Pocket and Hole).
    let mut s = Session::new();
    tube_sketch(&mut s);
    revolve(&mut s, "shaft", &[]);
    let sk2 = sketch(&mut s, "xy plane", &rect(5.0, -5.0, 25.0, 40.0), Y_AXIS);
    let count = s.cx.doc.state.features.len();
    assert!(s.run("groove"));
    s.ok();
    assert_eq!(s.error, Some("err_groove_empty"));
    assert_eq!(s.active_id(), Some("groove"), "the dialog stays");
    s.cancel();
    assert_eq!(s.cx.doc.state.features.len(), count);
    assert!(close(volume(&s), TUBE), "the body keeps its solid");

    // A shaft whose sketch is edited to cross its axis fails with the
    // element named, and comes back when the edit is undone.
    let shaft = id_of(&s, "Shaft.1");
    s.cx.doc.delete(sk2);
    let sk = id_of(&s, "Sketch.1");
    s.cx.doc.checkpoint();
    // The inner side x = 10 moves to x = -5 (with the ends of its neighbours).
    for e in &mut s.cx.doc.sketch_mut(sk).unwrap().elements {
        if let SketchEntity::Line { a, b } = &mut e.curve {
            for p in [a, b] {
                if (p.x - 10.0).abs() < 1e-9 {
                    p.x = -5.0;
                }
            }
        }
    }
    rebuild(&mut s);
    assert_eq!(s.cx.build.error(shaft), Some("err_revolve_crosses_axis"));
    let text = s.cx.build.error_text(crate::i18n::Lang::En, shaft).unwrap();
    assert!(text.contains("element"), "{text}");
    s.run("undo");
    assert_eq!(s.cx.build.error(shaft), None);
    assert!(close(volume(&s), TUBE));

    // An axis deleted from the sketch.
    s.cx.doc.checkpoint();
    s.cx.doc.sketch_mut(sk).unwrap().remove(ElementId(5));
    rebuild(&mut s);
    assert_eq!(s.cx.build.error(shaft), Some("err_axis_missing"));
}

#[test]
fn shaft_names_survive_a_dimension_change() {
    // A half turn of the tube; a sketch on its end cap (the plane at 180°).
    let mut s = Session::new();
    let sk = tube_sketch(&mut s);
    let shaft = revolve(&mut s, "shaft", &[("f_first_angle", deg(180.0))]);
    let cap = face_named(&s, shaft, Role::EndCap, 1).unwrap();
    s.click_empty();
    assert!(s.run("sketch"));
    s.click_sub(shaft, SubRef::Face(cap), false);
    let on_cap = s.cx.active_sketch.expect("a planar cap is a support");
    assert!(s.run("exit_sketch"));
    let normal = |s: &Session| s.cx.sketch_plane(on_cap).unwrap().normal();
    assert!(normal(&s).abs_diff_eq(DVec3::Z, 1e-9), "{:?}", normal(&s));
    let names = s.cx.build.shape(shaft).unwrap().faces.clone();

    // The outer radius 20 -> 25 (the outer side and the ends of its neighbours).
    s.cx.doc.checkpoint();
    for e in &mut s.cx.doc.sketch_mut(sk).unwrap().elements {
        if let SketchEntity::Line { a, b } = &mut e.curve {
            for p in [a, b] {
                if (p.x - 20.0).abs() < 1e-9 {
                    p.x = 25.0;
                }
            }
        }
    }
    rebuild(&mut s);
    let shape = s.cx.build.shape(shaft).unwrap();
    let mut after = shape.faces.clone();
    let mut before = names;
    after.sort();
    before.sort();
    assert_eq!(after, before, "the same names");
    let outer = face_named(&s, shaft, Role::Side, 2).unwrap();
    assert!(matches!(
        shape.solid.faces[outer].surface,
        Surface::Cylinder(c) if (c.radius - 25.0).abs() < 1e-9
    ));
    // Every face, edge and vertex has a name that resolves to it.
    let subs = (0..shape.solid.faces.len())
        .map(SubRef::Face)
        .chain((0..shape.solid.edges.len()).map(SubRef::Edge))
        .chain((0..shape.solid.vertices.len()).map(SubRef::Vertex));
    for sub in subs {
        assert_eq!(shape.resolve(&shape.name_of(sub)), Ok(sub));
    }

    // The angle 180 -> 90: the sketch on the end cap turns with it.
    s.activate(shaft);
    s.set_field("f_first_angle", deg(90.0));
    s.ok();
    assert_eq!(s.cx.build.error(on_cap), None);
    // At 90° the cap is the plane x = 0, the material on its +x side.
    assert!(normal(&s).abs_diff_eq(-DVec3::X, 1e-9), "{:?}", normal(&s));
}

#[test]
fn shafts_and_grooves_save_and_open() {
    let mut s = Session::new();
    sketch(&mut s, "xy plane", &rect(0.0, 0.0, 20.0, 40.0), Y_AXIS);
    revolve(&mut s, "shaft", &[]);
    sketch(&mut s, "xy plane", &rect(15.0, 10.0, 25.0, 15.0), Y_AXIS);
    revolve(
        &mut s,
        "groove",
        &[
            ("f_first_angle", deg(270.0)),
            ("f_second_angle", deg(30.0)),
            ("f_reversed", FieldValue::Bool(true)),
        ],
    );
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let groove = id_of(&s, "Groove.1");
    assert_eq!(
        s.cx.doc.feature(groove).unwrap().kind,
        FeatureKind::Groove(Revolution {
            sketch: id_of(&s, "Sketch.2"),
            profile: None,
            axis: ElementId(5),
            first: 270f64.to_radians(),
            second: 30f64.to_radians(),
            reversed: true,
            axis_line: None,
            axis_frame: None,
            axis_ref: None,
            thin: None,
            first_stop: None,
            second_stop: None,
            reverse_side: false,
        })
    );
    let full = PI * 400.0 * 40.0;
    let ring = PI * (400.0 - 225.0) * 5.0 * 300.0 / 360.0;
    assert!(close(volume(&s), full - ring), "{}", volume(&s));
    let text = s.cx.doc.to_json();
    assert!(text.contains("\"Shaft\"") && text.contains("\"Groove\""));
    let back = Document::from_json(&text).unwrap();
    assert_eq!(back.state, s.cx.doc.state);
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert!(t.cx.build.errors.is_empty());
    assert!(close(volume(&t), full - ring));
    assert_eq!(t.cx.build.shapes[0].faces, s.cx.build.shapes[0].faces);
    // Deleting the shaft's sketch deletes the shaft.
    t.cx.doc.delete(id_of(&t, "Sketch.1"));
    assert!(t.cx.doc.feature(id_of(&s, "Shaft.1")).is_none());
}

#[test]
fn a_shaft_exports_and_tessellates() {
    // A shaft with a cone, a sphere cap and a torus: a profile of a line
    // on the axis' side, a chamfer, a rounded end and a groove-like bulge.
    let mut s = Session::new();
    let curves = [
        line(v(0.0, 0.0), v(15.0, 0.0)),
        line(v(15.0, 0.0), v(20.0, 5.0)),
        line(v(20.0, 5.0), v(20.0, 20.0)),
        SketchEntity::Arc {
            center: v(20.0, 25.0),
            start: v(20.0, 20.0),
            end: v(20.0, 30.0),
        },
        line(v(20.0, 30.0), v(20.0, 40.0)),
        SketchEntity::Arc {
            center: v(0.0, 40.0),
            start: v(20.0, 40.0),
            end: v(0.0, 60.0),
        },
        line(v(0.0, 60.0), v(0.0, 0.0)),
    ];
    sketch(&mut s, "xy plane", &curves, Y_AXIS);
    revolve(&mut s, "shaft", &[]);
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let solid = &s.cx.build.shapes[0].solid.clone();
    assert_eq!(kangal_kernel::check_solid(solid), Ok(()));
    let has = |f: fn(&Surface) -> bool| solid.faces.iter().any(|x| f(&x.surface));
    assert!(has(|x| matches!(x, Surface::Cone(_))));
    assert!(has(|x| matches!(x, Surface::Sphere(_))));
    assert!(has(|x| matches!(x, Surface::Torus(_))));

    assert!(s.run("export"));
    s.ok();
    assert_eq!(s.error, None);
    let Some(FileRequest::Export { bytes, .. }) = s.cx.file_request.take() else {
        panic!("no export");
    };
    let n = u32::from_le_bytes(bytes[80..84].try_into().unwrap()) as usize;
    assert!(n > 100);
    assert_eq!(bytes.len(), 84 + 50 * n);
    // The exported triangles close up (welded, every edge used twice) and
    // hold the volume of the display mesh.
    let mesh = export::mesh_of(solid, export::Tolerance::default());
    let welded = export::weld(&mesh);
    let mut edges = std::collections::BTreeMap::new();
    for t in &welded.triangles {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            *edges.entry((a.min(b), a.max(b))).or_insert(0) += 1;
        }
    }
    assert!(edges.values().all(|&c| c == 2), "watertight");
    assert!(close(mesh.volume(), s.cx.build.shapes[0].mesh.volume()));
}

// ---- Axis from an edge, Thin Shaft and Thin Groove -------------------------

/// The exact volume of the body's solid (checked first).
fn exact_volume(s: &Session) -> f64 {
    assert_eq!(s.cx.build.shapes.len(), 1, "one solid per body");
    let solid = &s.cx.build.shapes[0].solid;
    assert_eq!(kangal_kernel::check_solid(solid), Ok(()));
    kangal_kernel::measure::solid_properties(solid)
        .expect("measurable")
        .volume
}

fn exact(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 * b.abs().max(1.0)
}

/// The block [0, 40] x [0, 20] x [0, 10]: a rectangle on the xy plane
/// padded 10 mm.
fn block(s: &mut Session) -> FeatureId {
    sketch(s, "xy plane", &rect(0.0, 0.0, 40.0, 20.0), None);
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(10.0));
    s.ok();
    assert_eq!(s.error, None);
    s.cx.doc.state.features.last().unwrap().id
}

/// The edge of `feature`'s solid between `a` and `b`.
fn edge_between(s: &Session, feature: FeatureId, a: DVec3, b: DVec3) -> SubRef {
    let shape = s.cx.build.shape(feature).unwrap();
    let e = shape
        .solid
        .edges
        .iter()
        .position(|e| {
            let (p, q) = (e.eval(e.t0), e.eval(e.t1));
            (p.abs_diff_eq(a, 1e-9) && q.abs_diff_eq(b, 1e-9))
                || (p.abs_diff_eq(b, 1e-9) && q.abs_diff_eq(a, 1e-9))
        })
        .expect("an edge");
    SubRef::Edge(e)
}

#[test]
fn a_shaft_about_an_edge_of_the_part() {
    let mut s = Session::new();
    let pad = block(&mut s);
    // A boss profile beside the block's edge x = 40 on the xy plane.
    let sk = sketch(&mut s, "xy plane", &rect(45.0, 5.0, 55.0, 15.0), None);
    assert!(s.run("shaft"));
    // No sketch axis: the Axis box waits, and an edge of the part suits it.
    assert_eq!(s.request().pick, Some(SelFilter::SketchLine));
    let edge = edge_between(
        &s,
        pad,
        DVec3::new(40.0, 0.0, 0.0),
        DVec3::new(40.0, 20.0, 0.0),
    );
    // A vertex does not suit the box.
    s.click_sub(pad, SubRef::Vertex(0), false);
    assert!(matches!(
        field(&s, "f_revolve_axis"),
        Some(FieldValue::Slot { filled: None, .. })
    ));
    s.click_sub(pad, edge, false);
    assert!(matches!(
        field(&s, "f_revolve_axis"),
        Some(FieldValue::Slot {
            filled: Some(Pick::Sub(..)),
            ..
        })
    ));
    // A quarter turn stays clear of the block (x >= 40), whichever way the
    // edge runs.
    s.set_field("f_first_angle", deg(90.0));
    s.ok();
    assert_eq!(s.error, None);
    let shaft = id_of(&s, "Shaft.1");
    let quarter = PI * (225.0 - 25.0) * 10.0 / 4.0;
    assert!(
        exact(exact_volume(&s), 8000.0 + quarter),
        "{}",
        exact_volume(&s)
    );
    let FeatureKind::Shaft(rev) = &s.cx.doc.feature(shaft).unwrap().kind else {
        panic!("a shaft");
    };
    assert!(matches!(
        rev.axis_ref,
        Some(crate::doc::Reference::Sub(SubName::Edge(_)))
    ));
    assert_eq!(rev.sketch, sk);
    assert!(s
        .cx
        .doc
        .feature(shaft)
        .unwrap()
        .kind
        .depends_on()
        .contains(&pad));

    // Redefine: 45 degrees; undo and redo.
    s.activate(shaft);
    assert!(matches!(
        field(&s, "f_revolve_axis"),
        Some(FieldValue::Slot {
            filled: Some(Pick::Sub(..)),
            ..
        })
    ));
    s.set_field("f_first_angle", deg(45.0));
    s.ok();
    assert!(exact(exact_volume(&s), 8000.0 + quarter / 2.0));
    s.run("undo");
    assert!(exact(exact_volume(&s), 8000.0 + quarter));
    s.run("redo");
    assert!(exact(exact_volume(&s), 8000.0 + quarter / 2.0));

    // Save and open: the edge is found again by name.
    let text = s.cx.doc.to_json();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert!(t.cx.build.errors.is_empty(), "{:?}", t.cx.build.errors);
    assert!(exact(exact_volume(&t), 8000.0 + quarter / 2.0));
    assert_eq!(t.cx.build.shapes[0].faces, s.cx.build.shapes[0].faces);

    // A longer pad keeps the edge's name: the shaft follows.
    let FeatureKind::Pad(mut p) = s.cx.doc.feature(pad).unwrap().kind.clone() else {
        panic!("a pad");
    };
    p.first.length = 12.0;
    s.cx.doc.feature_mut(pad).unwrap().kind = FeatureKind::Pad(p);
    rebuild(&mut s);
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    assert!(exact(exact_volume(&s), 9600.0 + quarter / 2.0));
}

#[test]
fn an_axis_edge_off_the_sketch_plane_is_refused() {
    let mut s = Session::new();
    let pad = block(&mut s);
    sketch(&mut s, "xy plane", &rect(45.0, 5.0, 55.0, 15.0), None);
    assert!(s.run("shaft"));
    // The top edge x = 40, z = 10 is parallel to the sketch plane, not in it.
    let top = edge_between(
        &s,
        pad,
        DVec3::new(40.0, 0.0, 10.0),
        DVec3::new(40.0, 20.0, 10.0),
    );
    s.click_sub(pad, top, false);
    s.ok();
    assert_eq!(s.error, Some("err_axis_not_in_plane"));
    assert_eq!(s.active_id(), Some("shaft"), "the dialog stays open");
    // A cylindrical face is no straight edge, but its axis is an axis.
    s.cancel();
    let mut s = Session::new();
    sketch(&mut s, "xy plane", &rect(0.0, 0.0, 10.0, 20.0), Y_AXIS);
    let rod = revolve(&mut s, "shaft", &[]);
    sketch(&mut s, "xy plane", &rect(10.0, 5.0, 14.0, 9.0), None);
    assert!(s.run("shaft"));
    let shape = s.cx.build.shape(rod).unwrap();
    let cyl = shape
        .solid
        .faces
        .iter()
        .position(|f| matches!(f.surface, Surface::Cylinder(_)))
        .expect("a cylinder");
    s.click_sub(rod, SubRef::Face(cyl), false);
    s.ok();
    assert_eq!(s.error, None);
    // A collar r 10..14 over y 5..9 on the rod r 10.
    let rod_v = PI * 100.0 * 20.0;
    let collar = PI * (196.0 - 100.0) * 4.0;
    assert!(
        exact(exact_volume(&s), rod_v + collar),
        "{}",
        exact_volume(&s)
    );
}

#[test]
fn a_thin_shaft_revolves_an_open_profile_into_a_wall() {
    // One line beside the y axis: travel +y, its left is towards the axis.
    let thin = |t1: f64, t2: f64, neutral: bool| {
        let mut s = Session::new();
        sketch(
            &mut s,
            "xy plane",
            &[line(v(10.0, 0.0), v(10.0, 30.0))],
            Y_AXIS,
        );
        assert!(s.run("shaft"));
        // Without Thick Profile the open profile cannot be revolved.
        assert!(s.preview.is_none());
        s.set_field("f_revolve_thick", FieldValue::Bool(true));
        assert_eq!(
            field(&s, "f_revolve_thickness1"),
            Some(FieldValue::Length(1.0))
        );
        s.set_field("f_revolve_thickness1", FieldValue::Length(t1));
        s.set_field("f_revolve_thickness2", FieldValue::Length(t2));
        s.set_field("f_revolve_neutral", FieldValue::Bool(neutral));
        if neutral {
            assert_eq!(field(&s, "f_revolve_thickness2"), None, "greyed out");
        }
        assert!(s.preview.is_some());
        s.ok();
        assert_eq!(s.error, None);
        s
    };
    let s = thin(2.0, 0.0, false);
    assert!(exact(exact_volume(&s), PI * (100.0 - 64.0) * 30.0));
    let shaft = id_of(&s, "Shaft.1");
    // The left offset sweeps Side, the right one OtherSide.
    let shape = s.cx.build.shape(shaft).unwrap();
    // (The square ends are Side of the element too: numbered pieces.)
    let radius_of = |role: Role| {
        shape
            .faces
            .iter()
            .zip(&shape.solid.faces)
            .filter(|(n, _)| n.role == role && n.element == ElementId(1))
            .find_map(|(_, f)| match &f.surface {
                Surface::Cylinder(c) => Some(c.radius),
                _ => None,
            })
    };
    assert_eq!(radius_of(Role::Side), Some(8.0));
    assert_eq!(radius_of(Role::OtherSide), Some(10.0));
    let s = thin(2.0, 0.0, true);
    assert!(exact(exact_volume(&s), PI * (121.0 - 81.0) * 30.0));
    let s = thin(2.0, 1.0, false);
    assert!(exact(exact_volume(&s), PI * (121.0 - 64.0) * 30.0));
    let FeatureKind::Shaft(rev) = &s.cx.doc.feature(id_of(&s, "Shaft.1")).unwrap().kind else {
        panic!("a shaft");
    };
    assert_eq!(
        rev.thin,
        Some(crate::doc::ThinProfile {
            thickness1: 2.0,
            thickness2: 1.0,
            neutral: false,
            merge_ends: false,
        })
    );
    // The thicknesses are parameters.
    assert_eq!(
        s.cx.doc.param_value(&crate::params::ParamRef::feature(
            id_of(&s, "Shaft.1"),
            "Thickness2"
        )),
        Some((1.0, crate::params::ParamKind::Length))
    );

    // Errors: no thickness; save, open, edit, undo.
    let mut s = thin(2.0, 0.0, false);
    let shaft = id_of(&s, "Shaft.1");
    s.activate(shaft);
    assert_eq!(field(&s, "f_revolve_thick"), Some(FieldValue::Bool(true)));
    s.set_field("f_revolve_thickness1", FieldValue::Length(0.0));
    s.ok();
    assert_eq!(s.error, Some("err_rib_thickness"));
    s.set_field("f_revolve_thickness1", FieldValue::Length(4.0));
    s.ok();
    assert_eq!(s.error, None);
    assert!(exact(exact_volume(&s), PI * (100.0 - 36.0) * 30.0));
    let text = s.cx.doc.to_json();
    assert!(text.contains("\"thin\""));
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert!(exact(exact_volume(&t), PI * (100.0 - 36.0) * 30.0));
    s.run("undo");
    assert!(exact(exact_volume(&s), PI * (100.0 - 64.0) * 30.0));
}

#[test]
fn merge_ends_carry_a_thin_wall_on_to_the_material() {
    let mut s = Session::new();
    // Two discs r 30: y -10..-5 and y 20..25.
    sketch(&mut s, "xy plane", &rect(0.0, 20.0, 30.0, 25.0), Y_AXIS);
    revolve(&mut s, "shaft", &[]);
    sketch(&mut s, "xy plane", &rect(0.0, -10.0, 30.0, -5.0), Y_AXIS);
    revolve(&mut s, "shaft", &[]);
    let discs = 2.0 * PI * 900.0 * 5.0;
    // A wall r 8..10 from y 0 to 10, merged: from y -5 to 20.
    sketch(
        &mut s,
        "xy plane",
        &[line(v(10.0, 0.0), v(10.0, 10.0))],
        Y_AXIS,
    );
    let wall = revolve(
        &mut s,
        "shaft",
        &[
            ("f_revolve_thick", FieldValue::Bool(true)),
            ("f_revolve_thickness1", FieldValue::Length(2.0)),
            ("f_revolve_merge_ends", FieldValue::Bool(true)),
        ],
    );
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    let tube = |h: f64| PI * (100.0 - 64.0) * h;
    assert!(
        exact(exact_volume(&s), discs + tube(25.0)),
        "{}",
        exact_volume(&s)
    );
    // Without Merge ends the wall stops at its profile.
    s.activate(wall);
    s.set_field("f_revolve_merge_ends", FieldValue::Bool(false));
    s.ok();
    assert!(exact(exact_volume(&s), discs + tube(10.0)));
    s.run("undo");
    assert!(exact(exact_volume(&s), discs + tube(25.0)));
}

#[test]
fn merge_ends_with_no_material_ahead_is_refused() {
    let mut s = Session::new();
    sketch(&mut s, "xy plane", &rect(0.0, 20.0, 30.0, 25.0), Y_AXIS);
    revolve(&mut s, "shaft", &[]);
    sketch(
        &mut s,
        "xy plane",
        &[line(v(10.0, 0.0), v(10.0, 10.0))],
        Y_AXIS,
    );
    assert!(s.run("shaft"));
    s.set_field("f_revolve_thick", FieldValue::Bool(true));
    s.set_field("f_revolve_merge_ends", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, Some("err_rib_merge_no_material"));
}

#[test]
fn a_thin_groove_cuts_a_ring_wall() {
    let mut s = Session::new();
    sketch(&mut s, "xy plane", &rect(0.0, 0.0, 20.0, 40.0), Y_AXIS);
    revolve(&mut s, "shaft", &[]);
    // An open line from below the rod up into it: x 14..16 removed for y 0..10.
    sketch(
        &mut s,
        "xy plane",
        &[line(v(16.0, -5.0), v(16.0, 10.0))],
        Y_AXIS,
    );
    let groove = revolve(
        &mut s,
        "groove",
        &[
            ("f_revolve_thick", FieldValue::Bool(true)),
            ("f_revolve_thickness1", FieldValue::Length(2.0)),
        ],
    );
    let rod = PI * 400.0 * 40.0;
    assert!(exact(exact_volume(&s), rod - PI * (256.0 - 196.0) * 10.0));
    // Merge ends: the end inside the rod runs on until it leaves it (y 40).
    s.activate(groove);
    s.set_field("f_revolve_merge_ends", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    // A ring cut right through: the rod splits into a core and a sleeve.
    let solid = &s.cx.build.shapes[0].solid;
    assert_eq!(kangal_kernel::check_solid(solid), Ok(()));
    let v = kangal_kernel::measure::solid_properties(solid)
        .unwrap()
        .volume;
    assert!(exact(v, rod - PI * (256.0 - 196.0) * 40.0), "{v}");
    // Neutral Fiber: 2 mm about the line, x 15..17.
    s.activate(groove);
    s.set_field("f_revolve_merge_ends", FieldValue::Bool(false));
    s.set_field("f_revolve_neutral", FieldValue::Bool(true));
    s.ok();
    assert!(exact(exact_volume(&s), rod - PI * (289.0 - 225.0) * 10.0));
}

// ---- Whole part ------------------------------------------------------------------

/// What a reference element dialog is given to pick.
#[derive(Clone, Copy)]
enum Given {
    Feature(FeatureId),
    /// A face, edge or vertex of the solid showing the feature.
    Sub(FeatureId, SubRef),
}

/// Runs the reference element dialog `tool` with type `ty`, picks
/// `picks` in order, sets `values`, presses OK; the new element.
fn reference_element(
    s: &mut Session,
    tool: &str,
    ty: usize,
    picks: &[Given],
    values: &[(&str, FieldValue)],
) -> FeatureId {
    s.click_empty();
    assert!(s.run(tool));
    let (key, options) = match tool {
        "ref_point" => ("f_pt_type", crate::commands::REF_POINT_TYPES),
        "ref_line" => ("f_ln_type", crate::commands::REF_LINE_TYPES),
        _ => ("f_pl_type", crate::commands::REF_PLANE_TYPES),
    };
    s.set_field(
        key,
        FieldValue::Choice {
            options,
            selected: ty,
        },
    );
    for pick in picks {
        match *pick {
            Given::Feature(f) => s.click(f, false),
            Given::Sub(f, sub) => s.click_sub(f, sub, false),
        }
    }
    for (k, v) in values {
        s.set_field(k, *v);
    }
    s.ok();
    assert_eq!(s.error, None, "{tool} type {ty}");
    s.cx.doc.state.features.last().unwrap().id
}

/// A whole part: a block, a thin quarter wall revolved about the
/// block's edge x = 40 on the floor, a thin groove about the block's corner
/// edge that cuts a ring wall into the block's top, and one reference
/// element of every mode that takes an edge or a vertex, on the block's edges and vertices
/// and the groove's outer arc.
pub(crate) fn whole_part() -> Session {
    let mut s = Session::new();
    let pad = block(&mut s);
    // The wall: the line x = 45 from y 2 to 18, 2 mm to its left (towards
    // the edge), a quarter turn up.
    sketch(
        &mut s,
        "xy plane",
        &[line(v(45.0, 2.0), v(45.0, 18.0))],
        None,
    );
    assert!(s.run("shaft"));
    let edge = edge_between(
        &s,
        pad,
        DVec3::new(40.0, 0.0, 0.0),
        DVec3::new(40.0, 20.0, 0.0),
    );
    s.click_sub(pad, edge, false);
    s.set_field("f_first_angle", deg(90.0));
    s.set_field("f_revolve_thick", FieldValue::Bool(true));
    s.set_field("f_revolve_thickness1", FieldValue::Length(2.0));
    s.ok();
    assert_eq!(s.error, None);
    // The groove: the line x = 15 on the zx plane from z 12 (above the top)
    // down to z 4, 2 mm about it (Neutral Fiber), a full turn about the
    // block's vertical corner edge x = 0, y = 0: a ring wall r 14..16.
    sketch(
        &mut s,
        "zx plane",
        &[line(v(12.0, 15.0), v(4.0, 15.0))],
        None,
    );
    assert!(s.run("groove"));
    let corner = edge_between(
        &s,
        pad,
        DVec3::new(0.0, 0.0, 0.0),
        DVec3::new(0.0, 0.0, 10.0),
    );
    s.click_sub(pad, corner, false);
    s.set_field("f_revolve_thick", FieldValue::Bool(true));
    s.set_field("f_revolve_thickness1", FieldValue::Length(2.0));
    s.set_field("f_revolve_neutral", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);

    // The reference elements: a point (20, 20, 10) above the arc's middle.
    let sub = |sub: SubRef| Given::Sub(pad, sub);
    let vertex = |s: &Session, p: DVec3| {
        let shape = s.cx.build.shape(pad).unwrap();
        let v = shape
            .solid
            .vertices
            .iter()
            .position(|q| q.abs_diff_eq(p, 1e-9))
            .expect("a vertex");
        SubRef::Vertex(v)
    };
    let arc = {
        let shape = s.cx.build.shape(pad).unwrap();
        let e = shape
            .solid
            .edges
            .iter()
            .position(|e| {
                matches!(e.curve, kangal_kernel::curve::Curve::Circle(c)
                    if (c.radius - 16.0).abs() < 1e-9 && (c.center.z - 10.0).abs() < 1e-9)
            })
            .expect("the groove's outer arc on the top");
        SubRef::Edge(e)
    };
    let corner = vertex(&s, DVec3::new(0.0, 0.0, 10.0));
    // The top edges the ring does not reach, meeting at (40, 20, 10).
    let back = edge_between(
        &s,
        pad,
        DVec3::new(0.0, 20.0, 10.0),
        DVec3::new(40.0, 20.0, 10.0),
    );
    let end = edge_between(
        &s,
        pad,
        DVec3::new(40.0, 0.0, 10.0),
        DVec3::new(40.0, 20.0, 10.0),
    );
    // The yz plane: its normal, +x, is the direction.
    let yz = Given::Feature(
        s.cx.doc
            .state
            .features
            .iter()
            .find(|f| f.name == "yz plane")
            .unwrap()
            .id,
    );
    let top =
        s.cx.build
            .shape(pad)
            .unwrap()
            .solid
            .faces
            .iter()
            .position(|f| {
                f.plane()
                    .is_some_and(|p| p.normal().z > 0.5 && (p.origin.z - 10.0).abs() < 1e-9)
            })
            .expect("the top face");
    let corners: Vec<Given> = [(0.0, 0.0), (40.0, 0.0), (40.0, 20.0), (0.0, 20.0)]
        .into_iter()
        .map(|(x, y)| sub(vertex(&s, DVec3::new(x, y, 10.0))))
        .collect();
    let above = reference_element(
        &mut s,
        "ref_point",
        0,
        &[],
        &[
            ("f_pt_x", FieldValue::Length(20.0)),
            ("f_pt_y", FieldValue::Length(20.0)),
            ("f_pt_z", FieldValue::Length(10.0)),
        ],
    );
    let above = Given::Feature(above);
    // Tangent on the arc along x; On surface 30 mm along x from the corner.
    reference_element(&mut s, "ref_point", 5, &[sub(arc), yz], &[]);
    reference_element(
        &mut s,
        "ref_point",
        6,
        &[sub(SubRef::Face(top)), yz, sub(corner)],
        &[("f_pt_distance", FieldValue::Length(30.0))],
    );
    // Normal to the arc, tangent to it, bisecting the two top edges.
    reference_element(&mut s, "ref_line", 3, &[sub(arc), above], &[]);
    reference_element(
        &mut s,
        "ref_line",
        4,
        &[sub(arc), above],
        &[("f_ln_end", FieldValue::Length(20.0))],
    );
    reference_element(&mut s, "ref_line", 5, &[sub(back), sub(end)], &[]);
    // Normal to the arc at the point, x + y = 30, the mean of the top's
    // four corners.
    reference_element(&mut s, "ref_plane", 7, &[sub(arc), above], &[]);
    reference_element(
        &mut s,
        "ref_plane",
        8,
        &[],
        &[
            ("f_pl_a", FieldValue::Number(1.0)),
            ("f_pl_b", FieldValue::Number(1.0)),
            ("f_pl_c", FieldValue::Number(0.0)),
            ("f_pl_d", FieldValue::Length(30.0)),
        ],
    );
    reference_element(&mut s, "ref_plane", 9, &corners, &[]);
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    s
}

fn whole_volume() -> f64 {
    let wall = PI * (25.0 - 9.0) * 16.0 / 4.0;
    // The ring r 14..16, z 4..10 (its part above the top is air), a quarter
    // of it in the block (x, y >= 0; r 16 < 20 and < 40).
    let ring = PI * (256.0 - 196.0) * 6.0 / 4.0;
    8000.0 + wall - ring
}

#[test]
fn the_whole_part_has_a_thin_wall_and_a_thin_groove() {
    use crate::reference::Resolved;
    let s = whole_part();
    assert!(
        exact(exact_volume(&s), whole_volume()),
        "{}",
        exact_volume(&s)
    );
    // The reference elements, the last eight features, in order.
    let n = s.cx.doc.state.features.len();
    let got: Vec<Resolved> = s.cx.doc.state.features[n - 8..]
        .iter()
        .map(|f| s.cx.build.resolved(f.id).unwrap())
        .collect();
    let near = |a: DVec3, b: DVec3| a.abs_diff_eq(b, 1e-9);
    let h = 8.0 * 2f64.sqrt();
    let Resolved::Point(p) = got[0] else { panic!() };
    assert!(near(p, DVec3::new(0.0, 16.0, 10.0)), "{p}");
    let Resolved::Point(p) = got[1] else { panic!() };
    assert!(near(p, DVec3::new(30.0, 0.0, 10.0)), "{p}");
    let Resolved::Line { start, .. } = got[2] else {
        panic!()
    };
    assert!(near(start, DVec3::new(h, h, 10.0)), "{start}");
    // (The edges' directions decide which diagonal.)
    let Resolved::Line { start, end } = got[4] else {
        panic!()
    };
    assert!(near(start, DVec3::new(40.0, 20.0, 10.0)), "{start}");
    let d = end - start;
    assert!(
        (d.x.abs() - d.y.abs()).abs() < 1e-9 && d.z.abs() < 1e-9,
        "{d}"
    );
    let Resolved::Plane(pl) = got[5] else {
        panic!()
    };
    assert!(near(pl.origin, DVec3::new(h, h, 10.0)));
    let Resolved::Plane(pl) = got[6] else {
        panic!()
    };
    assert!(near(pl.origin, DVec3::new(15.0, 15.0, 0.0)), "{pl:?}");
    let Resolved::Plane(pl) = got[7] else {
        panic!()
    };
    assert!(near(pl.origin, DVec3::new(20.0, 10.0, 10.0)), "{pl:?}");
    assert!(near(pl.normal(), DVec3::Z));
}

#[test]
fn a_saved_part_keeps_its_thin_revolutions() {
    let t = whole_part();
    let mut s = Session::new();
    assert!(s.opened(&t.document_text(), None));
    assert_eq!(s.cx.build.errors, vec![]);
    assert_eq!(s.cx.doc.state, t.cx.doc.state);
    assert!(exact(exact_volume(&s), whole_volume()));
}

/// A hub whose flow line is a spline, turned; then a groove with a spline round
/// it. The sketch has no problem to report.
#[test]
fn a_hub_with_a_spline_flow_line_is_turned_and_grooved() {
    let spline = |points: Vec<DVec2>| SketchEntity::Spline {
        points,
        closed: false,
        start_tangent: None,
        end_tangent: None,
        shape: Default::default(),
    };
    let flow = vec![v(10.0, 32.0), v(14.0, 16.0), v(24.0, 6.0), v(40.0, 3.0)];
    let mut hub = vec![spline(flow)];
    let rest = [
        v(40.0, 3.0),
        v(40.0, 0.0),
        v(0.0, 0.0),
        v(0.0, 32.0),
        v(10.0, 32.0),
    ];
    hub.extend(rest.windows(2).map(|w| line(w[0], w[1])));
    let mut s = Session::new();
    let id = sketch(&mut s, "xy plane", &hub, Y_AXIS);
    let found = crate::sketch_analysis::analyse(s.cx.doc.sketch(id).unwrap());
    assert!(
        found.usable() && found.problems.is_empty(),
        "{:?}",
        found.problems
    );
    let shaft = revolve(&mut s, "shaft", &[]);
    let volume = |s: &Session| {
        let solid = &s.cx.build.shape(shaft).unwrap().solid;
        assert_eq!(kangal_kernel::check::check_solid_deep(solid), Ok(()));
        crate::measure::solid_properties(solid).unwrap().volume
    };
    let whole = volume(&s);
    let cut = vec![
        spline(vec![v(30.0, 0.0), v(33.0, 1.5), v(36.0, 0.0)]),
        line(v(36.0, 0.0), v(36.0, -5.0)),
        line(v(36.0, -5.0), v(30.0, -5.0)),
        line(v(30.0, -5.0), v(30.0, 0.0)),
    ];
    sketch(&mut s, "xy plane", &cut, Y_AXIS);
    revolve(&mut s, "groove", &[]);
    let removed = whole - volume(&s);
    // About two thirds of 6 x 1.5, on a circle of radius 33.
    let about = TAU * 33.0 * 6.0;
    assert!(
        (removed - about).abs() < 0.1 * about,
        "{removed}, about {about}"
    );
}
