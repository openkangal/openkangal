// SPDX-License-Identifier: AGPL-3.0-or-later
//! Hole, driven through the session like a user: every type and extension
//! against its closed-form volume, the positioning sketch, undo / redo, save /
//! open, redefinition.

use crate::command::{FieldValue, Pick};
use crate::doc::{Document, FeatureId, FeatureKind, HoleBottom, HoleType};
use crate::hole::{point_of, HEAD_CONE, HEAD_FLOOR, HEAD_WALL, WALL};
use crate::naming::{FaceName, Role, SubName, SubRef};
use crate::session::Session;
use crate::sketch::SketchEntity;
use glam::{DVec2, DVec3};
use kangal_kernel::brep::Surface;
use kangal_kernel::geom::Plane;
use std::f64::consts::PI;

fn id_of(s: &Session, name: &str) -> FeatureId {
    s.cx.doc
        .state
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no {name}"))
        .id
}

/// A pad of the rectangle [x0, x1] x [y0, y1] on the xy plane, `length`
/// long (reversed: below the plane).
fn pad(s: &mut Session, r: [f64; 4], length: f64, reversed: bool) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    let xy = id_of(s, "xy plane");
    s.click(xy, false);
    let id = s.cx.active_sketch.unwrap();
    let [x0, y0, x1, y1] = r;
    let p = [
        DVec2::new(x0, y0),
        DVec2::new(x1, y0),
        DVec2::new(x1, y1),
        DVec2::new(x0, y1),
    ];
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    for i in 0..4 {
        sk.add(SketchEntity::Line {
            a: p[i],
            b: p[(i + 1) % 4],
        });
    }
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(length));
    s.set_field("f_reversed", FieldValue::Bool(reversed));
    s.ok();
    assert_eq!(s.error, None);
    s.cx.doc.state.features.last().unwrap().id
}

/// The 60 x 40 x 20 block of these tests (48000 mm3).
fn block(s: &mut Session) -> FeatureId {
    pad(s, [0.0, 0.0, 60.0, 40.0], 20.0, false)
}

/// The face of the body with this name, by index.
fn face(s: &Session, name: FaceName) -> SubRef {
    let shape = &s.cx.build.shapes[0];
    shape
        .resolve(&SubName::Face(name))
        .expect("the face exists")
}

fn top(pad: FeatureId) -> FaceName {
    FaceName {
        feature: pad,
        role: Role::EndCap,
        element: crate::sketch::ElementId(1),
        piece: 0,
        instance: None,
        seen: None,
    }
}

/// Runs Hole, clicks the face `on` of the body at `at`, sets `fields`, OK.
fn hole(s: &mut Session, on: FaceName, at: DVec3, fields: &[(&str, FieldValue)]) -> FeatureId {
    s.click_empty();
    assert!(s.run("hole"));
    assert_eq!(
        s.prompt(),
        "Select a face or a plane: the hole goes where you click; or a sketch of points or circles: a hole at each"
    );
    let body = s.cx.build.shapes[0].feature;
    let sub = face(s, on);
    s.click_sub_at(body, sub, at, false);
    for (key, value) in fields {
        s.set_field(key, *value);
    }
    s.ok();
    assert_eq!(s.error, None, "the hole was refused");
    assert_eq!(s.active_id(), None);
    s.cx.doc.state.features.last().unwrap().id
}

/// The exact volume of the single solid.
fn volume(s: &Session) -> f64 {
    assert!(!s.cx.build.any_failed(), "{:?}", s.cx.build.errors);
    assert_eq!(s.cx.build.shapes.len(), 1);
    let solid = &s.cx.build.shapes[0].solid;
    assert_eq!(kangal_kernel::check_solid(solid), Ok(()));
    let props = crate::measure::solid_properties(solid).expect("measurable");
    props.volume
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 * b.abs().max(1.0)
}

fn choice(options: &'static [&'static str], selected: usize) -> FieldValue {
    FieldValue::Choice { options, selected }
}

fn kind(k: HoleType) -> (&'static str, FieldValue) {
    let i = HoleType::ALL.iter().position(|x| *x == k).unwrap();
    ("f_hole_type", choice(crate::commands::HOLE_TYPES, i))
}

fn extension(i: usize) -> (&'static str, FieldValue) {
    (
        "f_hole_extension",
        choice(crate::commands::HOLE_EXTENSIONS, i),
    )
}

fn mm(v: f64) -> FieldValue {
    FieldValue::Length(v)
}

fn deg(d: f64) -> FieldValue {
    FieldValue::Angle(d.to_radians())
}

const BLOCK: f64 = 48000.0;

/// A counterbore anchored in the middle has its floor at the clicked point, its
/// head out of the face, and its depth still counted from the head's top.
#[test]
fn a_counterbore_anchored_in_the_middle_stands_its_head_out_of_the_face() {
    let pi = PI;
    for (middle, removed) in [
        (false, pi * 25.0 * 3.0 + pi * 9.0 * 5.0),
        (true, pi * 9.0 * 5.0),
    ] {
        let mut s = Session::new();
        let pad = block(&mut s);
        let anchor = (
            "f_hole_anchor",
            choice(crate::commands::HOLE_ANCHORS, usize::from(middle)),
        );
        hole(
            &mut s,
            top(pad),
            AT,
            &[
                kind(HoleType::Counterbored),
                ("f_hole_diameter", mm(6.0)),
                ("f_hole_depth", mm(8.0)),
                ("f_hole_head_diameter", mm(10.0)),
                ("f_hole_head_depth", mm(3.0)),
                anchor,
            ],
        );
        assert!(
            close(volume(&s), BLOCK - removed),
            "middle {middle}: {}",
            volume(&s)
        );
    }
}
const AT: DVec3 = DVec3::new(20.0, 15.0, 20.0);

/// The cylinder of a face of the solid, if it is one.
fn cylinder_of(s: &Session, name: FaceName) -> kangal_kernel::surface::Cylinder {
    let SubRef::Face(f) = face(s, name) else {
        unreachable!()
    };
    match s.cx.build.shapes[0].solid.faces[f].surface.clone() {
        Surface::Cylinder(c) => c,
        other => panic!("not a cylinder: {other:?}"),
    }
}

fn side(hole: FeatureId, element: crate::sketch::ElementId) -> FaceName {
    FaceName {
        feature: hole,
        role: Role::Side,
        element,
        piece: 0,
        instance: None,
        seen: None,
    }
}

fn dialog_value(s: &Session, key: &str) -> FieldValue {
    s.dialog()
        .expect("the dialog is open")
        .into_iter()
        .find(|f| f.key == key)
        .unwrap_or_else(|| panic!("no row {key}"))
        .value
}

#[test]
fn the_next_hole_starts_with_the_last_confirmed_values_of_the_session() {
    let mut s = Session::new();
    let pad = block(&mut s);
    // The first dialog has the defaults.
    s.click_empty();
    assert!(s.run("hole"));
    assert_eq!(dialog_value(&s, "f_hole_diameter"), mm(10.0));
    s.cancel();
    // A cancelled dialog remembers nothing; a confirmed one does.
    hole(
        &mut s,
        top(pad),
        AT,
        &[
            kind(HoleType::Counterbored),
            ("f_hole_diameter", mm(7.0)),
            ("f_hole_depth", mm(12.0)),
            ("f_hole_head_diameter", mm(13.0)),
            ("f_hole_head_depth", mm(4.0)),
        ],
    );
    s.click_empty();
    assert!(s.run("hole"));
    assert_eq!(
        dialog_value(&s, "f_hole_type"),
        kind(HoleType::Counterbored).1
    );
    assert_eq!(dialog_value(&s, "f_hole_diameter"), mm(7.0));
    assert_eq!(dialog_value(&s, "f_hole_depth"), mm(12.0));
    assert_eq!(dialog_value(&s, "f_hole_head_diameter"), mm(13.0));
    assert_eq!(dialog_value(&s, "f_hole_head_depth"), mm(4.0));
    // Its face box is empty: only the values are kept.
    assert_eq!(
        dialog_value(&s, "f_hole_face"),
        FieldValue::Slot {
            filled: None,
            active: true
        }
    );
    // The second hole is made with them.
    let body = s.cx.build.shapes[0].feature;
    let sub = face(&s, top(pad));
    s.click_sub_at(body, sub, DVec3::new(45.0, 15.0, 20.0), false);
    s.ok();
    assert_eq!(s.error, None);
    let second = s.cx.doc.state.features.last().unwrap().id;
    let FeatureKind::Hole(h) = s.cx.doc.feature(second).unwrap().kind.clone() else {
        panic!("a hole")
    };
    assert_eq!((h.diameter, h.head_diameter), (7.0, 13.0));
    assert_eq!(h.kind, HoleType::Counterbored);
}

#[test]
fn the_dialog_opens_at_once_with_empty_boxes_and_shows_only_what_the_type_needs() {
    let mut s = Session::new();
    block(&mut s);
    s.click_empty();
    assert!(s.run("hole"));
    let keys = |s: &Session| -> Vec<&str> { s.dialog().unwrap().iter().map(|f| f.key).collect() };
    let rows = s.dialog().expect("the dialog is open");
    assert_eq!(rows[0].key, "f_hole_type", "the Type row comes first");
    let face = rows.iter().find(|f| f.key == "f_hole_face").unwrap();
    assert_eq!(
        face.value,
        FieldValue::Slot {
            filled: None,
            active: true
        }
    );
    // An empty selection is not an error; OK says what is missing.
    assert_eq!(s.error, None);
    for k in [
        "f_hole_head_diameter",
        "f_hole_taper",
        "f_thread_pitch",
        "f_hole_bottom_angle",
    ] {
        assert!(!keys(&s).contains(&k), "{k}");
    }
    for (k, rows) in [
        (HoleType::Tapered, &["f_hole_taper"][..]),
        (
            HoleType::Counterbored,
            &["f_hole_head_diameter", "f_hole_head_depth"],
        ),
        (
            HoleType::Countersunk,
            &["f_hole_head_diameter", "f_hole_head_angle"],
        ),
        (
            HoleType::Counterdrilled,
            &[
                "f_hole_head_diameter",
                "f_hole_head_depth",
                "f_hole_head_angle",
            ],
        ),
    ] {
        let (key, value) = kind(k);
        s.set_field(key, value);
        for r in rows {
            assert!(keys(&s).contains(r), "{k:?} shows {r}");
        }
        assert_eq!(
            keys(&s)
                .iter()
                .filter(|k| k.starts_with("f_hole_head") || **k == "f_hole_taper")
                .count(),
            rows.len(),
            "{k:?} shows only its own rows"
        );
    }
    // V-Bottom shows its angle; an up-to extension trims the hole, so its
    // Bottom needs no angle, and hides the depth.
    s.set_field("f_hole_bottom", choice(crate::commands::HOLE_BOTTOMS, 1));
    assert!(keys(&s).contains(&"f_hole_bottom_angle"));
    let (key, value) = extension(3);
    s.set_field(key, value);
    assert!(!keys(&s).contains(&"f_hole_depth"));
    assert!(!keys(&s).contains(&"f_hole_bottom_angle"));
    assert!(keys(&s).contains(&"f_limit") && keys(&s).contains(&"f_offset"));
    s.set_field("f_hole_threaded", FieldValue::Bool(true));
    for k in ["f_thread_diameter", "f_thread_depth", "f_thread_pitch"] {
        assert!(keys(&s).contains(&k));
    }
    s.ok();
    assert_eq!(s.error, Some("err_hole_no_face"));
    assert_eq!(s.active_id(), Some("hole"));
}

#[test]
fn a_click_on_a_face_places_the_hole_there_with_its_own_sketch() {
    let mut s = Session::new();
    let pad = block(&mut s);
    let hole = hole(&mut s, top(pad), AT, &[]);
    assert!(
        close(volume(&s), BLOCK - PI * 25.0 * 10.0),
        "{}",
        volume(&s)
    );
    // The positioning sketch: on the clicked face, one point at the click.
    let FeatureKind::Hole(h) = s.cx.doc.feature(hole).unwrap().kind.clone() else {
        panic!("not a hole")
    };
    let sketch = s.cx.doc.sketch(h.sketch).unwrap();
    assert_eq!(sketch.support, crate::sketch::Support::Face(top(pad)));
    let plane = s.cx.sketch_plane(h.sketch).unwrap();
    let (_, p) = point_of(sketch).unwrap();
    assert!(plane.point(p, 0.0).abs_diff_eq(AT, 1e-9));
    assert!(s.cx.doc.feature(h.sketch).unwrap().hidden);
    // The tree shows the sketch under the hole.
    let tree = s.cx.doc.tree();
    let at = tree.iter().position(|r| r.0 == hole).unwrap();
    assert_eq!(tree[at], (hole, 2));
    assert_eq!(tree[at + 1], (h.sketch, 3));
    // The wall is a named cylinder about the clicked point, along z.
    let c = cylinder_of(&s, side(hole, WALL));
    assert!((c.radius - 5.0).abs() < 1e-12);
    let off = c.frame.origin - AT;
    assert!(
        off.cross(DVec3::Z).length() < 1e-9,
        "axis through the click"
    );
    assert_eq!(s.cx.selection, vec![crate::command::SelItem::Feature(hole)]);
}

/// A pad of the circle of radius `r` about the origin on the xy plane,
/// `length` high: a cylinder along z.
fn round_pad(s: &mut Session, r: f64, length: f64) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    let xy = id_of(s, "xy plane");
    s.click(xy, false);
    let id = s.cx.active_sketch.unwrap();
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    sk.add(SketchEntity::Circle {
        center: DVec2::ZERO,
        radius: r,
    });
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(length));
    s.ok();
    assert_eq!(s.error, None);
    s.cx.doc.state.features.last().unwrap().id
}

#[test]
fn a_hole_on_a_cylindrical_face_is_normal_to_it_at_the_click() {
    // The reference case k3_hole_on_cylinder turned to stand along z: radius 20,
    // 30 high, a 6 mm hole 8 deep at (20, 0, 15), flat bottom.
    let mut s = Session::new();
    let pad = round_pad(&mut s, 20.0, 30.0);
    let wall = side(pad, crate::sketch::ElementId(1));
    let at = DVec3::new(20.0, 0.0, 15.0);
    let hole = hole(
        &mut s,
        wall,
        at,
        &[
            ("f_hole_diameter", mm(6.0)),
            ("f_hole_depth", mm(8.0)),
            ("f_hole_bottom", choice(crate::commands::HOLE_BOTTOMS, 0)),
        ],
    );
    // The positioning sketch lies on the plane tangent at the click, its
    // origin there, its normal out of the material (+x).
    let FeatureKind::Hole(h) = s.cx.doc.feature(hole).unwrap().kind.clone() else {
        panic!("not a hole")
    };
    let sketch = s.cx.doc.sketch(h.sketch).unwrap();
    assert!(matches!(
        sketch.support,
        crate::sketch::Support::TangentAt { face, .. } if face == wall
    ));
    let plane = s.cx.sketch_plane(h.sketch).unwrap();
    assert!(plane.origin.abs_diff_eq(at, 1e-9));
    assert!(plane.normal().abs_diff_eq(DVec3::X, 1e-12));
    // The wall runs along x through the click.
    let c = cylinder_of(&s, side(hole, WALL));
    assert!((c.radius - 3.0).abs() < 1e-12);
    assert!(c.frame.z.cross(DVec3::X).length() < 1e-12);
    assert!((c.frame.origin - at).cross(DVec3::X).length() < 1e-9);
    // The reference volume (reference_values/reference/k3_hole_on_cylinder.json):
    // the cylinder less the hole from the tangent plane 8 deep.
    let reference = 37474.5121343531;
    assert!(
        close(volume(&s), reference),
        "{} vs {reference}",
        volume(&s)
    );
    // Saved and opened, the same.
    let mut t = Session::new();
    assert!(t.opened(&s.document_text(), None));
    assert_eq!(t.cx.build.errors, vec![]);
    assert!(close(volume(&t), reference));
}

/// Dialog values, the volume they remove, the walls that are cylinders.
type Case = (
    Vec<(&'static str, FieldValue)>,
    f64,
    Vec<crate::sketch::ElementId>,
);

#[test]
fn every_type_matches_its_closed_form_volume() {
    let r2 = 25.0;
    let cone = |r0: f64, r1: f64, h: f64| PI * h / 3.0 * (r0 * r0 + r0 * r1 + r1 * r1);
    let taper = 5f64.to_radians();
    let cases: Vec<Case> = vec![
        (vec![kind(HoleType::Simple)], PI * r2 * 10.0, vec![WALL]),
        (
            vec![kind(HoleType::Tapered), ("f_hole_taper", deg(5.0))],
            cone(5.0, 5.0 - 10.0 * taper.tan(), 10.0),
            vec![],
        ),
        (
            vec![
                kind(HoleType::Counterbored),
                ("f_hole_head_diameter", mm(16.0)),
                ("f_hole_head_depth", mm(5.0)),
            ],
            PI * 64.0 * 5.0 + PI * r2 * 5.0,
            vec![WALL, HEAD_WALL],
        ),
        (
            vec![
                kind(HoleType::Countersunk),
                ("f_hole_head_diameter", mm(16.0)),
                ("f_hole_head_angle", deg(90.0)),
            ],
            cone(8.0, 5.0, 3.0) + PI * r2 * 7.0,
            vec![WALL],
        ),
        (
            vec![
                kind(HoleType::Counterdrilled),
                ("f_hole_head_diameter", mm(16.0)),
                ("f_hole_head_depth", mm(2.0)),
                ("f_hole_head_angle", deg(90.0)),
            ],
            PI * 64.0 * 2.0 + cone(8.0, 5.0, 3.0) + PI * r2 * 5.0,
            vec![WALL, HEAD_WALL],
        ),
        (
            vec![
                kind(HoleType::Simple),
                ("f_hole_bottom", choice(crate::commands::HOLE_BOTTOMS, 1)),
                ("f_hole_bottom_angle", deg(120.0)),
            ],
            PI * r2 * 10.0 + cone(5.0, 0.0, 5.0 / 60f64.to_radians().tan()),
            vec![WALL],
        ),
    ];
    for (fields, removed, cylinders) in cases {
        let mut s = Session::new();
        let pad = block(&mut s);
        let id = hole(&mut s, top(pad), AT, &fields);
        let v = volume(&s);
        assert!(
            close(v, BLOCK - removed),
            "{fields:?}: {v} vs {}",
            BLOCK - removed
        );
        for e in cylinders {
            cylinder_of(&s, side(id, e));
        }
    }
}

#[test]
fn faces_of_a_hole_have_names_later_features_can_use() {
    let mut s = Session::new();
    let pad = block(&mut s);
    let id = hole(
        &mut s,
        top(pad),
        AT,
        &[
            kind(HoleType::Counterdrilled),
            ("f_hole_head_depth", mm(2.0)),
        ],
    );
    let shape = &s.cx.build.shapes[0];
    let mut names: Vec<FaceName> = shape.faces_of(id).iter().map(|&f| shape.faces[f]).collect();
    names.sort();
    let end = FaceName {
        feature: id,
        role: Role::EndCap,
        element: crate::hole::CAP,
        piece: 0,
        instance: None,
        seen: None,
    };
    assert_eq!(
        names,
        vec![
            end,
            side(id, WALL),
            side(id, HEAD_WALL),
            side(id, HEAD_CONE)
        ]
    );
    // A counterbore's shoulder is a planar face: a sketch can go on it.
    let mut s = Session::new();
    let pad = block(&mut s);
    let id = hole(&mut s, top(pad), AT, &[kind(HoleType::Counterbored)]);
    s.click_empty();
    assert!(s.run("sketch"));
    let body = s.cx.build.shapes[0].feature;
    let floor = face(&s, side(id, HEAD_FLOOR));
    s.click_sub(body, floor, false);
    let sk = s.cx.active_sketch.expect("the shoulder takes a sketch");
    let plane = s.cx.sketch_plane(sk).unwrap();
    assert!((plane.origin.z - 15.0).abs() < 1e-9 && plane.normal().abs_diff_eq(DVec3::Z, 1e-12));
}

/// Pad.1 (z 0..20) with a cavity z 0..8 under [10, 30] x [5, 25] closed by
/// Pad.2 (z -10..0): 68800 mm3.
fn block_with_cavity(s: &mut Session) -> FeatureId {
    let first = block(s);
    // The cavity: a pocket going up from the bottom, then a slab below.
    s.click_empty();
    assert!(s.run("sketch"));
    let xy = id_of(s, "xy plane");
    s.click(xy, false);
    let id = s.cx.active_sketch.unwrap();
    let p = [
        DVec2::new(10.0, 5.0),
        DVec2::new(30.0, 5.0),
        DVec2::new(30.0, 25.0),
        DVec2::new(10.0, 25.0),
    ];
    for i in 0..4 {
        s.cx.doc.sketch_mut(id).unwrap().add(SketchEntity::Line {
            a: p[i],
            b: p[(i + 1) % 4],
        });
    }
    assert!(s.run("exit_sketch"));
    assert!(s.run("pocket"));
    s.set_field("f_length", mm(8.0));
    s.set_field("f_reversed", FieldValue::Bool(true));
    s.ok();
    pad(s, [0.0, 0.0, 60.0, 40.0], 10.0, true);
    assert!(close(volume(s), 68800.0), "{}", volume(s));
    first
}

#[test]
fn every_extension_ends_where_it_should() {
    let r2 = PI * 25.0;
    // Up to Next stops at the cavity, Up to Last goes through the slab.
    for (ext, removed) in [(1, r2 * 12.0), (2, r2 * 22.0)] {
        let mut s = Session::new();
        let pad = block_with_cavity(&mut s);
        hole(&mut s, top(pad), AT, &[extension(ext)]);
        let v = volume(&s);
        assert!(close(v, 68800.0 - removed), "extension {ext}: {v}");
    }
    // Up to Plane: the xy plane, 5 short of it.
    let mut s = Session::new();
    let pad = block(&mut s);
    assert!(s.run("hole"));
    let body = s.cx.build.shapes[0].feature;
    let sub = face(&s, top(pad));
    s.click_sub_at(body, sub, AT, false);
    let (key, value) = extension(3);
    s.set_field(key, value);
    assert_eq!(s.prompt(), "Select a plane or a planar face as the limit");
    let xy = id_of(&s, "xy plane");
    s.click(xy, false);
    s.set_field("f_offset", mm(-5.0));
    s.ok();
    assert_eq!(s.error, None);
    assert!(close(volume(&s), BLOCK - r2 * 15.0), "{}", volume(&s));
    // Up to Plane, inclined: the cut bottom follows the plane; the volume
    // is the area times the depth at the axis (15).
    let mut s = Session::new();
    let pad = block(&mut s);
    let a = 30f64.to_radians();
    let tilted = Plane {
        origin: DVec3::new(0.0, 15.0, 5.0),
        x: DVec3::X,
        y: DVec3::new(0.0, a.cos(), a.sin()),
    };
    s.cx.doc.checkpoint();
    let plane = s.cx.doc.add("Plane", FeatureKind::Plane(tilted));
    s.refresh();
    assert!(s.run("hole"));
    let body = s.cx.build.shapes[0].feature;
    let sub = face(&s, top(pad));
    s.click_sub_at(body, sub, AT, false);
    let (key, value) = extension(3);
    s.set_field(key, value);
    s.click(plane, false);
    s.ok();
    assert_eq!(s.error, None);
    assert!(close(volume(&s), BLOCK - r2 * 15.0), "{}", volume(&s));
    let hole = s.cx.doc.state.features.last().unwrap().id;
    let SubRef::Face(bottom) = face(
        &s,
        FaceName {
            feature: hole,
            role: Role::EndCap,
            element: crate::hole::CAP,
            piece: 0,
            instance: None,
            seen: None,
        },
    ) else {
        unreachable!()
    };
    let n = s.cx.build.shapes[0].solid.faces[bottom]
        .plane()
        .unwrap()
        .normal();
    assert!(
        n.cross(tilted.normal()).length() < 1e-9,
        "the bottom lies on the plane"
    );
}

#[test]
fn a_hole_on_a_plane_goes_into_the_material_and_reverse_turns_it() {
    let mut s = Session::new();
    pad(&mut s, [-30.0, -20.0, 30.0, 20.0], 20.0, true);
    assert!(s.run("hole"));
    let xy = id_of(&s, "xy plane");
    // From the tree: no point, so the hole goes to the plane's origin.
    s.click(xy, false);
    s.set_field("f_hole_diameter", mm(4.0));
    s.ok();
    assert_eq!(s.error, None);
    let removed = PI * 4.0 * 10.0;
    assert!(close(volume(&s), BLOCK - removed), "{}", volume(&s));
    // Reversed it goes up, away from the material: nothing is removed.
    let hole = s.cx.doc.state.features.last().unwrap().id;
    s.activate(hole);
    assert_eq!(s.active_id(), Some("hole"));
    s.set_field("f_reversed", FieldValue::Bool(true));
    s.ok();
    assert!(close(volume(&s), BLOCK), "{}", volume(&s));
}

/// As Thread/Tap: the Threaded rows with no standard follow the hole diameter
/// (M10 x 1.5 in an 8.5 mm hole) until a value is typed; a typed thread that no
/// tap cuts in the hole is refused with its tap drill.
#[test]
fn a_thread_with_no_standard_follows_the_hole_diameter() {
    let mut s = Session::new();
    let pad = block(&mut s);
    s.click_empty();
    assert!(s.run("hole"));
    let body = s.cx.build.shapes[0].feature;
    let sub = face(&s, top(pad));
    s.click_sub_at(body, sub, AT, false);
    let value = |s: &Session, key: &str| {
        s.dialog()
            .unwrap()
            .into_iter()
            .find(|f| f.key == key)
            .map(|f| f.value)
    };
    s.set_field("f_hole_diameter", mm(8.5));
    s.set_field("f_hole_threaded", FieldValue::Bool(true));
    assert_eq!(value(&s, "f_thread_diameter"), Some(mm(10.0)));
    assert_eq!(value(&s, "f_thread_pitch"), Some(mm(1.5)));
    assert_eq!(value(&s, "f_hole_state"), None, "it fits: no note");
    // The hole changes: the thread follows (M6 in a 5 mm hole).
    s.set_field("f_hole_diameter", mm(5.0));
    assert_eq!(value(&s, "f_thread_diameter"), Some(mm(6.0)));
    assert_eq!(value(&s, "f_thread_pitch"), Some(mm(1.0)));
    // Typed: it stays, and the note says why it cannot be cut.
    s.set_field("f_thread_diameter", mm(12.0));
    s.set_field("f_hole_diameter", mm(8.5));
    assert_eq!(value(&s, "f_thread_diameter"), Some(mm(12.0)));
    let note = s.field_text("f_hole_state");
    assert!(note.contains("hole 8.5 mm, tap drill 11 mm"), "{note}");
    s.ok();
    assert_eq!(s.error, Some("err_thread_hole_too_narrow"));
    // Drilled as the message says, it is made.
    s.set_field("f_hole_diameter", mm(11.0));
    assert_eq!(value(&s, "f_hole_state"), None);
    s.ok();
    assert_eq!(s.error, None);
}

#[test]
fn undo_redo_save_and_open_keep_the_hole() {
    let mut s = Session::new();
    let pad = block(&mut s);
    hole(
        &mut s,
        top(pad),
        AT,
        &[
            kind(HoleType::Countersunk),
            ("f_hole_threaded", FieldValue::Bool(true)),
            ("f_thread_pitch", mm(1.5)),
        ],
    );
    let with = volume(&s);
    let features = s.cx.doc.state.features.len();
    s.run("undo");
    assert_eq!(
        s.cx.doc.state.features.len(),
        features - 2,
        "one step: hole and sketch"
    );
    assert!(close(volume(&s), BLOCK));
    s.run("redo");
    assert!(close(volume(&s), with));
    let text = s.cx.doc.to_json();
    assert!(text.contains("\"Hole\""));
    let back = Document::from_json(&text).unwrap();
    assert_eq!(back.state, s.cx.doc.state);
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert!(close(volume(&t), with));
    let hole = t.cx.doc.state.features.last().unwrap();
    let FeatureKind::Hole(h) = hole.kind.clone() else {
        panic!()
    };
    assert_eq!(h.kind, HoleType::Countersunk);
    assert!(
        h.thread.threaded && h.thread.pitch == 1.5,
        "thread data is kept"
    );
}

#[test]
fn redefining_changes_the_values_and_moves_the_hole() {
    let mut s = Session::new();
    let pad = block(&mut s);
    let id = hole(&mut s, top(pad), AT, &[]);
    s.activate(id);
    assert_eq!(s.active_id(), Some("hole"));
    let rows = s.dialog().unwrap();
    let pos = rows.iter().find(|f| f.key == "f_hole_position").unwrap();
    let FieldValue::Slot {
        filled: Some(Pick::Point(p)),
        ..
    } = pos.value
    else {
        panic!("{pos:?}")
    };
    assert!(p.abs_diff_eq(AT, 1e-9));
    s.set_field("f_hole_diameter", mm(6.0));
    s.set_field("f_hole_bottom", choice(crate::commands::HOLE_BOTTOMS, 1));
    // The preview follows the values.
    assert!(s.preview.is_some());
    // A click in the Position box moves it on the same face.
    s.set_field(
        "f_hole_position",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    assert_eq!(s.prompt(), "Click on the face to move the hole there");
    let body = s.cx.build.shapes[0].feature;
    let sub = face(&s, top(pad));
    let moved = DVec3::new(45.0, 30.0, 20.0);
    s.click_sub_at(body, sub, moved, false);
    s.ok();
    assert_eq!(s.error, None);
    let FeatureKind::Hole(h) = s.cx.doc.feature(id).unwrap().kind.clone() else {
        panic!()
    };
    assert_eq!((h.diameter, h.bottom), (6.0, HoleBottom::V));
    let c = cylinder_of(&s, side(id, WALL));
    assert!((c.frame.origin - moved).cross(DVec3::Z).length() < 1e-9);
    let tip = 3.0 / (h.bottom_angle / 2.0).tan();
    let removed = PI * 9.0 * 10.0 + PI * 9.0 * tip / 3.0;
    assert!(close(volume(&s), BLOCK - removed), "{}", volume(&s));
    // Refused values are said in words and keep the dialog open.
    s.activate(id);
    s.set_field("f_hole_diameter", mm(0.0));
    s.ok();
    assert_eq!(s.error, Some("err_hole_diameter"));
    s.cancel();
}

#[test]
fn moving_the_positioning_point_moves_the_hole() {
    let mut s = Session::new();
    let pad = block(&mut s);
    let id = hole(&mut s, top(pad), AT, &[]);
    let FeatureKind::Hole(h) = s.cx.doc.feature(id).unwrap().kind.clone() else {
        panic!()
    };
    // Positioning Sketch from the dialog opens the sketch with its point.
    s.activate(id);
    s.press("f_hole_sketch");
    assert_eq!(s.cx.active_sketch, Some(h.sketch));
    let plane = s.cx.sketch_plane(h.sketch).unwrap();
    let target = DVec3::new(50.0, 10.0, 20.0);
    s.cx.doc.checkpoint();
    let sketch = s.cx.doc.sketch_mut(h.sketch).unwrap();
    let (pid, _) = point_of(sketch).unwrap();
    let e = sketch.elements.iter_mut().find(|e| e.id == pid).unwrap();
    e.curve = SketchEntity::Point {
        p: plane.project(target),
    };
    s.run("exit_sketch");
    // The dialog is back with the point's place; OK keeps it.
    assert_eq!(s.active_id(), Some("hole"));
    s.ok();
    assert_eq!(s.error, None);
    let c = cylinder_of(&s, side(id, WALL));
    assert!((c.frame.origin - target).cross(DVec3::Z).length() < 1e-9);
    assert!(close(volume(&s), BLOCK - PI * 25.0 * 10.0));
    // Without a point the hole fails in words.
    s.cx.doc.checkpoint();
    s.cx.doc.sketch_mut(h.sketch).unwrap().remove(pid);
    s.refresh();
    assert_eq!(s.cx.build.error(id), Some("err_hole_no_point"));
}

#[test]
fn failures_are_explained_and_delete_takes_the_sketch() {
    // No material: a hole first in a body begins negative material, like a
    // pocket; the body measures as the hole's volume.
    let mut s = Session::new();
    assert!(s.run("hole"));
    let xy = id_of(&s, "xy plane");
    s.click(xy, false);
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.cx.build.shapes.len(), 1);
    // A head narrower than the hole is refused before OK.
    let mut s = Session::new();
    let pad = block(&mut s);
    assert!(s.run("hole"));
    let body = s.cx.build.shapes[0].feature;
    let sub = face(&s, top(pad));
    s.click_sub_at(body, sub, AT, false);
    let (key, value) = kind(HoleType::Counterbored);
    s.set_field(key, value);
    s.set_field("f_hole_head_diameter", mm(8.0));
    let note = s
        .dialog()
        .unwrap()
        .into_iter()
        .find(|f| f.key == "f_hole_state");
    assert_eq!(note.map(|f| f.value), Some(FieldValue::Text));
    assert_eq!(
        s.field_text("f_hole_state"),
        crate::i18n::tr(s.lang, "err_hole_head_diameter")
    );
    assert!(s.preview.is_none());
    s.ok();
    assert_eq!(s.error, Some("err_hole_head_diameter"));
    s.cancel();
    // Delete: the hole and its sketch go, in one undo step.
    let id = hole(&mut s, top(pad), AT, &[]);
    let FeatureKind::Hole(h) = s.cx.doc.feature(id).unwrap().kind.clone() else {
        panic!()
    };
    s.click(id, false);
    assert!(s.run("delete"));
    assert_eq!(s.active_id(), Some("delete"), "the Delete dialog (H4-a)");
    s.ok();
    assert!(s.cx.doc.feature(id).is_none());
    assert!(s.cx.doc.feature(h.sketch).is_none());
    assert!(close(volume(&s), BLOCK));
    s.run("undo");
    assert!(s.cx.doc.feature(h.sketch).is_some());
}

/// Where the hole `id` stands: its positioning point, in the model.
fn hole_point(s: &Session, id: FeatureId) -> DVec3 {
    let FeatureKind::Hole(h) = s.cx.doc.feature(id).unwrap().kind.clone() else {
        panic!("not a hole")
    };
    let sketch = s.cx.doc.sketch(h.sketch).unwrap();
    let (_, p) = point_of(sketch).unwrap();
    s.cx.sketch_plane(h.sketch).unwrap().point(p, 0.0)
}

/// Selects the face `on` (at `at`, if given) with no command running, then
/// starts Hole on that selection and confirms it.
fn hole_on_selected(s: &mut Session, on: FaceName, at: Option<DVec3>) -> FeatureId {
    s.click_empty();
    let body = s.cx.build.shapes[0].feature;
    let sub = face(s, on);
    match at {
        Some(at) => s.click_sub_at(body, sub, at, false),
        None => s.click_sub(body, sub, false),
    }
    assert_eq!(s.cx.selection.len(), 1, "the face is selected");
    assert!(s.run("hole"));
    s.ok();
    assert_eq!(s.error, None, "the hole was refused");
    s.cx.doc.state.features.last().unwrap().id
}

/// The 40 x 30 end face of a 40 x 30 x 20 block; its centre is (20, 15, 20).
const END_CENTRE: DVec3 = DVec3::new(20.0, 15.0, 20.0);

#[test]
fn a_preselected_face_places_the_hole_where_it_was_clicked() {
    // The hole goes where the face picked before Hole was clicked.
    for at in [DVec3::new(7.0, 22.0, 20.0), DVec3::new(31.5, 4.0, 20.0)] {
        let mut s = Session::new();
        let end = pad(&mut s, [0.0, 0.0, 40.0, 30.0], 20.0, false);
        let id = hole_on_selected(&mut s, top(end), Some(at));
        let p = hole_point(&s, id);
        assert!(p.abs_diff_eq(at, 1e-9), "{p} instead of {at}");
        // Picked inside the command: the same point.
        let mut s = Session::new();
        let end = pad(&mut s, [0.0, 0.0, 40.0, 30.0], 20.0, false);
        let id = hole(&mut s, top(end), at, &[]);
        assert!(hole_point(&s, id).abs_diff_eq(at, 1e-9));
    }
}

#[test]
fn a_face_picked_without_a_point_takes_the_hole_to_its_centre() {
    let mut s = Session::new();
    let end = pad(&mut s, [0.0, 0.0, 40.0, 30.0], 20.0, false);
    let id = hole_on_selected(&mut s, top(end), None);
    let p = hole_point(&s, id);
    assert!(p.abs_diff_eq(END_CENTRE, 1e-9), "{p}");
    // Inside the command, a pick without a point does the same.
    let mut s = Session::new();
    let end = pad(&mut s, [0.0, 0.0, 40.0, 30.0], 20.0, false);
    assert!(s.run("hole"));
    let body = s.cx.build.shapes[0].feature;
    let sub = face(&s, top(end));
    s.click_sub(body, sub, false);
    s.ok();
    assert_eq!(s.error, None);
    let id = s.cx.doc.state.features.last().unwrap().id;
    assert!(hole_point(&s, id).abs_diff_eq(END_CENTRE, 1e-9));
    // A face clicked earlier at a point and selected again without one
    // does not keep the old point.
    let mut s = Session::new();
    let end = pad(&mut s, [0.0, 0.0, 40.0, 30.0], 20.0, false);
    let body = s.cx.build.shapes[0].feature;
    let sub = face(&s, top(end));
    s.click_sub_at(body, sub, DVec3::new(5.0, 5.0, 20.0), false);
    let id = hole_on_selected(&mut s, top(end), None);
    assert!(hole_point(&s, id).abs_diff_eq(END_CENTRE, 1e-9));
}

#[test]
fn a_face_split_by_other_edges_takes_the_hole_to_its_true_centre() {
    // A taller block against one side splits that side's top edge where
    // its wall rises: the end face gets an extra vertex on one side, which
    // pulled the old vertex mean off the centre.
    let mut s = Session::new();
    let first = pad(&mut s, [0.0, 0.0, 40.0, 30.0], 20.0, false);
    pad(&mut s, [40.0, 0.0, 50.0, 10.0], 30.0, false);
    let SubRef::Face(f) = face(&s, top(first)) else {
        unreachable!()
    };
    let solid = &s.cx.build.shapes[0].solid;
    let edges = solid.faces[f].loops[0].len();
    let area = kangal_kernel::measure::face_properties(solid, f)
        .unwrap()
        .area;
    assert!(
        edges > 4 && (area - 1200.0).abs() < 1e-9,
        "the end face is a split 40 x 30 rectangle ({edges} edges, area {area})"
    );
    let old = crate::body::face_center(solid, f);
    assert!(
        !old.abs_diff_eq(END_CENTRE, 1e-3),
        "the vertex mean leans to the split side: {old}"
    );
    let id = hole_on_selected(&mut s, top(first), None);
    let p = hole_point(&s, id);
    assert!(p.abs_diff_eq(END_CENTRE, 1e-9), "{p}");
}

#[test]
fn the_positioning_point_is_not_an_isolated_element() {
    // Leaving the positioning sketch reports no problem, and Sketch Analysis
    // does not list its point as isolated.
    let mut s = Session::new();
    let pad = block(&mut s);
    assert!(s.run("hole"));
    let body = s.cx.build.shapes[0].feature;
    let sub = face(&s, top(pad));
    s.click_sub_at(body, sub, AT, false);
    s.press("f_hole_sketch");
    let sketch = s.cx.active_sketch.expect("in the positioning sketch");
    let lone = crate::sketch_analysis::analyse(s.cx.doc.sketch(sketch).unwrap());
    assert_eq!(lone.problems.len(), 1, "a lone point, out of context");
    assert!(
        !lone.usable_for_use(),
        "out of context nothing places by it"
    );
    // In context the point is all the hole needs, so the sketch is usable, not
    // only free of problems.
    let in_context = crate::sketch_analysis::analyse_in(&s.cx.doc, sketch).unwrap();
    assert!(in_context.problems.is_empty());
    assert_eq!(in_context.positions, 1);
    assert!(!in_context.usable(), "no closed profile");
    assert!(in_context.usable_for_use());
    assert!(s.run("sketch_analysis"));
    let rows = s.dialog().expect("Sketch Analysis is open");
    assert!(
        !rows.iter().any(|f| f.key == "f_problems"),
        "no problem listed"
    );
    s.cancel();
    assert!(s.run("exit_sketch"));
    assert_eq!(s.status_note, None);
    // A lone point in an ordinary sketch is still reported.
    let support = s.cx.doc.sketch(sketch).unwrap().support;
    let mut plain = crate::sketch::Sketch::new(support);
    plain.add(SketchEntity::Point { p: DVec2::ZERO });
    let other = s.cx.doc.add("Sketch", FeatureKind::Sketch(plain));
    let analysis = crate::sketch_analysis::analyse_in(&s.cx.doc, other).unwrap();
    assert_eq!(analysis.problems.len(), 1);
    assert_eq!(analysis.positions, 0);
    assert!(!analysis.usable_for_use());
}

/// Runs Hole on the block's top at `AT`, presses Positioning Sketch and
/// drags the point to `to` (model coordinates on the top face). Returns the
/// hole and its sketch, the Sketcher still open.
fn hole_in_positioning_sketch(
    s: &mut Session,
    pad: FeatureId,
    to: DVec3,
) -> (FeatureId, FeatureId) {
    s.click_empty();
    assert!(s.run("hole"));
    let body = s.cx.build.shapes[0].feature;
    let sub = face(s, top(pad));
    s.click_sub_at(body, sub, AT, false);
    let (key, value) = kind(HoleType::Counterbored);
    s.set_field(key, value);
    s.press("f_hole_sketch");
    assert_eq!(s.error, None);
    let sketch = s.cx.active_sketch.expect("the positioning sketch opens");
    let id = s.cx.doc.state.features.last().unwrap().id;
    assert!(matches!(
        s.cx.doc.feature(id).unwrap().kind,
        FeatureKind::Hole(_)
    ));
    // The dialog steps aside while the sketch is edited.
    assert_eq!(s.active_id(), None);
    assert!(s.dialog().is_none());
    assert_eq!(s.parked_id(), Some("hole"));
    assert!(s.preview.is_none());
    drag_point(s, sketch, to);
    (id, sketch)
}

/// Drags the point of the positioning sketch being edited to `to`, like a
/// user does.
fn drag_point(s: &mut Session, sketch: FeatureId, to: DVec3) {
    let (pid, _) = point_of(s.cx.doc.sketch(sketch).unwrap()).unwrap();
    let plane = s.cx.sketch_plane(sketch).unwrap();
    assert!(s.drag_start());
    s.drag(&[crate::constrain::Drag {
        point: crate::sketch::Ref::start(pid),
        to: plane.project(to),
    }]);
    s.drag_end();
}

/// The Position box of the open dialog.
fn dialog_position(s: &Session) -> DVec3 {
    let rows = s.dialog().expect("a dialog is open");
    let pos = rows.iter().find(|f| f.key == "f_hole_position").unwrap();
    match pos.value {
        FieldValue::Slot {
            filled: Some(Pick::Point(p)),
            ..
        } => p,
        other => panic!("{other:?}"),
    }
}

#[test]
fn finish_sketch_brings_the_hole_dialog_back_and_ok_is_one_undo_step() {
    // The Positioning Sketch closed the dialog.
    let mut s = Session::new();
    let pad = block(&mut s);
    let features = s.cx.doc.state.features.len();
    let depth = s.cx.doc.undo_depth();
    let to = DVec3::new(45.0, 28.0, 20.0);
    let (id, sketch) = hole_in_positioning_sketch(&mut s, pad, to);
    // Undo in the sketch takes the drag back, never the sketch itself.
    assert!(s.enabled("undo"));
    assert!(s.run("undo"));
    assert!(hole_point(&s, id).abs_diff_eq(AT, 1e-9));
    assert!(!s.enabled("undo"), "the step that made the sketch stays");
    assert!(s.run("redo"));
    assert!(hole_point(&s, id).abs_diff_eq(to, 1e-9));

    assert!(s.run("exit_sketch"));
    assert_eq!(s.cx.active_sketch, None);
    assert_eq!(s.parked_id(), None);
    assert_eq!(s.active_id(), Some("hole"), "the Hole dialog is back");
    assert_eq!(s.editing(), Some(id));
    assert!(
        dialog_position(&s).abs_diff_eq(to, 1e-9),
        "the sketch's point"
    );
    // Its values stayed; they can still be changed.
    let rows = s.dialog().unwrap();
    let ty = rows.iter().find(|f| f.key == "f_hole_type").unwrap();
    assert_eq!(ty.value, kind(HoleType::Counterbored).1);
    s.set_field("f_hole_diameter", mm(6.0));
    assert!(s.preview.is_some());
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.active_id(), None);

    // One hole, at the new place, with the new diameter.
    assert_eq!(s.cx.doc.state.features.len(), features + 2);
    let FeatureKind::Hole(h) = s.cx.doc.feature(id).unwrap().kind.clone() else {
        panic!()
    };
    assert_eq!((h.diameter, h.sketch), (6.0, sketch));
    let c = cylinder_of(&s, side(id, WALL));
    assert!((c.frame.origin - to).cross(DVec3::Z).length() < 1e-9);
    assert!((c.radius - 3.0).abs() < 1e-9);
    let with = volume(&s);
    assert!(with < BLOCK);
    // One undo step removes all of it.
    assert_eq!(s.cx.doc.undo_depth(), depth + 1);
    assert!(s.run("undo"));
    assert_eq!(s.cx.doc.state.features.len(), features);
    assert!(close(volume(&s), BLOCK));
    assert!(s.run("redo"));
    assert!(close(volume(&s), with));
    assert!(hole_point(&s, id).abs_diff_eq(to, 1e-9));
}

#[test]
fn cancel_after_the_positioning_sketch_leaves_no_hole_and_no_sketch() {
    let mut s = Session::new();
    let pad = block(&mut s);
    let before = s.cx.doc.state.clone();
    let depth = s.cx.doc.undo_depth();
    let to = DVec3::new(10.0, 10.0, 20.0);
    let (id, sketch) = hole_in_positioning_sketch(&mut s, pad, to);
    assert!(s.run("exit_sketch"));
    assert_eq!(s.active_id(), Some("hole"));
    s.set_field("f_hole_diameter", mm(4.0));
    s.cancel();
    assert_eq!(s.active_id(), None);
    assert!(s.cx.doc.feature(id).is_none(), "no Hole");
    assert!(s.cx.doc.feature(sketch).is_none(), "no Sketch");
    assert_eq!(s.cx.doc.state, before, "the document as before the command");
    assert_eq!(s.cx.doc.undo_depth(), depth);
    assert!(!s.cx.doc.can_redo());
    assert!(close(volume(&s), BLOCK));
    assert!(s.preview.is_none());

    // Another command started instead of OK cancels it the same way.
    let (id, _) = hole_in_positioning_sketch(&mut s, pad, to);
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    assert!(s.cx.doc.feature(id).is_none());
    assert_eq!(s.cx.doc.state, before);
}

#[test]
fn redefining_through_the_positioning_sketch_works_the_same_way() {
    let mut s = Session::new();
    let pad = block(&mut s);
    let id = hole(&mut s, top(pad), AT, &[]);
    let after_hole = s.cx.doc.state.clone();
    let depth = s.cx.doc.undo_depth();
    let to = DVec3::new(50.0, 10.0, 20.0);
    let move_point = |s: &mut Session| {
        s.activate(id);
        s.set_field("f_hole_diameter", mm(8.0));
        s.press("f_hole_sketch");
        assert_eq!(s.parked_id(), Some("hole"));
        let sketch = s.cx.active_sketch.unwrap();
        drag_point(s, sketch, to);
        assert!(s.run("exit_sketch"));
        assert_eq!(s.active_id(), Some("hole"));
        assert!(dialog_position(s).abs_diff_eq(to, 1e-9));
    };
    // Cancel: the hole as it was.
    move_point(&mut s);
    s.cancel();
    assert_eq!(s.cx.doc.state, after_hole);
    assert_eq!(s.cx.doc.undo_depth(), depth);
    // OK: moved and wider, one undo step.
    move_point(&mut s);
    s.ok();
    assert_eq!(s.error, None);
    assert!(hole_point(&s, id).abs_diff_eq(to, 1e-9));
    let c = cylinder_of(&s, side(id, WALL));
    assert!((c.radius - 4.0).abs() < 1e-9);
    assert_eq!(s.cx.doc.undo_depth(), depth + 1);
    assert!(s.run("undo"));
    assert_eq!(s.cx.doc.state, after_hole);
}

#[test]
fn leaving_the_positioning_sketch_another_way_keeps_the_hole() {
    // Double-clicking another feature while the sketch is open: the hole
    // stays as made (one undo step) and the other feature's dialog opens.
    let mut s = Session::new();
    let pad = block(&mut s);
    let depth = s.cx.doc.undo_depth();
    let to = DVec3::new(45.0, 28.0, 20.0);
    let (id, _) = hole_in_positioning_sketch(&mut s, pad, to);
    s.activate(pad);
    assert_eq!(s.active_id(), Some("pad"));
    assert_eq!(s.parked_id(), None);
    assert!(hole_point(&s, id).abs_diff_eq(to, 1e-9));
    s.cancel();
    assert!(
        s.cx.doc.feature(id).is_some(),
        "Cancel of Pad keeps the hole"
    );
    assert_eq!(s.cx.doc.undo_depth(), depth + 1);
    // Another document forgets a parked command.
    hole_in_positioning_sketch(&mut s, pad, to);
    assert!(s.opened(&Session::new().document_text(), None));
    assert_eq!(s.parked_id(), None);
    assert_eq!(s.active_id(), None);
}

#[test]
fn a_journal_of_the_positioning_sketch_replays_to_the_same_document() {
    // The block's sketch is written directly (not a step): both sessions
    // start from the block opened as a file.
    let mut base = Session::new();
    let pad = block(&mut base);
    let part = base.document_text();
    for cancel in [false, true] {
        let mut a = Session::new();
        assert!(a.opened(&part, None));
        hole_in_positioning_sketch(&mut a, pad, DVec3::new(45.0, 28.0, 20.0));
        assert!(a.run("exit_sketch"));
        a.set_field("f_hole_diameter", mm(6.0));
        if cancel {
            a.cancel();
        } else {
            a.ok();
        }
        let text = a.journal().text();
        assert!(text.contains("f_hole_sketch") && text.contains("exit_sketch"));
        let mut b = Session::new();
        assert!(b.opened(&part, None));
        let result = b.run_macro(&text).expect("a journal");
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(b.cx.doc.state, a.cx.doc.state, "cancel {cancel}");
        assert_eq!(b.cx.doc.undo_depth(), a.cx.doc.undo_depth());
        assert!(close(volume(&b), volume(&a)));
    }
}

// ---- concentric by a picked edge --------------------------------------

/// The block with a round boss r 8 at (30, 20) standing to z = 30; returns
/// the boss pad and its sketch.
fn block_with_boss() -> (Session, FeatureId, FeatureId) {
    let mut s = Session::new();
    block(&mut s);
    s.click_empty();
    assert!(s.run("sketch"));
    let xy = id_of(&s, "xy plane");
    s.click(xy, false);
    let sketch = s.cx.active_sketch.unwrap();
    s.cx.doc
        .sketch_mut(sketch)
        .unwrap()
        .add(SketchEntity::Circle {
            center: DVec2::new(30.0, 20.0),
            radius: 8.0,
        });
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(30.0));
    s.ok();
    assert_eq!(s.error, None);
    let boss = s.cx.doc.state.features.last().unwrap().id;
    (s, boss, sketch)
}

/// Is the open Hole dialog's Concentric edge box filled?
fn edge_filled(s: &Session) -> bool {
    s.dialog().unwrap().into_iter().any(|f| {
        f.key == "f_hole_edge"
            && matches!(
                f.value,
                FieldValue::Slot {
                    filled: Some(_),
                    ..
                }
            )
    })
}

/// The hole's point in the model.
fn hole_centre(s: &Session, hole: FeatureId) -> DVec3 {
    let FeatureKind::Hole(h) = s.cx.doc.feature(hole).unwrap().kind.clone() else {
        panic!("not a hole")
    };
    let sketch = s.cx.doc.sketch(h.sketch).unwrap();
    let (_, p) = point_of(sketch).unwrap();
    s.cx.sketch_plane(h.sketch).unwrap().point(p, 0.0)
}

/// A hole is concentric only to a circular edge picked into its
/// box. A click near the centre of a boss's top circle, or on that circle,
/// leaves the box empty and the hole at the click (until 2026-12 such a click
/// took the circle by itself). With the rim picked the hole follows the boss
/// when it moves or grows on an update; picking that edge again lets go of it.
#[test]
fn a_hole_is_concentric_only_to_a_picked_edge_and_follows_it() {
    let (mut s, boss, sketch) = block_with_boss();
    let body = s.cx.build.shapes[0].feature;
    let boss_top = face(&s, top(boss));
    // Near the centre: the hole stays at the click.
    s.click_empty();
    assert!(s.run("hole"));
    s.click_sub_at(body, boss_top, DVec3::new(31.0, 20.5, 30.0), false);
    assert!(!edge_filled(&s), "no edge by itself");
    // On the rim: still none.
    s.click_sub_at(body, boss_top, DVec3::new(30.0, 20.0 + 7.5, 30.0), false);
    assert!(!edge_filled(&s), "no edge by itself");
    // The rim picked: concentric. Picked again: let go; and once more.
    let shape = &s.cx.build.shapes[0];
    let rim = (0..shape.solid.edges.len())
        .find(|&e| match &shape.solid.edges[e].curve {
            kangal_kernel::curve::Curve::Circle(c) => (c.center.z - 30.0).abs() < 1e-9,
            _ => false,
        })
        .unwrap();
    s.click_sub(body, SubRef::Edge(rim), false);
    assert!(edge_filled(&s), "the picked edge");
    s.click_sub(body, SubRef::Edge(rim), false);
    assert!(!edge_filled(&s), "picked again, it leaves the box");
    s.click_sub(body, SubRef::Edge(rim), false);
    assert!(edge_filled(&s));
    s.set_field("f_hole_diameter", mm(6.0));
    s.set_field("f_hole_depth", mm(10.0));
    s.ok();
    assert_eq!(s.error, None);
    let hole = s.cx.doc.state.features.last().unwrap().id;
    assert!(hole_centre(&s, hole).abs_diff_eq(DVec3::new(30.0, 20.0, 30.0), 1e-9));
    // The boss moves and grows on an update: the hole follows its centre.
    let circle = s.cx.doc.sketch_mut(sketch).unwrap();
    circle.elements[0].curve = SketchEntity::Circle {
        center: DVec2::new(36.0, 24.0),
        radius: 10.0,
    };
    s.refresh();
    let pi = PI;
    let expected = BLOCK + pi * 100.0 * 10.0 - pi * 9.0 * 10.0;
    assert!(close(volume(&s), expected), "{}", volume(&s));
    assert!(hole_centre(&s, hole).abs_diff_eq(DVec3::new(36.0, 24.0, 30.0), 1e-9));
    // A hole clicked near the moved boss's centre stays at the click.
    let boss_top = face(&s, top(boss));
    s.click_empty();
    assert!(s.run("hole"));
    s.click_sub_at(body, boss_top, DVec3::new(37.0, 24.5, 30.0), false);
    assert!(!edge_filled(&s));
    s.set_field("f_hole_diameter", mm(4.0));
    s.set_field("f_hole_depth", mm(5.0));
    s.ok();
    assert_eq!(s.error, None);
    let other = s.cx.doc.state.features.last().unwrap().id;
    assert!(hole_centre(&s, other).abs_diff_eq(DVec3::new(37.0, 24.5, 30.0), 1e-9));
}

/// The positioning sketch's point is free; dimensions the user
/// gives it there are parameters of the part, so a formula drives the hole's
/// place (a bolt circle radius).
#[test]
fn dimensions_of_the_positioning_point_are_parameters_a_formula_drives() {
    use crate::params::ParamKind;
    use crate::sketch::{ConstraintKind, Measure, Ref};
    let mut s = Session::new();
    let pad = block(&mut s);
    let hole = hole(&mut s, top(pad), AT, &[("f_hole_diameter", mm(6.0))]);
    let FeatureKind::Hole(h) = s.cx.doc.feature(hole).unwrap().kind.clone() else {
        panic!("not a hole")
    };
    let sketch = s.cx.doc.sketch_mut(h.sketch).unwrap();
    assert!(sketch.constraints.is_empty(), "the point is free");
    let (point, at) = point_of(sketch).unwrap();
    for (dir, v) in [(Measure::Horizontal, at.x), (Measure::Vertical, at.y)] {
        sketch.constrain(ConstraintKind::DirectedDistance {
            a: Ref::start(point),
            b: Ref::ORIGIN,
            value: v.abs(),
            side: if v < 0.0 { -1 } else { 1 },
            dir,
        });
    }
    s.refresh();
    let sketch_name = s.cx.doc.feature(h.sketch).unwrap().name.clone();
    let rows: Vec<_> = s
        .param_rows()
        .into_iter()
        .filter(|r| r.name.starts_with(&format!("{sketch_name}\\")))
        .collect();
    // The two dimensions, and the point's own H and V (curve-laws.md).
    let is_dimension = |r: &&crate::params::ParamRow| {
        matches!(&r.target, crate::params::ParamRef::Feature { path, .. }
            if crate::params::fields::dimension_of(path).is_some())
    };
    assert_eq!(rows.iter().filter(is_dimension).count(), 2, "{rows:?}");
    assert_eq!(rows.len(), 4, "{rows:?}");
    let h_dim = rows
        .iter()
        .filter(is_dimension)
        .find(|r| (r.value - AT.x).abs() < 1e-9)
        .expect("the H dimension")
        .target
        .clone();
    s.add_parameter(ParamKind::Length, Some("PCD"), Some("32mm"))
        .unwrap();
    s.set_formula(&h_dim, "PCD").unwrap();
    assert!(!s.cx.build.any_failed(), "{:?}", s.cx.build.errors);
    let sketch = s.cx.doc.sketch(h.sketch).unwrap();
    let p =
        s.cx.sketch_plane(h.sketch)
            .unwrap()
            .point(point_of(sketch).unwrap().1, 0.0);
    assert!(p.abs_diff_eq(DVec3::new(32.0, AT.y, 20.0), 1e-9), "{p}");
}

/// The block with a 6 mm hole 8 deep from the top at (30, 20), along the yz
/// plane's normal. The hole's axis lies in the top face, so half the cylinder
/// is in the material: 48000 - 36π.
fn hole_along_a_direction() -> (Session, FeatureId) {
    let mut s = Session::new();
    let pad = block(&mut s);
    s.click_empty();
    assert!(s.run("hole"));
    let body = s.cx.build.shapes[0].feature;
    let sub = face(&s, top(pad));
    s.click_sub_at(body, sub, DVec3::new(30.0, 20.0, 20.0), false);
    s.set_field("f_hole_diameter", mm(6.0));
    s.set_field("f_hole_depth", mm(8.0));
    s.set_field(
        "f_hole_direction",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    assert_eq!(
        s.prompt(),
        "Click a line, a straight edge or a plane: the hole runs along it (empty: normal to the face)"
    );
    let yz = id_of(&s, "yz plane");
    s.click(yz, false);
    assert_eq!(
        dialog_value(&s, "f_hole_direction"),
        FieldValue::Slot {
            filled: Some(Pick::Feature(yz)),
            active: false,
        }
    );
    s.ok();
    assert_eq!(s.error, None, "the hole was refused");
    let id = s.cx.doc.state.features.last().unwrap().id;
    s.cx.doc.state.name = "hole along a direction".into();
    (s, id)
}

#[test]
fn a_hole_runs_along_a_picked_direction() {
    let (mut s, id) = hole_along_a_direction();
    assert!(close(volume(&s), 48000.0 - 36.0 * PI), "{}", volume(&s));
    let wall = cylinder_of(&s, side(id, WALL));
    assert!(
        wall.frame.z.cross(DVec3::X).length() < 1e-9,
        "{}",
        wall.frame.z
    );
    // Emptied, the box gives the hole normal to the face again.
    s.activate(id);
    s.set_field(
        "f_hole_direction",
        FieldValue::Slot {
            filled: None,
            active: false,
        },
    );
    s.ok();
    assert!(close(volume(&s), 48000.0 - 72.0 * PI), "{}", volume(&s));
}

#[test]
fn a_saved_part_keeps_the_hole_direction() {
    let (t, id) = hole_along_a_direction();
    let mut s = Session::new();
    assert!(s.opened(&t.document_text(), None));
    assert_eq!(s.cx.doc.state, t.cx.doc.state);
    let Some(FeatureKind::Hole(h)) = s.cx.doc.feature(id).map(|f| &f.kind) else {
        panic!("not a hole");
    };
    assert!(h.direction.is_some());
}

/// A hole on a cylinder's side.
fn hole_on_cylinder_part() -> Session {
    let mut s = Session::new();
    let pad = round_pad(&mut s, 20.0, 30.0);
    let wall = side(pad, crate::sketch::ElementId(1));
    hole(
        &mut s,
        wall,
        DVec3::new(20.0, 0.0, 15.0),
        &[
            ("f_hole_diameter", mm(6.0)),
            ("f_hole_depth", mm(8.0)),
            ("f_hole_bottom", choice(crate::commands::HOLE_BOTTOMS, 0)),
        ],
    );
    s.refresh();
    assert!(!s.cx.build.any_failed(), "{:?}", s.cx.build.errors);
    s.cx.doc.state.name = "hole on a cylinder".into();
    s
}

#[test]
fn a_saved_part_keeps_its_tangent_plane_support() {
    let t = hole_on_cylinder_part();
    let mut s = Session::new();
    assert!(s.opened(&t.document_text(), None));
    assert_eq!(s.cx.doc.state, t.cx.doc.state);
    assert!(s.cx.doc.state.features.iter().any(|f| matches!(
        &f.kind,
        FeatureKind::Sketch(k) if matches!(k.support, crate::sketch::Support::TangentAt { .. })
    )));
}

/// The straight edge of the body from `a` to `b` (either way).
fn line_edge(s: &Session, a: DVec3, b: DVec3) -> SubRef {
    let solid = &s.cx.build.shapes[0].solid;
    let e = solid
        .edges
        .iter()
        .position(|e| {
            let (p, q) = (e.eval(e.t0), e.eval(e.t1));
            matches!(e.curve, kangal_kernel::curve::Curve::Line(_))
                && ((p.abs_diff_eq(a, 1e-9) && q.abs_diff_eq(b, 1e-9))
                    || (p.abs_diff_eq(b, 1e-9) && q.abs_diff_eq(a, 1e-9)))
        })
        .unwrap_or_else(|| panic!("no edge {a} {b}"));
    SubRef::Edge(e)
}

/// Straight edges picked with the face place the hole by distances in its
/// positioning sketch, measured where it was clicked, so the hole keeps them
/// when the block moves on an update; a vertex puts it on the point.
#[test]
fn straight_edges_or_a_point_place_the_hole_by_constraints() {
    use crate::sketch::ConstraintKind;
    let mut s = Session::new();
    let pad = block(&mut s);
    let body = s.cx.build.shapes[0].feature;
    s.click_empty();
    assert!(s.run("hole"));
    s.click_sub_at(
        body,
        face(&s, top(pad)),
        DVec3::new(15.0, 10.0, 20.0),
        false,
    );
    let front = line_edge(&s, DVec3::new(0.0, 0.0, 20.0), DVec3::new(60.0, 0.0, 20.0));
    let left = line_edge(&s, DVec3::new(0.0, 0.0, 20.0), DVec3::new(0.0, 40.0, 20.0));
    s.click_sub(body, front, false);
    s.click_sub(body, left, false);
    assert!(matches!(
        dialog_value(&s, "f_hole_refs"),
        FieldValue::Slot {
            filled: Some(_),
            ..
        }
    ));
    s.set_field("f_hole_diameter", mm(6.0));
    s.set_field("f_hole_depth", mm(8.0));
    s.ok();
    assert_eq!(s.error, None);
    let hole = s.cx.doc.state.features.last().unwrap().id;
    let FeatureKind::Hole(h) = s.cx.doc.feature(hole).unwrap().kind.clone() else {
        panic!("not a hole")
    };
    let mut values: Vec<f64> =
        s.cx.doc
            .sketch(h.sketch)
            .unwrap()
            .constraints
            .iter()
            .filter_map(|c| match c.kind {
                ConstraintKind::Distance { value, .. } => Some(value),
                _ => None,
            })
            .collect();
    values.sort_by(f64::total_cmp);
    assert_eq!(values.len(), 2, "{values:?}");
    assert!((values[0] - 10.0).abs() < 1e-9 && (values[1] - 15.0).abs() < 1e-9);
    // The block moves by (5, 3): the hole keeps its distances to the edges.
    let FeatureKind::Pad(p) = s.cx.doc.feature(pad).unwrap().kind.clone() else {
        panic!("not a pad")
    };
    let sk = s.cx.doc.sketch_mut(p.sketch).unwrap();
    for e in &mut sk.elements {
        if let SketchEntity::Line { a, b } = &mut e.curve {
            *a += DVec2::new(5.0, 3.0);
            *b += DVec2::new(5.0, 3.0);
        }
    }
    s.refresh();
    assert_eq!(s.cx.build.errors, vec![]);
    assert!(
        hole_centre(&s, hole).abs_diff_eq(DVec3::new(20.0, 13.0, 20.0), 1e-9),
        "{}",
        hole_centre(&s, hole)
    );
    // Redefined, the box still holds them; a vertex instead puts the hole
    // on it.
    s.activate(hole);
    assert!(matches!(
        dialog_value(&s, "f_hole_refs"),
        FieldValue::Slot {
            filled: Some(_),
            ..
        }
    ));
    let shape = &s.cx.build.shapes[0];
    let corner = (0..shape.solid.vertices.len())
        .find(|&v| shape.solid.vertices[v].abs_diff_eq(DVec3::new(65.0, 43.0, 20.0), 1e-9))
        .expect("the corner");
    s.click_sub(body, SubRef::Vertex(corner), false);
    s.ok();
    assert_eq!(s.error, None);
    assert!(hole_centre(&s, hole).abs_diff_eq(DVec3::new(65.0, 43.0, 20.0), 1e-9));
}
