// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sketch positioning: a new sketch on a plane has its origin at the
//! projection of the part origin and H / V from the absolute axes; on a face it
//! takes its frame from the feature that made the face.

use crate::command::FieldValue;
use crate::doc::FeatureId;
use crate::session::Session;
use crate::sketch::{SketchEntity, Support};
use glam::{DVec2, DVec3};
use kangal_kernel::geom::Plane;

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
    s.cx.doc.state.features.last().unwrap().id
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

/// A sketch on what `click` picks, holding `curves`, the Sketcher left.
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

fn pad_by(s: &mut Session, length: f64) -> FeatureId {
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(length));
    s.ok();
    assert_eq!(s.error, None);
    last(s)
}

/// A housing block off the part origin: [10, 60] x [-20, 40] x [0, 30].
fn housing() -> (Session, FeatureId) {
    let mut s = Session::new();
    let xy = id_of(&s, "xy plane");
    sketch_with(
        &mut s,
        |s| s.click(xy, false),
        &rect(10.0, -20.0, 60.0, 40.0),
    );
    let pad = pad_by(&mut s, 30.0);
    (s, pad)
}

/// The face of `feature`'s solid whose outward normal is `n`.
fn face_along(s: &Session, feature: FeatureId, n: DVec3) -> usize {
    let shape = s.cx.build.shape(feature).unwrap();
    (0..shape.solid.faces.len())
        .find(|&f| {
            shape.solid.faces[f]
                .plane()
                .is_some_and(|p| p.normal().abs_diff_eq(n, EPS))
        })
        .unwrap_or_else(|| panic!("no face along {n}"))
}

fn click_face(feature: FeatureId, face: usize) -> impl FnOnce(&mut Session) {
    move |s: &mut Session| s.click_sub(feature, crate::naming::SubRef::Face(face), false)
}

fn bounds(s: &Session, feature: FeatureId) -> (DVec3, DVec3) {
    crate::body::bounds(&s.cx.build.shape(feature).unwrap().solid).unwrap()
}

/// The frame on each face of a block padded from a
/// counter-clockwise rectangle (10, -20) (60, -20) (60, 40) (10, 40). A cap
/// takes the profile sketch's H and origin (projected); a side runs H along its
/// profile line from the line's start, the origin; V is always normal x H (up
/// on every side).
#[test]
fn a_sketch_on_each_face_of_a_block_takes_the_reference_frame() {
    let (mut s, pad) = housing();
    // (outward normal, origin, H, V)
    let cases = [
        (DVec3::X, p3(60.0, -20.0, 0.0), DVec3::Y, DVec3::Z),
        (-DVec3::X, p3(10.0, 40.0, 0.0), -DVec3::Y, DVec3::Z),
        (DVec3::Y, p3(60.0, 40.0, 0.0), -DVec3::X, DVec3::Z),
        (-DVec3::Y, p3(10.0, -20.0, 0.0), DVec3::X, DVec3::Z),
        (DVec3::Z, p3(0.0, 0.0, 30.0), DVec3::X, DVec3::Y),
        (-DVec3::Z, p3(0.0, 0.0, 0.0), DVec3::X, -DVec3::Y),
    ];
    for (n, origin, h, vv) in cases {
        let face = face_along(&s, pad, n);
        let id = sketch_with(&mut s, click_face(pad, face), &[]);
        let plane = s.cx.sketch_plane(id).unwrap();
        assert!(same(plane.origin, origin), "{n}: origin {}", plane.origin);
        assert!(same(plane.x, h), "{n}: H {}", plane.x);
        assert!(same(plane.y, vv), "{n}: V {}", plane.y);
        assert!(same(plane.normal(), n), "{n}: the normal stays outward");
    }
    // The three origin planes keep their frames.
    for (name, plane) in [
        ("xy plane", Plane::XY),
        ("yz plane", Plane::YZ),
        ("zx plane", Plane::ZX),
    ] {
        let p = id_of(&s, name);
        let id = sketch_with(&mut s, |s| s.click(p, false), &[]);
        assert_eq!(s.cx.sketch_plane(id), Some(plane), "{name}");
    }
}

#[test]
fn a_circle_typed_on_a_side_face_is_placed_from_its_profile_lines_start() {
    // A boss on the +x side of the housing: that face's origin is (60, -20, 0),
    // its H +y, so (20, 10) is on the x axis, 10 up.
    let (mut s, pad) = housing();
    let face = face_along(&s, pad, DVec3::X);
    sketch_with(
        &mut s,
        click_face(pad, face),
        &[SketchEntity::Circle {
            center: v(20.0, 10.0),
            radius: 5.0,
        }],
    );
    let boss = pad_by(&mut s, 8.0);
    let (_, hi) = bounds(&s, boss);
    assert!((hi.x - 68.0).abs() < 1e-6, "{hi}");
    // The boss itself: x in [60, 68], centred on (y 0, z 10).
    let (centre, x) = tool_centre(&s, boss);
    assert!(
        centre.abs_diff_eq(v(0.0, 10.0), 1e-6),
        "centre (y, z) {centre}"
    );
    assert!((x.0 - 60.0).abs() < 1e-6 && (x.1 - 68.0).abs() < 1e-6);
}

/// The middle of a feature's tool in (y, z), and its x range.
fn tool_centre(s: &Session, feature: FeatureId) -> (DVec2, (f64, f64)) {
    let tool = s.cx.build.tool(feature).expect("the feature made a tool");
    let (lo, hi) = crate::body::bounds(&tool.solid).unwrap();
    let mid = (lo + hi) / 2.0;
    (DVec2::new(mid.y, mid.z), (lo.x, hi.x))
}

#[test]
fn a_sketch_on_an_axis_system_plane_keeps_the_systems_frame() {
    let plane = Plane {
        origin: p3(5.0, 5.0, 5.0),
        x: DVec3::Z,
        y: DVec3::X,
    };
    let support = Support::Frame {
        system: FeatureId(9),
        part: crate::reference::FramePart::Zx,
    };
    assert_eq!(support.sketch_frame(plane, false), plane);
    assert_eq!(
        Support::Plane(FeatureId(1)).sketch_frame(plane, false),
        Plane {
            origin: p3(0.0, 5.0, 0.0),
            ..plane
        }
    );
}

#[test]
fn undo_redo_and_save_keep_a_new_sketchs_axes() {
    let (mut s, pad) = housing();
    let face = face_along(&s, pad, -DVec3::Y);
    // On the -y face the origin is (10, -20, 0), H +x and V +z: the slot x in
    // [35, 45], z in [5, 15].
    let id = sketch_with(&mut s, click_face(pad, face), &rect(25.0, 5.0, 35.0, 15.0));
    let before = s.cx.sketch_plane(id).unwrap();
    let hole = {
        assert!(s.run("pocket"));
        s.set_field("f_length", FieldValue::Length(10.0));
        s.ok();
        assert_eq!(s.error, None);
        last(&s)
    };
    let (lo, hi) = crate::body::bounds(&s.cx.build.tool(hole).unwrap().solid).unwrap();
    assert!(
        same(lo, p3(35.0, -20.0, 5.0)) && same(hi, p3(45.0, -10.0, 15.0)),
        "{lo} {hi}"
    );
    let vol = s.cx.build.shape(hole).unwrap().mesh.volume();
    assert!((vol - (50.0 * 60.0 * 30.0 - 1000.0)).abs() < 1e-6, "{vol}");
    for _ in 0..2 {
        assert!(s.run("undo"));
    }
    for _ in 0..2 {
        assert!(s.run("redo"));
    }
    assert_eq!(s.cx.sketch_plane(id), Some(before));
    let mut t = Session::new();
    assert!(t.opened(&s.document_text(), None));
    assert_eq!(t.cx.sketch_plane(id), Some(before));
    let vol2 = t.cx.build.shape(hole).unwrap().mesh.volume();
    assert!((vol2 - vol).abs() < 1e-9);
}

// ---- Face frames ---------------------------------------------------------------

/// A clockwise profile turns its side frames: on the -y face of a block
/// padded from (10, 5) (10, 45) (70, 45) (70, 5) the line runs from
/// (70, 5) to (10, 5), so H is -x, V -z and the origin (70, 5, 0), the
/// reference frame.
#[test]
fn a_clockwise_profile_runs_its_side_frames_the_other_way() {
    let mut s = Session::new();
    let xy = id_of(&s, "xy plane");
    let p = [v(10.0, 5.0), v(10.0, 45.0), v(70.0, 45.0), v(70.0, 5.0)];
    let lines: Vec<SketchEntity> = (0..4)
        .map(|i| SketchEntity::Line {
            a: p[i],
            b: p[(i + 1) % 4],
        })
        .collect();
    sketch_with(&mut s, |s| s.click(xy, false), &lines);
    let pad = pad_by(&mut s, 20.0);
    let face = face_along(&s, pad, -DVec3::Y);
    let id = sketch_with(&mut s, click_face(pad, face), &[]);
    let plane = s.cx.sketch_plane(id).unwrap();
    assert!(same(plane.origin, p3(70.0, 5.0, 0.0)), "{}", plane.origin);
    assert!(same(plane.x, -DVec3::X), "{}", plane.x);
    assert!(same(plane.y, -DVec3::Z), "{}", plane.y);
    // The cap still takes the profile's frame.
    let top = face_along(&s, pad, DVec3::Z);
    let id = sketch_with(&mut s, click_face(pad, top), &[]);
    let plane = s.cx.sketch_plane(id).unwrap();
    assert!(same(plane.origin, p3(0.0, 0.0, 20.0)) && same(plane.x, DVec3::X));
}

/// A whole part: the housing with a boss on its
/// +x side, a pocket in its -y side and a point on its top, all in
/// the reference face frame (`Made`).
fn made_part() -> Session {
    let (mut s, pad) = housing();
    let east = face_along(&s, pad, DVec3::X);
    sketch_with(
        &mut s,
        click_face(pad, east),
        &[SketchEntity::Circle {
            center: v(20.0, 10.0),
            radius: 5.0,
        }],
    );
    pad_by(&mut s, 8.0);
    let south = face_along(&s, pad, -DVec3::Y);
    sketch_with(&mut s, click_face(pad, south), &rect(25.0, 5.0, 35.0, 15.0));
    assert!(s.run("pocket"));
    s.set_field("f_length", FieldValue::Length(10.0));
    s.ok();
    assert_eq!(s.error, None);
    let top = face_along(&s, pad, DVec3::Z);
    sketch_with(
        &mut s,
        click_face(pad, top),
        &[SketchEntity::Point { p: v(3.0, 4.0) }],
    );
    s.refresh();
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    s.cx.doc.state.name = "made sketch frames".into();
    s
}

#[test]
fn a_saved_part_keeps_its_face_frames() {
    let t = made_part();
    let mut s = Session::new();
    assert!(s.opened(&t.document_text(), None));
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    assert_eq!(s.cx.doc.state, t.cx.doc.state);
    let east = id_of(&s, "Sketch.2");
    let plane = s.cx.sketch_plane(east).unwrap();
    assert!(same(plane.origin, p3(60.0, -20.0, 0.0)) && same(plane.x, DVec3::Y));
    // The boss stands on the x axis, 10 up.
    let (centre, x) = tool_centre(&s, id_of(&s, "Pad.2"));
    assert!(centre.abs_diff_eq(DVec2::new(0.0, 10.0), 1e-6), "{centre}");
    assert!((x.0 - 60.0).abs() < 1e-6 && (x.1 - 68.0).abs() < 1e-6);
}
