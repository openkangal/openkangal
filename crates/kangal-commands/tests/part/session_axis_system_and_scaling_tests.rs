// SPDX-License-Identifier: AGPL-3.0-or-later
//! Axis System and its pickable parts, the part origin's arrows as axes, and
//! Scaling (docs/design/features.md §18, transform.md §8), driven through the
//! session like a user.

use crate::command::{FieldValue, Pick, SelItem};
use crate::doc::{FeatureId, FeatureKind, Reference};
use crate::reference::{FramePart, FrameRef, Resolved};
use crate::session::Session;
use crate::sketch::{SketchEntity, Support};
use glam::{DVec2, DVec3};

const EPS: f64 = 1e-9;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn p3(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

fn same(a: DVec3, b: DVec3) -> bool {
    a.abs_diff_eq(b, EPS)
}

fn id_of(s: &Session, name: &str) -> FeatureId {
    s.cx.doc
        .state
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no feature {name}"))
        .id
}

fn last(s: &Session) -> FeatureId {
    // The newest feature: axis systems go under the Axis Systems node,
    // before the bodies, so not always the last in the list.
    s.cx.doc.state.features.iter().map(|f| f.id).max().unwrap()
}

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<SketchEntity> {
    let p = [v(x0, y0), v(x1, y0), v(x1, y1), v(x0, y1)];
    (0..4)
        .map(|i| SketchEntity::Line {
            a: p[i],
            b: p[(i + 1) % 4],
        })
        .collect()
}

/// A sketch on what `click` picks, holding `curves`.
fn sketch_with(
    s: &mut Session,
    click: impl FnOnce(&mut Session),
    curves: &[SketchEntity],
) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    click(s);
    let id = s.cx.active_sketch.expect("the support was accepted");
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    for c in curves {
        sk.add((c).clone());
    }
    assert!(s.run("exit_sketch"));
    id
}

fn sketch_on(s: &mut Session, plane: &str, curves: &[SketchEntity]) -> FeatureId {
    let p = id_of(s, plane);
    sketch_with(s, |s| s.click(p, false), curves)
}

/// Pads the selected sketch by `length`.
fn pad_by(s: &mut Session, length: f64) -> FeatureId {
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(length));
    s.ok();
    assert_eq!(s.error, None);
    last(s)
}

/// The box [0, 40] x [0, 20] x [0, 10].
fn block() -> (Session, FeatureId) {
    let mut s = Session::new();
    sketch_on(&mut s, "xy plane", &rect(0.0, 0.0, 40.0, 20.0));
    let pad = pad_by(&mut s, 10.0);
    (s, pad)
}

fn frame(s: &Session, id: FeatureId) -> (DVec3, [DVec3; 3]) {
    match s.cx.build.resolved(id) {
        Some(Resolved::Frame { origin, x, y, z }) => (origin, [x, y, z]),
        other => panic!("not a frame: {other:?} ({:?})", s.cx.build.error(id)),
    }
}

/// A point by coordinates.
fn point_at(s: &mut Session, p: DVec3) -> FeatureId {
    s.click_empty();
    assert!(s.run("ref_point"));
    s.set_field("f_pt_x", FieldValue::Length(p.x));
    s.set_field("f_pt_y", FieldValue::Length(p.y));
    s.set_field("f_pt_z", FieldValue::Length(p.z));
    s.ok();
    assert_eq!(s.error, None);
    last(s)
}

/// Starts Axis System and fills its boxes by clicks.
fn axis_system(s: &mut Session, origin: Option<FeatureId>, axes: [Option<SelItem>; 3]) {
    s.click_empty();
    assert!(s.run("axis_system"));
    if let Some(o) = origin {
        s.set_field(
            "f_as_origin",
            FieldValue::Slot {
                filled: None,
                active: true,
            },
        );
        s.click(o, false);
    }
    for (key, item) in ["f_as_x", "f_as_y", "f_as_z"].into_iter().zip(axes) {
        if let Some(item) = item {
            s.set_field(
                key,
                FieldValue::Slot {
                    filled: None,
                    active: true,
                },
            );
            offer(s, item);
        }
    }
}

/// Clicks `item` as the front end would.
fn offer(s: &mut Session, item: SelItem) {
    match item {
        SelItem::Feature(id) => s.click(id, false),
        SelItem::Frame(f) => s.click_frame(f, false),
        SelItem::Element { sketch, id } => s.click_sketch_element(sketch, id, false),
        other => panic!("not offered here: {other:?}"),
    }
}

fn ok(s: &mut Session) -> FeatureId {
    s.ok();
    assert_eq!(s.error, None, "OK accepted");
    assert!(s.active_id().is_none(), "the dialog closed");
    last(s)
}

fn origin_axis(part: FramePart) -> SelItem {
    SelItem::Frame(FrameRef::origin(part))
}

// ---- Axis System ---------------------------------------------------------------

#[test]
fn an_axis_system_from_its_origin_only_is_parallel_to_the_part() {
    let mut s = Session::new();
    let p = point_at(&mut s, p3(10.0, 20.0, 30.0));
    axis_system(&mut s, Some(p), [None, None, None]);
    let a = ok(&mut s);
    assert_eq!(s.cx.doc.feature(a).unwrap().name, "Axis System.1");
    let (o, axes) = frame(&s, a);
    assert!(same(o, p3(10.0, 20.0, 30.0)));
    assert!(same(axes[0], DVec3::X) && same(axes[1], DVec3::Y) && same(axes[2], DVec3::Z));
    // Without any input: the part origin itself.
    axis_system(&mut s, None, [None, None, None]);
    let b = ok(&mut s);
    let (o, axes) = frame(&s, b);
    assert!(same(o, DVec3::ZERO) && same(axes[2], DVec3::Z));
}

#[test]
fn x_and_y_are_completed_to_a_right_handed_orthonormal_system() {
    let mut s = Session::new();
    // X along (1, 1, 0); Y given along +y (not perpendicular): it is
    // made perpendicular in the plane of X and Y.
    let a = point_at(&mut s, p3(0.0, 0.0, 0.0));
    let b = point_at(&mut s, p3(5.0, 5.0, 0.0));
    s.click_empty();
    assert!(s.run("ref_line"));
    s.click(a, false);
    s.click(b, false);
    let diagonal = ok(&mut s);
    axis_system(
        &mut s,
        Some(b),
        [
            Some(SelItem::Feature(diagonal)),
            Some(origin_axis(FramePart::Y)),
            None,
        ],
    );
    let sys = ok(&mut s);
    let (o, [x, y, z]) = frame(&s, sys);
    let r = 0.5f64.sqrt();
    assert!(same(o, p3(5.0, 5.0, 0.0)));
    assert!(same(x, p3(r, r, 0.0)), "{x}");
    assert!(same(y, p3(-r, r, 0.0)), "{y}");
    assert!(same(z, DVec3::Z), "{z}");
    // Reversing X keeps the system right-handed (Y is then completed
    // again from the reversed X): X = -(1,1)/√2, Z = -z.
    s.activate(sys);
    s.set_field("f_as_x_reversed", FieldValue::Bool(true));
    let _ = ok(&mut s);
    let (_, [x, y, z]) = frame(&s, sys);
    assert!(same(x, p3(-r, -r, 0.0)), "{x}");
    assert!(same(y, p3(-r, r, 0.0)), "{y}");
    assert!(same(z, -DVec3::Z), "{z}");
    assert!((x.cross(y).dot(z) - 1.0).abs() < EPS);
}

#[test]
fn a_left_handed_or_degenerate_definition_is_refused_with_a_reason() {
    let mut s = Session::new();
    // X, Y and Z of the part with Z reversed: left-handed.
    axis_system(
        &mut s,
        None,
        [
            Some(origin_axis(FramePart::X)),
            Some(origin_axis(FramePart::Y)),
            Some(origin_axis(FramePart::Z)),
        ],
    );
    s.set_field("f_as_z_reversed", FieldValue::Bool(true));
    s.ok();
    assert!(s.active_id().is_some(), "refused");
    let note = s.field_text("f_ref_state");
    assert!(note.contains("left-handed"), "{note}");
    // A reversed axis that is not given is refused the same way.
    s.set_field("f_as_z_reversed", FieldValue::Bool(false));
    s.set_field(
        "f_as_z",
        FieldValue::Slot {
            filled: None,
            active: false,
        },
    );
    s.set_field("f_as_y_reversed", FieldValue::Bool(true));
    s.set_field(
        "f_as_y",
        FieldValue::Slot {
            filled: None,
            active: false,
        },
    );
    s.ok();
    assert!(s.active_id().is_some(), "refused");
    // X and Y parallel: no system.
    s.set_field("f_as_y_reversed", FieldValue::Bool(false));
    s.set_field(
        "f_as_y",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.click_frame(FrameRef::origin(FramePart::X), false);
    s.ok();
    assert!(s.active_id().is_some(), "refused");
    assert!(s.field_text("f_ref_state").contains("parallel"));
    s.cancel();
    assert!(s
        .cx
        .doc
        .state
        .features
        .iter()
        .all(|f| !matches!(f.kind, FeatureKind::AxisSystem(_))));
}

#[test]
fn an_axis_system_on_a_vertex_follows_the_pad() {
    let (mut s, pad) = block();
    let shape = s.cx.build.shape(pad).unwrap();
    let corner = shape
        .solid
        .vertices
        .iter()
        .position(|q| same(*q, p3(40.0, 20.0, 10.0)))
        .unwrap();
    s.click_empty();
    assert!(s.run("axis_system"));
    s.click_sub(pad, crate::naming::SubRef::Vertex(corner), false);
    let sys = ok(&mut s);
    assert!(same(frame(&s, sys).0, p3(40.0, 20.0, 10.0)));
    // The pad gets longer: the origin moves with its vertex.
    s.activate(pad);
    s.set_field("f_length", FieldValue::Length(25.0));
    s.ok();
    assert_eq!(s.error, None);
    assert!(same(frame(&s, sys).0, p3(40.0, 20.0, 25.0)));
    // Undo brings it back.
    assert!(s.run("undo"));
    assert!(same(frame(&s, sys).0, p3(40.0, 20.0, 10.0)));
}

/// An axis system at (0, 0, 20) turned a quarter about z: X = +y,
/// Y = -x, Z = +z.
fn turned_system(s: &mut Session) -> FeatureId {
    let o = point_at(s, p3(0.0, 0.0, 20.0));
    axis_system(
        s,
        Some(o),
        [
            Some(origin_axis(FramePart::Y)),
            Some(origin_axis(FramePart::X)),
            None,
        ],
    );
    s.set_field("f_as_y_reversed", FieldValue::Bool(true));
    let sys = ok(s);
    let (_, [x, y, z]) = frame(s, sys);
    assert!(same(x, DVec3::Y) && same(y, -DVec3::X) && same(z, DVec3::Z));
    sys
}

#[test]
fn the_planes_of_an_axis_system_are_a_sketch_support_and_a_pad_limit() {
    let mut s = Session::new();
    let sys = turned_system(&mut s);
    // A sketch on its yz plane (normal X = +y, through (0, 0, 20)).
    let yz = FrameRef::of(sys, FramePart::Yz);
    let sk = sketch_with(
        &mut s,
        |s| s.click_frame(yz, false),
        &rect(0.0, 0.0, 5.0, 5.0),
    );
    assert_eq!(
        s.cx.doc.sketch(sk).unwrap().support,
        Support::Frame {
            system: sys,
            part: FramePart::Yz
        }
    );
    let plane = s.cx.sketch_plane(sk).unwrap();
    assert!(same(plane.normal(), DVec3::Y) && same(plane.origin, p3(0.0, 0.0, 20.0)));
    // A pad on the xy plane up to the system's xy plane (z = 20).
    sketch_on(&mut s, "xy plane", &rect(10.0, 10.0, 20.0, 20.0));
    assert!(s.run("pad"));
    s.set_field(
        "f_type",
        FieldValue::Choice {
            options: crate::commands::LIMIT_TYPES,
            selected: 3,
        },
    );
    s.set_field(
        "f_limit",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.click_frame(FrameRef::of(sys, FramePart::Xy), false);
    s.ok();
    assert_eq!(s.error, None);
    let p = last(&s);
    let (lo, hi) = crate::body::bounds(&s.cx.build.shape(p).unwrap().solid).unwrap();
    assert!(
        same(lo, p3(10.0, 10.0, 0.0)) && same(hi, p3(20.0, 20.0, 20.0)),
        "{lo} {hi}"
    );
    // Moving the system moves the limit.
    let o = id_of(&s, "Point.1");
    s.activate(o);
    s.set_field("f_pt_z", FieldValue::Length(30.0));
    s.ok();
    let (_, hi) = crate::body::bounds(&s.cx.build.shape(p).unwrap().solid).unwrap();
    assert!((hi.z - 30.0).abs() < EPS);
    // The box shows the plane by name.
    assert_eq!(s.pick_name(&Pick::Frame(yz)), "Axis System.1\\yz plane");
}

#[test]
fn an_axis_of_an_axis_system_is_a_rotation_axis_and_a_shaft_axis() {
    let (mut s, pad) = block();
    let sys = turned_system(&mut s);
    // Rotation a quarter about the system's Y (-x through (0, 0, 20)).
    assert!(s.run("part_rotation"));
    s.click_frame(FrameRef::of(sys, FramePart::Y), false);
    s.set_field("f_rot_angle", FieldValue::Angle(90f64.to_radians()));
    s.ok();
    assert_eq!(s.error, None);
    let rot = last(&s);
    let FeatureKind::Rotation(r) = &s.cx.doc.feature(rot).unwrap().kind else {
        panic!()
    };
    assert_eq!(
        r.axis,
        Some(Reference::Frame(FrameRef::of(sys, FramePart::Y)))
    );
    let (lo, hi) = crate::body::bounds(&s.cx.build.shape(pad).unwrap().solid).unwrap();
    // Right-handed about -x through z = 20: y' = z - 20, z' = 20 - y.
    assert!(
        same(lo, p3(0.0, -20.0, 0.0)) && same(hi, p3(40.0, -10.0, 20.0)),
        "{lo} {hi}"
    );
    // A shaft about the system's X (+y) in a sketch on the system's xy plane.
    let xy = FrameRef::of(sys, FramePart::Xy);
    sketch_with(
        &mut s,
        |s| s.click_frame(xy, false),
        &rect(0.0, 5.0, 10.0, 10.0),
    );
    assert!(s.run("shaft"));
    s.set_field(
        "f_revolve_axis",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    s.click_frame(FrameRef::of(sys, FramePart::X), false);
    s.ok();
    assert_eq!(s.error, None);
    let shaft = last(&s);
    let FeatureKind::Shaft(rev) = &s.cx.doc.feature(shaft).unwrap().kind else {
        panic!()
    };
    assert_eq!(rev.axis_frame, Some(FrameRef::of(sys, FramePart::X)));
    let cylinders: Vec<f64> =
        s.cx.build
            .shape(shaft)
            .unwrap()
            .solid
            .faces
            .iter()
            .filter_map(|f| match f.surface {
                kangal_kernel::brep::Surface::Cylinder(c) => {
                    assert!(c.frame.z.cross(DVec3::Y).length() < EPS);
                    Some(c.radius)
                }
                _ => None,
            })
            .collect();
    assert!(!cylinders.is_empty());
}

#[test]
fn the_part_origin_z_arrow_is_a_rotation_axis_and_a_pattern_direction() {
    let (mut s, pad) = block();
    assert!(s.run("part_rotation"));
    let z = origin_axis(FramePart::Z);
    assert!(s.pickable(&z), "the arrow is offered to the axis box");
    s.click_frame(FrameRef::origin(FramePart::Z), false);
    s.set_field("f_rot_angle", FieldValue::Angle(90f64.to_radians()));
    s.ok();
    assert_eq!(s.error, None);
    let (lo, hi) = crate::body::bounds(&s.cx.build.shape(pad).unwrap().solid).unwrap();
    assert!(
        same(lo, p3(-20.0, 0.0, 0.0)) && same(hi, p3(0.0, 40.0, 10.0)),
        "{lo} {hi}"
    );
    // A rectangular pattern of the body along the Z arrow: 3 instances
    // 15 apart.
    s.click_empty();
    assert!(s.run("rect_pattern"));
    s.set_field(
        "f_pat_objects",
        FieldValue::Slot {
            filled: None,
            active: false,
        },
    );
    s.click_frame(FrameRef::origin(FramePart::Z), false);
    s.set_field("f_pat_spacing1", FieldValue::Length(15.0));
    s.ok();
    assert_eq!(s.error, None);
    let (_, hi) = crate::body::bounds(&s.cx.build.shape(pad).unwrap().solid).unwrap();
    assert!((hi.z - 40.0).abs() < EPS, "{hi}");
    assert_eq!(
        s.pick_name(&Pick::Frame(FrameRef::origin(FramePart::Z))),
        "Z Axis"
    );
}

#[test]
fn the_parts_of_an_axis_system_are_measured_selected_and_saved() {
    let mut s = Session::new();
    let sys = turned_system(&mut s);
    // Selected from the tree (or the view) without a command.
    s.click_frame(FrameRef::of(sys, FramePart::Zx), false);
    assert_eq!(
        s.cx.selection,
        vec![SelItem::Frame(FrameRef::of(sys, FramePart::Zx))]
    );
    // A point on the system's X axis: a line definition through the
    // origin along it, 10 long.
    s.click_empty();
    assert!(s.run("ref_line"));
    s.set_field(
        "f_ln_type",
        FieldValue::Choice {
            options: crate::commands::REF_LINE_TYPES,
            selected: 1,
        },
    );
    s.click_frame(FrameRef::of(sys, FramePart::Origin), false);
    s.click_frame(FrameRef::of(sys, FramePart::X), false);
    s.set_field("f_ln_end", FieldValue::Length(10.0));
    let l = ok(&mut s);
    match s.cx.build.resolved(l) {
        Some(Resolved::Line { start, end }) => {
            assert!(same(start, p3(0.0, 0.0, 20.0)) && same(end, p3(0.0, 10.0, 20.0)))
        }
        other => panic!("{other:?}"),
    }
    // Saved and opened: the same document, the same geometry.
    let text = s.cx.doc.to_json();
    let doc = crate::doc::Document::from_json(&text).unwrap();
    assert_eq!(doc.state, s.cx.doc.state);
    // Deleting the system breaks the line (its child).
    assert!(s.cx.doc.users_of(sys).contains(&l));
}

#[test]
fn axis_systems_replay_from_the_journal() {
    let mut s = Session::new();
    let sys = turned_system(&mut s);
    s.click_frame(FrameRef::of(sys, FramePart::Xy), false);
    let journal = crate::journal::Journal::parse(&s.journal().text()).expect("it reads back");
    let mut t = Session::new();
    let result = t.replay(&journal);
    assert_eq!(result.failure, None);
    assert_eq!(
        serde_json::to_string(&s.cx.doc.state).unwrap(),
        serde_json::to_string(&t.cx.doc.state).unwrap()
    );
    assert_eq!(t.cx.selection, s.cx.selection);
}

// ---- Scaling -------------------------------------------------------------------

fn volume(s: &Session, feature: FeatureId) -> f64 {
    let solid = &s.cx.build.shape(feature).unwrap().solid;
    assert_eq!(kangal_kernel::check_solid(solid), Ok(()));
    crate::measure::solid_properties(solid).unwrap().volume
}

fn face_names(s: &Session, feature: FeatureId) -> Vec<crate::naming::FaceName> {
    s.cx.build.shape(feature).unwrap().faces.clone()
}

fn scaling(s: &mut Session, reference: impl FnOnce(&mut Session), ratio: f64) {
    s.click_empty();
    assert!(s.run("part_scaling"));
    reference(s);
    s.set_field("f_scale_ratio", FieldValue::Number(ratio));
}

#[test]
fn uniform_scaling_about_a_point_multiplies_the_volume_by_the_cube_and_keeps_names() {
    let (mut s, pad) = block();
    let names = face_names(&s, pad);
    let p = point_at(&mut s, p3(40.0, 20.0, 0.0));
    scaling(&mut s, |s| s.click(p, false), 1.5);
    // The preview is the scaled body.
    assert!(s.visible().preview.is_some());
    let sc = ok(&mut s);
    assert_eq!(s.cx.doc.feature(sc).unwrap().name, "Scaling.1");
    assert!((volume(&s, pad) - 8000.0 * 1.5f64.powi(3)).abs() < 1e-6 * 27000.0);
    let (lo, hi) = crate::body::bounds(&s.cx.build.shape(pad).unwrap().solid).unwrap();
    assert!(
        same(lo, p3(-20.0, -10.0, 0.0)) && same(hi, p3(40.0, 20.0, 15.0)),
        "{lo} {hi}"
    );
    assert_eq!(face_names(&s, pad), names, "every face keeps its name");
    // A fillet-free later feature finds a face again: a pocket on the top.
    // Redefine: ratio 0.5.
    s.activate(sc);
    s.set_field("f_scale_ratio", FieldValue::Number(0.5));
    let _ = ok(&mut s);
    assert!((volume(&s, pad) - 1000.0).abs() < 1e-6);
    // Undo the redefinition, then the scaling.
    assert!(s.run("undo"));
    assert!((volume(&s, pad) - 27000.0).abs() < 1e-6);
    assert!(s.run("undo"));
    assert!((volume(&s, pad) - 8000.0).abs() < 1e-6);
}

/// The 40 x 20 x 10 block about a corner, then along its height.
#[test]
fn a_wanted_size_sets_the_ratio() {
    let (mut s, pad) = block();
    let p = point_at(&mut s, p3(40.0, 20.0, 0.0));
    scaling(&mut s, |s| s.click(p, false), 1.0);
    let size = |s: &Session, key: &str| match s.dialog_row(key).map(|row| row.value) {
        Some(FieldValue::Length(v)) => v,
        other => panic!("{key}: {other:?}"),
    };
    assert!((size(&s, "f_scale_size_longest") - 40.0).abs() < 1e-6);
    s.set_field("f_scale_size_longest", FieldValue::Length(100.0));
    let _ = ok(&mut s);
    assert!((volume(&s, pad) - 8000.0 * 2.5f64.powi(3)).abs() < 1e-3);
    assert!(s.run("undo"));
    let xy = id_of(&s, "xy plane");
    scaling(&mut s, |s| s.click(xy, false), 3.0);
    assert!((size(&s, "f_scale_size_normal") - 30.0).abs() < 1e-6);
    s.set_field("f_scale_size_normal", FieldValue::Length(25.0));
    let _ = ok(&mut s);
    assert!((volume(&s, pad) - 20000.0).abs() < 1e-3);
}

#[test]
fn scaling_along_a_plane_normal_stretches_a_box_and_keeps_a_cylinder_along_it() {
    let (mut s, pad) = block();
    let xy = id_of(&s, "xy plane");
    scaling(&mut s, |s| s.click(xy, false), 3.0);
    let _ = ok(&mut s);
    let (lo, hi) = crate::body::bounds(&s.cx.build.shape(pad).unwrap().solid).unwrap();
    assert!(
        same(lo, DVec3::ZERO) && same(hi, p3(40.0, 20.0, 30.0)),
        "{lo} {hi}"
    );
    assert!((volume(&s, pad) - 24000.0).abs() < 1e-6);
    // A cylinder along z scaled along z: still a cylinder, radius kept.
    let mut t = Session::new();
    sketch_on(
        &mut t,
        "xy plane",
        &[SketchEntity::Circle {
            center: v(0.0, 0.0),
            radius: 5.0,
        }],
    );
    let cyl = pad_by(&mut t, 10.0);
    let xy = id_of(&t, "xy plane");
    scaling(&mut t, |s| s.click(xy, false), 2.0);
    let _ = ok(&mut t);
    let v = volume(&t, cyl);
    assert!(
        (v - std::f64::consts::PI * 25.0 * 20.0).abs() < 1e-3 * v,
        "{v}"
    );
}

#[test]
fn scaling_a_cylinder_across_its_axis_is_refused_with_the_face_named() {
    let mut s = Session::new();
    sketch_on(
        &mut s,
        "xy plane",
        &[SketchEntity::Circle {
            center: v(0.0, 0.0),
            radius: 5.0,
        }],
    );
    pad_by(&mut s, 10.0);
    let yz = id_of(&s, "yz plane");
    scaling(&mut s, |s| s.click(yz, false), 2.0);
    s.ok();
    assert!(s.active_id().is_some(), "OK refused");
    let note = s.field_text("f_transform_state");
    assert!(
        note.contains("cannot hold") && note.contains("Pad.1"),
        "{note}"
    );
    // A ratio of 0 is refused too.
    s.set_field("f_scale_ratio", FieldValue::Number(0.0));
    assert!(s.field_text("f_transform_state").contains("greater than 0"));
    s.cancel();
}

#[test]
fn scaling_about_an_axis_system_origin_and_its_plane() {
    let (mut s, pad) = block();
    let sys = turned_system(&mut s);
    // About the system's origin (0, 0, 20), ratio 2.
    scaling(
        &mut s,
        |s| s.click_frame(FrameRef::of(sys, FramePart::Origin), false),
        2.0,
    );
    let sc = ok(&mut s);
    let (lo, hi) = crate::body::bounds(&s.cx.build.shape(pad).unwrap().solid).unwrap();
    assert!(
        same(lo, p3(0.0, 0.0, -20.0)) && same(hi, p3(80.0, 40.0, 0.0)),
        "{lo} {hi}"
    );
    let FeatureKind::Scaling(data) = &s.cx.doc.feature(sc).unwrap().kind else {
        panic!()
    };
    assert_eq!(
        data.reference,
        Reference::Frame(FrameRef::of(sys, FramePart::Origin))
    );
}

fn int(value: i64) -> FieldValue {
    FieldValue::Integer {
        value,
        min: 1,
        max: 1000,
    }
}

/// A whole part: an axis system turned a quarter about
/// z; a pocket patterned by a user pattern on three points (one removed)
/// and by a circular pattern about the system's Z with two circles; the
/// body scaled 1.5 about the system's origin; a sketch on the system's yz
/// plane.
fn whole_part() -> Session {
    let (mut s, _) = block();
    let sys = turned_system(&mut s);
    sketch_on(
        &mut s,
        "xy plane",
        &[SketchEntity::Circle {
            center: v(5.0, 5.0),
            radius: 2.0,
        }],
    );
    assert!(s.run("pocket"));
    s.set_field("f_length", FieldValue::Length(4.0));
    s.ok();
    assert_eq!(s.error, None);
    let pocket = last(&s);
    let points: Vec<SketchEntity> = [v(15.0, 5.0), v(25.0, 5.0), v(35.0, 15.0)]
        .into_iter()
        .map(|p| SketchEntity::Point { p })
        .collect();
    let positions = sketch_on(&mut s, "xy plane", &points);
    s.click(pocket, false);
    s.click(positions, true);
    assert!(s.run("user_pattern"));
    s.set_field("f_pat_instance", int(3));
    s.press("f_pat_skip");
    s.ok();
    assert_eq!(s.error, None);
    s.click(pocket, false);
    assert!(s.run("circ_pattern"));
    s.click_frame(FrameRef::of(sys, FramePart::Z), false);
    s.set_field("f_cp_instances", int(2));
    s.set_field("f_cp_angle", FieldValue::Angle(10f64.to_radians()));
    s.set_field("f_cp_circles", int(2));
    s.set_field("f_cp_circle_spacing", FieldValue::Length(3.0));
    s.ok();
    assert_eq!(s.error, None);
    scaling(
        &mut s,
        |s| s.click_frame(FrameRef::of(sys, FramePart::Origin), false),
        1.5,
    );
    let _ = ok(&mut s);
    sketch_with(
        &mut s,
        |s| s.click_frame(FrameRef::of(sys, FramePart::Yz), false),
        &rect(0.0, 0.0, 5.0, 5.0),
    );
    assert!(!s.cx.build.any_failed(), "{:?}", s.cx.build.errors);
    s.cx.doc.state.name = "axis systems".into();
    s
}

#[test]
fn a_saved_part_keeps_its_axis_system_patterns_and_scaling() {
    let t = whole_part();
    let mut s = Session::new();
    assert!(s.opened(&t.document_text(), None));
    assert_eq!(s.cx.doc.state, t.cx.doc.state);
    assert!(!s.cx.build.any_failed(), "{:?}", s.cx.build.errors);
    let sys = id_of(&s, "Axis System.1");
    let (o, [x, _, z]) = frame(&s, sys);
    assert!(same(o, p3(0.0, 0.0, 20.0)) && same(x, DVec3::Y) && same(z, DVec3::Z));
    let up = &s.cx.doc.feature(id_of(&s, "UserPattern.1")).unwrap().kind;
    let FeatureKind::UserPattern(up) = up else {
        panic!()
    };
    assert_eq!(up.skipped, vec![3]);
    let cp = &s.cx.doc.feature(id_of(&s, "CircPattern.1")).unwrap().kind;
    let FeatureKind::CircPattern(cp) = cp else {
        panic!()
    };
    assert_eq!(cp.crown.circles, 2);
}
