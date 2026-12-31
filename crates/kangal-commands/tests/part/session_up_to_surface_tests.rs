// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pad, Pocket and Hole limited by curved faces (Up to next, Up to last,
//! Up to surface onto cylinders), driven through the session like a user
//! on a pillow block: exact volumes, undo / redo, save / open, a
//! redefinition, a radius change the limit follows, and a refused case.
//! See docs/design/up-to-surface.md.

use crate::command::FieldValue;
use crate::commands::LIMIT_TYPES;
use crate::doc::{FeatureId, LimitType};
use crate::naming::SubRef;
use crate::session::Session;
use crate::sketch::SketchEntity;
use glam::DVec3;
use kangal_kernel::brep::Surface;
use kangal_kernel::geom::Plane;

fn id_of(s: &Session, name: &str) -> FeatureId {
    s.cx.doc
        .state
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no {name}"))
        .id
}

fn last(s: &Session) -> FeatureId {
    s.cx.doc.state.features.last().unwrap().id
}

/// Starts a sketch on the feature `on`, draws `curves` (built in the
/// sketch's plane) and leaves the Sketcher; the sketch stays selected.
fn sketch(
    s: &mut Session,
    on: FeatureId,
    curves: impl Fn(&Plane) -> Vec<SketchEntity>,
) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    s.click(on, false);
    let id = s.cx.active_sketch.expect("the support was accepted");
    let plane = s.cx.sketch_plane(id).unwrap();
    for c in curves(&plane) {
        s.cx.doc.sketch_mut(id).unwrap().add(c);
    }
    assert!(s.run("exit_sketch"));
    id
}

/// The rectangle [x0, x1] x [y0, y1] of world points at height z.
fn rect(p: &Plane, x0: f64, y0: f64, x1: f64, y1: f64, z: f64) -> Vec<SketchEntity> {
    let q = [
        DVec3::new(x0, y0, z),
        DVec3::new(x1, y0, z),
        DVec3::new(x1, y1, z),
        DVec3::new(x0, y1, z),
    ]
    .map(|w| p.project(w));
    (0..4)
        .map(|i| SketchEntity::Line {
            a: q[i],
            b: q[(i + 1) % 4],
        })
        .collect()
}

fn circle(p: &Plane, center: DVec3, radius: f64) -> Vec<SketchEntity> {
    vec![SketchEntity::Circle {
        center: p.project(center),
        radius,
    }]
}

fn ty(kind: LimitType) -> FieldValue {
    FieldValue::Choice {
        options: LIMIT_TYPES,
        selected: LimitType::ALL.iter().position(|k| *k == kind).unwrap(),
    }
}

/// Runs `command` on the selected sketch with these fields, then OK.
fn extrude(s: &mut Session, command: &str, fields: &[(&str, FieldValue)]) -> FeatureId {
    assert!(s.run(command));
    for (key, value) in fields {
        s.set_field(key, *value);
    }
    s.ok();
    assert_eq!(s.error, None, "{command} was refused");
    assert_eq!(s.active_id(), None);
    last(s)
}

/// The exact volume of the single solid, which must be valid.
fn volume(s: &Session) -> f64 {
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    assert_eq!(s.cx.build.shapes.len(), 1);
    let solid = &s.cx.build.shapes[0].solid;
    assert_eq!(kangal_kernel::check_solid(solid), Ok(()));
    crate::measure::solid_properties(solid)
        .expect("measurable")
        .volume
}

fn close(a: f64, b: f64, rel: f64) -> bool {
    (a - b).abs() <= rel * b.abs().max(1.0)
}

/// ∫ √(r² − x²) dx over [−a, a]: the area under a circle's top arc.
fn segment(r: f64, a: f64) -> f64 {
    a * (r * r - a * a).sqrt() + r * r * (a / r).asin()
}

const MIRRORED: [(&str, FieldValue); 2] = [
    ("f_length", FieldValue::Length(15.0)),
    ("f_mirrored", FieldValue::Bool(true)),
];

/// A pillow block: a base 80 x 30 x 10, a housing cylinder of radius 20
/// along y with its axis at z = 25, a bore of radius 10 through it, and a
/// plane 60 above the xy plane for the oil hole. Returns the session, the
/// bore pocket, its sketch and the plane.
fn pillow_block() -> (Session, FeatureId, FeatureId, FeatureId) {
    let mut s = Session::new();
    let (xy, zx) = (id_of(&s, "xy plane"), id_of(&s, "zx plane"));
    sketch(&mut s, xy, |p| rect(p, -40.0, -15.0, 40.0, 15.0, 0.0));
    extrude(&mut s, "pad", &[("f_length", FieldValue::Length(10.0))]);
    let axis = DVec3::new(0.0, 0.0, 25.0);
    sketch(&mut s, zx, |p| circle(p, axis, 20.0));
    extrude(&mut s, "pad", &MIRRORED);
    let bore_sketch = sketch(&mut s, zx, |p| circle(p, axis, 10.0));
    let bore = extrude(&mut s, "pocket", &MIRRORED);
    s.click_empty();
    assert!(s.run("ref_plane"));
    s.click(xy, false);
    s.set_field("f_pl_offset", FieldValue::Length(60.0));
    s.ok();
    assert_eq!(s.error, None);
    let plane = last(&s);
    (s, bore, bore_sketch, plane)
}

/// The face of the body on the bore: the cylinder of radius `r` about y.
fn bore_face(s: &Session, r: f64) -> (FeatureId, usize) {
    let shape = &s.cx.build.shapes[0];
    let i = (0..shape.solid.faces.len())
        .find(|&f| {
            matches!(&shape.solid.faces[f].surface,
                Surface::Cylinder(c) if (c.radius - r).abs() < 1e-9)
        })
        .expect("the bore face");
    (shape.feature, i)
}

/// The material an 8 x 10 slot removes between the housing (radius 20)
/// and a bore of radius `bore`.
fn slot(bore: f64) -> f64 {
    10.0 * (segment(20.0, 4.0) - segment(bore, 4.0))
}

#[test]
fn an_oil_slot_pocket_up_to_next_stops_on_the_bore() {
    let (mut s, bore, bore_sketch, plane) = pillow_block();
    let block = volume(&s);
    sketch(&mut s, plane, |p| rect(p, -4.0, -5.0, 4.0, 5.0, 60.0));
    let pocket = extrude(&mut s, "pocket", &[("f_type", ty(LimitType::UpToNext))]);
    assert!(close(block - volume(&s), slot(10.0), 1e-9));
    // The slot breaks into the bore: its floor is the bore face itself,
    // still one cylinder of radius 10.
    bore_face(&s, 10.0);

    // Undo / redo.
    let cut = volume(&s);
    assert!(s.run("undo"));
    assert!(close(volume(&s), block, 1e-12));
    assert!(s.run("redo"));
    assert!(close(volume(&s), cut, 1e-12));

    // Save and open.
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert!(close(volume(&t), cut, 1e-12));

    // The same limit as Up to surface on the bore face.
    s.activate(pocket);
    s.set_field("f_type", ty(LimitType::UpToSurface));
    let (body, face) = bore_face(&s, 10.0);
    s.click_sub(body, SubRef::Face(face), false);
    s.ok();
    assert_eq!(s.error, None);
    assert!(close(volume(&s), cut, 1e-9));

    // A smaller bore: the slot follows it down.
    s.cx.doc.checkpoint();
    let sk = s.cx.doc.sketch_mut(bore_sketch).unwrap();
    for e in sk.elements.iter_mut() {
        if let SketchEntity::Circle { radius, .. } = &mut e.curve {
            *radius = 8.0;
        }
    }
    s.refresh();
    assert_eq!(s.cx.build.error(bore), None);
    let block8 = block + 30.0 * std::f64::consts::PI * (100.0 - 64.0);
    assert!(close(block8 - volume(&s), slot(8.0), 1e-9));
}

#[test]
fn a_slot_wider_than_the_bore_is_refused_with_words() {
    let (mut s, _, _, plane) = pillow_block();
    let block = volume(&s);
    sketch(&mut s, plane, |p| rect(p, -12.0, -5.0, 12.0, 5.0, 60.0));
    assert!(s.run("pocket"));
    s.set_field("f_type", ty(LimitType::UpToSurface));
    let (body, face) = bore_face(&s, 10.0);
    s.click_sub(body, SubRef::Face(face), false);
    s.ok();
    assert_eq!(s.error, Some("err_limit_not_covered"));
    assert_eq!(s.active_id(), Some("pocket"), "the dialog stays open");
    s.cancel();
    assert!(close(volume(&s), block, 1e-12));
}

#[test]
fn a_pad_up_to_next_from_inside_the_bore_fills_it_to_the_wall() {
    let (mut s, _, _, _) = pillow_block();
    let block = volume(&s);
    // A plane through the bore's axis; a 6 x 6 boss on it going up stops
    // on the bore wall.
    let xy = id_of(&s, "xy plane");
    s.click_empty();
    assert!(s.run("ref_plane"));
    s.click(xy, false);
    s.set_field("f_pl_offset", FieldValue::Length(25.0));
    s.ok();
    let mid = last(&s);
    sketch(&mut s, mid, |p| rect(p, -3.0, -3.0, 3.0, 3.0, 25.0));
    extrude(&mut s, "pad", &[("f_type", ty(LimitType::UpToNext))]);
    assert!(close(volume(&s) - block, 6.0 * segment(10.0, 3.0), 1e-9));
}

#[test]
fn an_oil_hole_up_to_next_stops_on_the_bore() {
    let (mut s, _, _, plane) = pillow_block();
    let block = volume(&s);
    s.click_empty();
    assert!(s.run("hole"));
    s.click(plane, false);
    s.set_field("f_hole_diameter", FieldValue::Length(6.0));
    s.set_field(
        "f_hole_extension",
        FieldValue::Choice {
            options: crate::commands::HOLE_EXTENSIONS,
            selected: 1,
        },
    );
    s.ok();
    assert_eq!(s.error, None, "the hole was refused");
    // ∫∫ over the disc of radius 3 of √(400 − x²) − √(100 − x²): with
    // x = 3 sin t the integrand is smooth, the midpoint rule converges fast.
    let n = 20_000;
    let h = std::f64::consts::PI / n as f64;
    let removed: f64 = (0..n)
        .map(|k| {
            let t = -std::f64::consts::FRAC_PI_2 + h * (k as f64 + 0.5);
            let x = 3.0 * t.sin();
            18.0 * t.cos().powi(2) * ((400.0 - x * x).sqrt() - (100.0 - x * x).sqrt())
        })
        .sum::<f64>()
        * h;
    // The seams of the hole on the housing and the bore are
    // cylinder-cylinder curves, which the volume integrates numerically.
    assert!(
        close(block - volume(&s), removed, 1e-7),
        "{} vs {removed}",
        block - volume(&s)
    );
}

// ---- Plane, Tangent to surface ---------------------------------------------------

/// A reference point by coordinates.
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

/// Opens the Plane dialog on Tangent to surface.
fn tangent_dialog(s: &mut Session) {
    s.click_empty();
    assert!(s.run("ref_plane"));
    let types = crate::commands::REF_PLANE_TYPES;
    let tangent = types.iter().position(|t| *t == "pl_type_tangent").unwrap();
    s.set_field(
        "f_pl_type",
        FieldValue::Choice {
            options: types,
            selected: tangent,
        },
    );
}

fn plane_of(s: &Session, id: FeatureId) -> Plane {
    match s.cx.build.resolved(id) {
        Some(crate::reference::Resolved::Plane(p)) => p,
        other => panic!("not a plane: {other:?} ({:?})", s.cx.build.error(id)),
    }
}

/// A stepped shaft along z: radius 15 over z 0..20, radius `r` over
/// z 20..60. Returns the session and the sketch of the small diameter.
fn shaft(r: f64) -> (Session, FeatureId) {
    let mut s = Session::new();
    let xy = id_of(&s, "xy plane");
    sketch(&mut s, xy, |p| circle(p, DVec3::ZERO, 15.0));
    extrude(&mut s, "pad", &[("f_length", FieldValue::Length(20.0))]);
    s.click_empty();
    assert!(s.run("ref_plane"));
    s.click(xy, false);
    s.set_field("f_pl_offset", FieldValue::Length(20.0));
    s.ok();
    let step = last(&s);
    let small = sketch(&mut s, step, |p| circle(p, DVec3::new(0.0, 0.0, 20.0), r));
    extrude(&mut s, "pad", &[("f_length", FieldValue::Length(40.0))]);
    (s, small)
}

/// The volume of the shaft whose small diameter has radius `r`, with a
/// keyway 4 wide and 20 long cut 3 deep from the tangent plane.
fn keyed_shaft(r: f64) -> f64 {
    let pi = std::f64::consts::PI;
    pi * 225.0 * 20.0 + pi * r * r * 40.0 - 20.0 * (segment(r, 2.0) - 4.0 * (r - 3.0))
}

#[test]
fn a_keyway_on_a_tangent_plane_follows_a_diameter_change() {
    let (mut s, small) = shaft(10.0);
    let at = point_at(&mut s, DVec3::new(30.0, 0.0, 45.0));
    tangent_dialog(&mut s);
    let keys: Vec<&str> = s.dialog().unwrap().iter().map(|f| f.key).collect();
    assert!(keys.contains(&"f_pl_surface") && keys.contains(&"f_pl_point"));
    assert_eq!(s.prompt(), "Select a surface: any face, or a plane");
    // OK with empty boxes is refused with a reason; the dialog stays open.
    s.ok();
    assert!(s.error.is_some());
    assert_eq!(s.active_id(), Some("ref_plane"));
    let (body, face) = bore_face(&s, 10.0);
    s.click_sub(body, SubRef::Face(face), false);
    s.click(at, false);
    s.ok();
    assert_eq!(s.error, None);
    let tangent = last(&s);
    let p = plane_of(&s, tangent);
    assert!(p.origin.abs_diff_eq(DVec3::new(10.0, 0.0, 45.0), 1e-9));
    assert!(
        p.normal().abs_diff_eq(DVec3::X, 1e-12),
        "out of the material"
    );
    assert!(p.x.abs_diff_eq(DVec3::Z, 1e-12), "x along the shaft's axis");

    // The keyway: sketched on the tangent plane, pocketed 3 deep.
    sketch(&mut s, tangent, |p| {
        let q = [
            DVec3::new(10.0, -2.0, 30.0),
            DVec3::new(10.0, 2.0, 30.0),
            DVec3::new(10.0, 2.0, 50.0),
            DVec3::new(10.0, -2.0, 50.0),
        ]
        .map(|w| p.project(w));
        (0..4)
            .map(|i| SketchEntity::Line {
                a: q[i],
                b: q[(i + 1) % 4],
            })
            .collect()
    });
    extrude(&mut s, "pocket", &[("f_length", FieldValue::Length(3.0))]);
    assert!(close(volume(&s), keyed_shaft(10.0), 1e-9));

    // Undo / redo, save / open.
    let keyed = volume(&s);
    assert!(s.run("undo"));
    assert!(volume(&s) > keyed);
    assert!(s.run("redo"));
    assert!(close(volume(&s), keyed, 1e-12));
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert!(close(volume(&t), keyed, 1e-12));
    assert!(plane_of(&t, tangent).origin.abs_diff_eq(p.origin, 1e-12));

    // A larger diameter: the plane and the keyway move with the surface.
    s.cx.doc.checkpoint();
    for e in s.cx.doc.sketch_mut(small).unwrap().elements.iter_mut() {
        if let SketchEntity::Circle { radius, .. } = &mut e.curve {
            *radius = 12.0;
        }
    }
    s.refresh();
    let moved = plane_of(&s, tangent);
    assert!(moved.origin.abs_diff_eq(DVec3::new(12.0, 0.0, 45.0), 1e-9));
    assert!(close(volume(&s), keyed_shaft(12.0), 1e-9));
    assert!(s.run("undo"));
    assert!(close(volume(&s), keyed, 1e-12));
}

#[test]
fn a_tangent_plane_refuses_a_point_on_the_axis() {
    let (mut s, _) = shaft(10.0);
    let on_axis = point_at(&mut s, DVec3::new(0.0, 0.0, 45.0));
    tangent_dialog(&mut s);
    let (body, face) = bore_face(&s, 10.0);
    s.click_sub(body, SubRef::Face(face), false);
    s.click(on_axis, false);
    s.ok();
    assert_eq!(s.error, Some("err_plane_tangent_point"));
    assert_eq!(s.active_id(), Some("ref_plane"), "the dialog stays open");
    s.cancel();
    // On a plane: the plane itself, through the point's projection.
    let xy = id_of(&s, "xy plane");
    tangent_dialog(&mut s);
    s.click(xy, false);
    s.click(on_axis, false);
    s.ok();
    assert_eq!(s.error, None);
    let p = plane_of(&s, last(&s));
    assert!(p.origin.abs_diff_eq(DVec3::ZERO, 1e-12));
    assert!(p.normal().abs_diff_eq(DVec3::Z, 1e-12));
}

// ---- Three-way valve body: limits that must stop the whole profile ----
//
// docs/design/up-to-limits.md. The body has Dn = 25, its ports on offset planes
// instead of on the faces they coincide with.

const DN: f64 = 25.0;

/// A plane `offset` from the origin plane `base`.
fn offset_plane(s: &mut Session, base: FeatureId, offset: f64) -> FeatureId {
    s.click_empty();
    assert!(s.run("ref_plane"));
    s.click(base, false);
    s.set_field("f_pl_offset", FieldValue::Length(offset));
    s.ok();
    assert_eq!(s.error, None);
    last(s)
}

/// A port along the normal of the origin plane `base` (`axis` its unit
/// normal): the boss Ø(Dn + 30) x 30 from the cube face, the flange
/// Ø(Dn + 65) x 12 at its end.
fn port(s: &mut Session, base: FeatureId, axis: DVec3) {
    let boss = offset_plane(s, base, 35.0);
    sketch(s, boss, |p| circle(p, axis * 35.0, (DN + 30.0) / 2.0));
    extrude(s, "pad", &[("f_length", FieldValue::Length(30.0))]);
    let flange = offset_plane(s, base, 65.0);
    sketch(s, flange, |p| circle(p, axis * 65.0, (DN + 65.0) / 2.0));
    extrude(s, "pad", &[("f_length", FieldValue::Length(12.0))]);
}

/// A hole Ø`d` on `plane` at its origin with the extension `ext` (an index
/// of `HOLE_EXTENSIONS`); OK is left to the caller.
fn hole_dialog(s: &mut Session, plane: FeatureId, d: f64, ext: usize) {
    s.click_empty();
    assert!(s.run("hole"));
    s.click(plane, false);
    s.set_field("f_hole_diameter", FieldValue::Length(d));
    s.set_field(
        "f_hole_extension",
        FieldValue::Choice {
            options: crate::commands::HOLE_EXTENSIONS,
            selected: ext,
        },
    );
}

/// The 70 cube centred on the origin with the +x port and its bore Ø Dn Up to
/// next (through the cube: there is no cavity yet). Returns the session and
/// the plane of the +x flange face (x = 77).
fn valve() -> (Session, FeatureId) {
    let mut s = Session::new();
    let (xy, yz) = (id_of(&s, "xy plane"), id_of(&s, "yz plane"));
    sketch(&mut s, xy, |p| rect(p, -35.0, -35.0, 35.0, 35.0, 0.0));
    extrude(
        &mut s,
        "pad",
        &[
            ("f_length", FieldValue::Length(35.0)),
            ("f_mirrored", FieldValue::Bool(true)),
        ],
    );
    port(&mut s, yz, DVec3::X);
    let face = offset_plane(&mut s, yz, 77.0);
    let before = volume(&s);
    hole_dialog(&mut s, face, DN, 1);
    s.ok();
    assert_eq!(s.error, None, "the +x bore was refused");
    let r = DN / 2.0;
    assert!(close(before - volume(&s), PI * r * r * 112.0, 1e-9));
    (s, face)
}

use std::f64::consts::PI;

/// The cylindrical face of radius `r` whose axis runs along `axis`.
fn cylinder_face(s: &Session, r: f64, axis: DVec3) -> (FeatureId, usize) {
    let shape = &s.cx.build.shapes[0];
    let i = (0..shape.solid.faces.len())
        .find(|&f| {
            matches!(&shape.solid.faces[f].surface,
                Surface::Cylinder(c) if (c.radius - r).abs() < 1e-9
                    && c.frame.z.cross(axis).length() < 1e-9)
        })
        .expect("the cylindrical face");
    (shape.feature, i)
}

#[test]
fn an_equal_tee_hole_up_to_next_stops_on_the_other_bore() {
    let (mut s, _) = valve();
    let xy = id_of(&s, "xy plane");
    port(&mut s, xy, DVec3::Z);
    let top = offset_plane(&mut s, xy, 77.0);
    let before = volume(&s);
    hole_dialog(&mut s, top, DN, 1);
    s.ok();
    assert_eq!(s.error, None, "the +z bore was refused");
    // Down from z = 77 to the top of the +x bore, whose outermost rays
    // only touch it: ∫∫ over the disc of √(r² − y²) is 8r³ / 3.
    let r = DN / 2.0;
    let removed = PI * r * r * 77.0 - 8.0 * r.powi(3) / 3.0;
    assert!(
        close(before - volume(&s), removed, 1e-7),
        "{} vs {removed}",
        before - volume(&s)
    );
}

#[test]
fn a_hole_up_to_surface_takes_the_bore_face() {
    let (mut s, _) = valve();
    let xy = id_of(&s, "xy plane");
    port(&mut s, xy, DVec3::Z);
    let top = offset_plane(&mut s, xy, 77.0);
    let before = volume(&s);
    hole_dialog(&mut s, top, DN, 4);
    assert_eq!(
        s.prompt(),
        crate::i18n::tr(s.lang, "prompt_limit_surface"),
        "the Limit box asks for curved faces too"
    );
    let (body, bore) = cylinder_face(&s, DN / 2.0, DVec3::X);
    s.click_sub(body, SubRef::Face(bore), false);
    s.ok();
    assert_eq!(s.error, None, "the hole was refused");
    let r = DN / 2.0;
    let removed = PI * r * r * 77.0 - 8.0 * r.powi(3) / 3.0;
    assert!(close(before - volume(&s), removed, 1e-7));
}

#[test]
fn a_hole_limit_box_says_why_it_refuses_a_face() {
    let (mut s, _) = valve();
    let xy = id_of(&s, "xy plane");
    port(&mut s, xy, DVec3::Z);
    let top = offset_plane(&mut s, xy, 77.0);
    // Up to plane takes planes and planar faces: the bore is refused in
    // words, and the box stays empty.
    hole_dialog(&mut s, top, DN, 3);
    let (body, bore) = cylinder_face(&s, DN / 2.0, DVec3::X);
    s.click_sub(body, SubRef::Face(bore), false);
    let refused = crate::i18n::tr(s.lang, "err_limit_plane_kind");
    assert_eq!(s.field_text("f_hole_state"), refused, "the note says why");
    let limit = s
        .dialog()
        .unwrap()
        .into_iter()
        .find(|f| f.key == "f_limit")
        .unwrap();
    assert!(matches!(
        limit.value,
        FieldValue::Slot {
            filled: None,
            active: true
        }
    ));
    // A plane is taken and the note goes.
    s.click(xy, false);
    assert_ne!(s.field_text("f_hole_state"), refused);
    s.cancel();
}

/// Plane.2: 60 from the z axis at 45 degrees between the +x and +y ports, its
/// normal pointing away from the cube.
fn plane_2(s: &mut Session) -> FeatureId {
    let yz = id_of(s, "yz plane");
    let a = point_at(s, DVec3::ZERO);
    let b = point_at(s, DVec3::Z * 10.0);
    s.click_empty();
    assert!(s.run("ref_line"));
    s.click(a, false);
    s.click(b, false);
    s.ok();
    assert_eq!(s.error, None);
    let axis = last(s);
    s.click_empty();
    assert!(s.run("ref_plane"));
    let types = crate::commands::REF_PLANE_TYPES;
    let angle = types.iter().position(|t| *t == "pl_type_angle").unwrap();
    s.set_field(
        "f_pl_type",
        FieldValue::Choice {
            options: types,
            selected: angle,
        },
    );
    s.click(axis, false);
    s.click(yz, false);
    s.set_field("f_pl_angle", FieldValue::Angle(45f64.to_radians()));
    s.ok();
    assert_eq!(s.error, None);
    let plane_1 = last(s);
    let n = plane_of(s, plane_1).normal();
    // The angle's sense is the plane dialog's; the port goes between +x
    // and +y.
    let offset = if n.y > 0.0 { 60.0 } else { -60.0 };
    let plane_2 = offset_plane(s, plane_1, offset);
    let p = plane_of(s, plane_2);
    let c = std::f64::consts::FRAC_PI_4.cos();
    assert!((p.origin - DVec3::new(60.0 * c, 60.0 * c, 0.0)).length() < 1e-9);
    plane_2
}

#[test]
fn a_45_degree_port_up_to_next_beside_the_flange_is_refused() {
    let (mut s, _) = valve();
    let before = volume(&s);
    let plane_2 = plane_2(&mut s);
    let o = plane_of(&s, plane_2).origin;
    sketch(&mut s, plane_2, |p| circle(p, o, (DN + 30.0) / 2.0));
    let n = plane_of(&s, plane_2).normal();
    // The pad goes away from the cube when the plane looks away from it,
    // else reversed.
    let outward = n.dot(o) > 0.0;
    // Away from the cube the nearest face, the +x flange's back face, covers
    // only part of the port: refused, not an end cap out in the air on that
    // face's plane.
    assert!(s.run("pad"));
    s.set_field("f_type", ty(LimitType::UpToNext));
    s.set_field("f_reversed", FieldValue::Bool(!outward));
    s.ok();
    assert_eq!(s.error, Some("err_limit_partial"));
    assert_eq!(s.active_id(), Some("pad"), "the dialog stays open");
    // Toward the cube the faces share the profile: the message says so, not
    // "behind the profile", and names them.
    s.set_field("f_reversed", FieldValue::Bool(outward));
    s.ok();
    assert_eq!(s.error, Some("err_limit_several"));
    let note = s.field_text("f_extrude_state");
    assert!(
        note.starts_with("No single face stops the whole profile"),
        "{note}"
    );
    assert!(
        note.matches("\\Side.").count() >= 2,
        "two faces or more: {note}"
    );
    s.cancel();
    assert!(close(volume(&s), before, 1e-12));
}

#[test]
fn a_pad_up_to_next_whose_face_stops_it_whole_still_works() {
    // The same port, small enough to land whole on the flange's back face
    // from the air beside the boss: Up to next takes that face.
    let (mut s, _) = valve();
    let before = volume(&s);
    let plane_2 = plane_2(&mut s);
    let p2 = plane_of(&s, plane_2);
    let n = p2.normal();
    let outward = n.dot(p2.origin) > 0.0;
    let dir = if outward { n } else { -n };
    // Along the plane toward +x by 18, up 10: starts beside the boss.
    let side = DVec3::new(1.0, -1.0, 0.0).normalize();
    let start = p2.origin + side * 18.0 + DVec3::Z * 10.0;
    sketch(&mut s, plane_2, |p| circle(p, start, 1.0));
    extrude(
        &mut s,
        "pad",
        &[
            ("f_type", ty(LimitType::UpToNext)),
            ("f_reversed", FieldValue::Bool(!outward)),
        ],
    );
    // A cylinder r = 1 from the plane to x = 65, cut obliquely at both
    // ends: its volume is πr² times the length along its axis at the centre.
    let length = (65.0 - start.x) / dir.x;
    assert!(close(volume(&s) - before, PI * length, 1e-9));
}

// ---- The web Up to next onto a tilted boss ----------------------------------------

/// The rectangle |y| <= `hy`, |z| <= `hz` on a plane normal to x.
fn web_rect(p: &Plane, x: f64, hy: f64, hz: f64) -> Vec<SketchEntity> {
    let q =
        [(-hy, -hz), (hy, -hz), (hy, hz), (-hy, hz)].map(|(y, z)| p.project(DVec3::new(x, y, z)));
    (0..4)
        .map(|i| SketchEntity::Line {
            a: q[i],
            b: q[(i + 1) % 4],
        })
        .collect()
}

/// Boss 2 of the robot arm link: Ø50 x 34 (17 each way) about (100, 0, 0),
/// sketched on a plane through the x axis at `deg` to xy (90: along y), and the
/// web's sketch on a plane normal to x at x = 50 with the web section 2`hy` x
/// 2`hz`. Returns the session, whether the web must be reversed to go toward
/// +x, and the boss's plane.
fn tilted_boss(deg: f64, hy: f64, hz: f64) -> (Session, bool, FeatureId) {
    let mut s = Session::new();
    let (xy, yz) = (id_of(&s, "xy plane"), id_of(&s, "yz plane"));
    let a = point_at(&mut s, DVec3::ZERO);
    let b = point_at(&mut s, DVec3::X * 10.0);
    s.click_empty();
    assert!(s.run("ref_line"));
    s.click(a, false);
    s.click(b, false);
    s.ok();
    assert_eq!(s.error, None);
    let axis = last(&s);
    s.click_empty();
    assert!(s.run("ref_plane"));
    let types = crate::commands::REF_PLANE_TYPES;
    let angle = types.iter().position(|t| *t == "pl_type_angle").unwrap();
    s.set_field(
        "f_pl_type",
        FieldValue::Choice {
            options: types,
            selected: angle,
        },
    );
    s.click(axis, false);
    s.click(xy, false);
    s.set_field("f_pl_angle", FieldValue::Angle(deg.to_radians()));
    s.ok();
    assert_eq!(s.error, None);
    let plane = last(&s);
    sketch(&mut s, plane, |p| circle(p, DVec3::X * 100.0, 25.0));
    extrude(
        &mut s,
        "pad",
        &[
            ("f_length", FieldValue::Length(17.0)),
            ("f_mirrored", FieldValue::Bool(true)),
        ],
    );
    let web_plane = offset_plane(&mut s, yz, 50.0);
    let reversed = plane_of(&s, web_plane).normal().x < 0.0;
    sketch(&mut s, web_plane, |p| web_rect(p, 50.0, hy, hz));
    (s, reversed, plane)
}

fn up_to_next(reversed: bool) -> [(&'static str, FieldValue); 2] {
    [
        ("f_type", ty(LimitType::UpToNext)),
        ("f_reversed", FieldValue::Bool(reversed)),
    ]
}

/// At 90 degrees the 30 x 40 web stops whole on the boss cylinder; at 75 its
/// corners reach 19.66 along the tilted axis, past the boss's end at 17, and
/// pass beside the boss into the air: refused naming the cylinder alone (the
/// end faces run along the web, they stop no ray). A 20 x 30 web fits inside
/// the tilted boss and stops on the cylinder.
#[test]
fn a_web_up_to_next_onto_a_tilted_boss() {
    let boss = PI * 25.0 * 25.0 * 34.0;
    let (mut s, reversed, _) = tilted_boss(90.0, 15.0, 20.0);
    extrude(&mut s, "pad", &up_to_next(reversed));
    let web = 30.0 * (50.0 * 40.0 - segment(25.0, 20.0));
    assert!(close(volume(&s), boss + web, 1e-9), "{}", volume(&s));

    let (mut s, reversed, _) = tilted_boss(75.0, 15.0, 20.0);
    assert!(s.run("pad"));
    for (key, value) in up_to_next(reversed) {
        s.set_field(key, value);
    }
    s.ok();
    assert_eq!(s.error, Some("err_limit_partial"));
    let note = s.field_text("f_extrude_state");
    assert!(note.contains("Pad.1\\Side."), "{note}");
    assert_eq!(note.matches("\\Side.").count(), 1, "one face: {note}");
    s.cancel();

    let (mut s, reversed, _) = tilted_boss(75.0, 10.0, 15.0);
    let before = volume(&s);
    extrude(&mut s, "pad", &up_to_next(reversed));
    assert!(volume(&s) > before + 20.0 * 30.0 * 20.0);
}

/// A web whose rays each meet one of two faces first (a stepped target: block A
/// at x 100, block B at x 110 beside it, overlapping) stops on both (the
/// stepped Up to next): the half at y < 0 runs 50 to block A, the half at y > 0
/// runs 60 to block B.
#[test]
fn several_faces_that_stop_the_profile_together_each_stop_it() {
    let mut s = Session::new();
    let (xy, yz) = (id_of(&s, "xy plane"), id_of(&s, "yz plane"));
    sketch(&mut s, xy, |p| rect(p, 100.0, -20.0, 120.0, 0.0, 0.0));
    extrude(
        &mut s,
        "pad",
        &[
            ("f_length", FieldValue::Length(20.0)),
            ("f_mirrored", FieldValue::Bool(true)),
        ],
    );
    sketch(&mut s, xy, |p| rect(p, 110.0, -1.0, 130.0, 20.0, 0.0));
    extrude(
        &mut s,
        "pad",
        &[
            ("f_length", FieldValue::Length(20.0)),
            ("f_mirrored", FieldValue::Bool(true)),
        ],
    );
    let before = volume(&s);
    let web_plane = offset_plane(&mut s, yz, 50.0);
    let reversed = plane_of(&s, web_plane).normal().x < 0.0;
    sketch(&mut s, web_plane, |p| web_rect(p, 50.0, 10.0, 5.0));
    assert!(s.run("pad"));
    for (key, value) in up_to_next(reversed) {
        s.set_field(key, value);
    }
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.active_id(), None);
    // 10 x 10 x 50 + 10 x 10 x 60.
    assert!(close(volume(&s), before + 11000.0, 1e-9), "{}", volume(&s));
}

/// The face of the first shape that holds `p`.
fn face_holding(s: &Session, p: DVec3) -> (FeatureId, usize) {
    use kangal_kernel::measure::{closest, Target};
    let shape = &s.cx.build.shapes[0];
    let solid = &shape.solid;
    let f = (0..solid.faces.len())
        .find(|&face| {
            closest(&Target::Point(p), &Target::Face { solid, face })
                .is_some_and(|c| c.distance < 1e-6)
        })
        .unwrap_or_else(|| panic!("no face at {p}"));
    (shape.feature, f)
}

/// The web made at 90 degrees, a bore Ø28 Up to last concentric to boss 2's end circle;
/// the boss tilted to 75 and the web's limit changed to a Dimension up to the boss centre (`Length/2`).
/// The web's corners now stick out through both end faces of the boss: the bore's rays beside
/// the boss axis leave the end face into the web's corner and leave the material on its faces, so no single
/// face ends the bore. That refusal is right; it names the faces. The end circle is cut open into an arc by
/// the corner; the positioning sketch follows the arc instead of losing it.
#[test]
fn a_web_ending_inside_the_tilted_boss_leaves_the_bore_partial() {
    let (mut s, reversed, plane) = tilted_boss(90.0, 15.0, 20.0);
    let web = extrude(&mut s, "pad", &up_to_next(reversed));
    // The bore on the end face at y = -17 (the plane's normal at 90
    // degrees is -y), concentric to its circle.
    s.click_empty();
    assert!(s.run("hole"));
    let (body, cap) = face_holding(&s, DVec3::new(100.0, -17.0, 20.0));
    s.click_sub_at(
        body,
        SubRef::Face(cap),
        DVec3::new(104.0, -17.0, 3.0),
        false,
    );
    let shape = &s.cx.build.shapes[0];
    let rim = (0..shape.solid.edges.len())
        .find(|&e| match &shape.solid.edges[e].curve {
            kangal_kernel::curve::Curve::Circle(c) => {
                c.center.abs_diff_eq(DVec3::new(100.0, -17.0, 0.0), 1e-9)
                    && (c.radius - 25.0).abs() < 1e-9
            }
            _ => false,
        })
        .expect("the end circle");
    s.click_sub(body, SubRef::Edge(rim), false);
    s.set_field("f_hole_diameter", FieldValue::Length(28.0));
    s.set_field(
        "f_hole_extension",
        FieldValue::Choice {
            options: crate::commands::HOLE_EXTENSIONS,
            selected: 2,
        },
    );
    s.ok();
    assert_eq!(s.error, None);
    let hole = last(&s);
    let crate::doc::FeatureKind::Hole(h) = s.cx.doc.feature(hole).unwrap().kind.clone() else {
        panic!("not a hole")
    };
    let full = volume(&s);
    // 75 degrees: the web Up to next is refused (its corners pass beside
    // the boss) ...
    let angle = crate::params::ParamRef::feature(plane, "Angle");
    s.set_parameter(&angle, "75").unwrap();
    assert_eq!(s.cx.build.error(web), Some("err_limit_partial"));
    // ... and a Dimension up to the boss centre is made.
    s.activate(web);
    s.set_field("f_type", ty(LimitType::Dimension));
    s.set_field("f_length", FieldValue::Length(50.0));
    s.ok();
    assert_eq!(s.cx.build.error(web), None);
    assert_eq!(
        s.cx.build.error(h.sketch),
        None,
        "the sketch follows the arc"
    );
    // Each ray of the bore leaves the material on one of several faces:
    // the message names them.
    let failure = s.cx.build.failure(hole).expect("the bore fails");
    assert_eq!(failure.key, "err_hole_limit_several");
    let named: Vec<FeatureId> = failure
        .detail
        .clone()
        .expect("the faces")
        .0
        .iter()
        .filter_map(|w| match w {
            crate::body::Word::Face { id, .. } => Some(*id),
            _ => None,
        })
        .collect();
    assert!(named.len() >= 2 && named.contains(&web), "{named:?}");
    let sketch = s.cx.doc.sketch(h.sketch).unwrap();
    let projected = sketch.element(sketch.links[0].element).unwrap();
    assert!(
        matches!(projected.curve, SketchEntity::Arc { .. }),
        "{:?}",
        projected.curve
    );
    // Back to 90 degrees and Up to next: everything as it was.
    s.set_parameter(&angle, "90").unwrap();
    s.activate(web);
    s.set_field("f_type", ty(LimitType::UpToNext));
    s.ok();
    assert!(close(volume(&s), full, 1e-9));
}
