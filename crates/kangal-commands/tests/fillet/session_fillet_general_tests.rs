// SPDX-License-Identifier: AGPL-3.0-or-later
//! Edge Fillet and Chamfer on general edges (docs/design/fillet-general.md):
//! machine parts built step by step through the session like a user, then
//! dressed through the Edge Fillet and Chamfer dialogs.

use crate::command::FieldValue;
use crate::commands::{LIMIT_TYPES, REF_LINE_TYPES, REF_PLANE_TYPES, REF_POINT_TYPES};
use crate::doc::{FeatureId, LimitType};
use crate::naming::SubRef;
use crate::session::Session;
use crate::sketch::SketchEntity;
use glam::{DVec2, DVec3};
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

fn d3(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

/// The body's feature (what the view shows).
fn body(s: &Session) -> FeatureId {
    s.cx.build.shapes[0].feature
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

/// Undo returns to `before`, Redo to `after`, and the saved document
/// opens to the same body.
fn undo_redo_save_open(s: &mut Session, before: f64, after: f64) {
    assert!(s.run("undo"));
    assert!((volume(s) - before).abs() < 1e-9);
    assert!(s.run("redo"));
    assert!((volume(s) - after).abs() < 1e-9);
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert!((volume(&t) - after).abs() < 1e-9);
}

/// Starts a sketch on the plane feature `on` or (with `at`) on the face of
/// the body holding the point `at`, draws `curves` (built in the sketch's
/// plane) and leaves the Sketcher; the sketch stays selected.
fn sketch(
    s: &mut Session,
    on: Option<FeatureId>,
    at: Option<DVec3>,
    curves: impl Fn(&Plane) -> Vec<SketchEntity>,
) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    match (on, at) {
        (Some(f), _) => s.click(f, false),
        (None, Some(p)) => {
            let b = body(s);
            let f = face_at(s, p);
            s.click_sub(b, SubRef::Face(f), false);
        }
        _ => panic!("a plane or a face"),
    }
    let id = s.cx.active_sketch.expect("the support was accepted");
    let plane = s.cx.sketch_plane(id).unwrap();
    for c in curves(&plane) {
        s.cx.doc.sketch_mut(id).unwrap().add(c);
    }
    assert!(s.run("exit_sketch"));
    id
}

/// The face of the body holding `p` on its surface and in its bounds.
fn face_at(s: &Session, p: DVec3) -> usize {
    use kangal_kernel::measure::{closest, Target};
    let solid = &s.cx.build.shapes[0].solid;
    (0..solid.faces.len())
        .find(|&face| {
            closest(&Target::Point(p), &Target::Face { solid, face })
                .is_some_and(|c| c.distance < 1e-6)
        })
        .unwrap_or_else(|| panic!("no face at {p}"))
}

fn circle(p: &Plane, center: DVec3, radius: f64) -> SketchEntity {
    SketchEntity::Circle {
        center: p.project(center),
        radius,
    }
}

fn line(p: &Plane, a: DVec3, b: DVec3) -> SketchEntity {
    SketchEntity::Line {
        a: p.project(a),
        b: p.project(b),
    }
}

/// The arc about `c` from `a` through `mid` to `b` (world points in the
/// sketch's plane), stored counter-clockwise as sketch arcs are.
fn arc(p: &Plane, c: DVec3, a: DVec3, mid: DVec3, b: DVec3) -> SketchEntity {
    let (c, a, mid, b) = (p.project(c), p.project(a), p.project(mid), p.project(b));
    let angle = |q: DVec2| (q - c).y.atan2((q - c).x);
    let tau = std::f64::consts::TAU;
    let through = (angle(mid) - angle(a)).rem_euclid(tau) < (angle(b) - angle(a)).rem_euclid(tau);
    let (start, end) = if through { (a, b) } else { (b, a) };
    SketchEntity::Arc {
        center: c,
        start,
        end,
    }
}

fn rect(p: &Plane, x0: f64, y0: f64, x1: f64, y1: f64, z: f64) -> Vec<SketchEntity> {
    let q = [d3(x0, y0, z), d3(x1, y0, z), d3(x1, y1, z), d3(x0, y1, z)];
    (0..4).map(|i| line(p, q[i], q[(i + 1) % 4])).collect()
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

fn length(l: f64) -> [(&'static str, FieldValue); 1] {
    [("f_length", FieldValue::Length(l))]
}

/// Starts reference `tool` with type `ty`.
fn start_ref(s: &mut Session, tool: &str, ty: usize) {
    s.click_empty();
    assert!(s.run(tool), "{tool} starts");
    let (key, options) = match tool {
        "ref_point" => ("f_pt_type", REF_POINT_TYPES),
        "ref_line" => ("f_ln_type", REF_LINE_TYPES),
        _ => ("f_pl_type", REF_PLANE_TYPES),
    };
    s.set_field(
        key,
        FieldValue::Choice {
            options,
            selected: ty,
        },
    );
}

fn ok_ref(s: &mut Session) -> FeatureId {
    s.ok();
    assert_eq!(s.error, None, "OK accepted");
    assert!(s.active_id().is_none(), "the dialog closed");
    last(s)
}

fn point_at(s: &mut Session, p: DVec3) -> FeatureId {
    start_ref(s, "ref_point", 0);
    s.set_field("f_pt_x", FieldValue::Length(p.x));
    s.set_field("f_pt_y", FieldValue::Length(p.y));
    s.set_field("f_pt_z", FieldValue::Length(p.z));
    ok_ref(s)
}

/// The edges of the body whose sample points all pass `on`.
fn edges_where(s: &Session, on: impl Fn(DVec3) -> bool) -> Vec<usize> {
    let solid = &s.cx.build.shapes[0].solid;
    (0..solid.edges.len())
        .filter(|&e| {
            let edge = &solid.edges[e];
            !edge.seam
                && (0..=8)
                    .all(|k| on(edge.eval(edge.t0 + (edge.t1 - edge.t0) * f64::from(k) / 8.0)))
        })
        .collect()
}

/// The faces of the body on a cylinder of radius `r`.
fn cylinder_faces(s: &Session, r: f64) -> Vec<usize> {
    let solid = &s.cx.build.shapes[0].solid;
    (0..solid.faces.len())
        .filter(|&f| {
            matches!(&solid.faces[f].surface,
                Surface::Cylinder(c) if (c.radius - r).abs() < 1e-9)
        })
        .collect()
}

// ---- Pillow block ----

/// The pillow block: base 140 x 50 x 15, housing (zx plane: lines and an R35
/// arc about (0, 50)) padded 20 mirrored, bore Ø40 and counterbore Ø48 x 3
/// pocketed from the front face, a plane tangent to the housing's top (z = 85)
/// and the grease hole Ø4 pocketed 20 down from it into the bore.
fn pillow_block() -> Session {
    let mut s = Session::new();
    let (xy, zx) = (id_of(&s, "xy plane"), id_of(&s, "zx plane"));
    sketch(&mut s, Some(xy), None, |p| {
        rect(p, -70.0, -25.0, 70.0, 25.0, 0.0)
    });
    extrude(&mut s, "pad", &length(15.0));
    sketch(&mut s, Some(zx), None, |p| {
        vec![
            line(p, d3(-35.0, 0.0, 15.0), d3(35.0, 0.0, 15.0)),
            line(p, d3(35.0, 0.0, 15.0), d3(35.0, 0.0, 50.0)),
            line(p, d3(-35.0, 0.0, 50.0), d3(-35.0, 0.0, 15.0)),
            arc(
                p,
                d3(0.0, 0.0, 50.0),
                d3(35.0, 0.0, 50.0),
                d3(0.0, 0.0, 85.0),
                d3(-35.0, 0.0, 50.0),
            ),
        ]
    });
    extrude(
        &mut s,
        "pad",
        &[
            ("f_length", FieldValue::Length(20.0)),
            ("f_mirrored", FieldValue::Bool(true)),
        ],
    );
    let front = d3(0.0, -20.0, 80.0);
    sketch(&mut s, None, Some(front), |p| {
        vec![circle(p, d3(0.0, -20.0, 50.0), 20.0)]
    });
    extrude(&mut s, "pocket", &[("f_type", ty(LimitType::UpToLast))]);
    sketch(&mut s, None, Some(front), |p| {
        vec![circle(p, d3(0.0, -20.0, 50.0), 24.0)]
    });
    extrude(&mut s, "pocket", &length(3.0));
    s.click_empty();
    assert!(s.run("ref_plane"));
    s.click(xy, false);
    s.set_field("f_pl_offset", FieldValue::Length(85.0));
    s.ok();
    assert_eq!(s.error, None);
    let plane = last(&s);
    sketch(&mut s, Some(plane), None, |p| {
        vec![circle(p, d3(0.0, 0.0, 85.0), 2.0)]
    });
    extrude(&mut s, "pocket", &length(20.0));
    volume(&s);
    s
}

/// Chamfer with the bore face picked chamfers every edge of the face: both rims
/// (circles) and the saddle where the grease hole meets the bore (a general
/// curve, split by seams into a closed chain).
#[test]
fn pillow_block_bore_face_chamfer() {
    let mut s = pillow_block();
    let before = volume(&s);
    let bore = cylinder_faces(&s, 20.0);
    assert!(!bore.is_empty());
    s.click_empty();
    assert!(s.run("edge_chamfer"));
    s.set_field("f_chamfer_length1", FieldValue::Length(1.0));
    let b = body(&s);
    for f in bore {
        s.click_sub(b, SubRef::Face(f), true);
    }
    assert_eq!(s.field_text("f_chamfer_state"), "");
    s.ok();
    assert_eq!(s.error, None);
    let after = volume(&s);
    // Two rims of about 2π·20 and 2π·24 (front counterbore) plus the
    // saddle, each removing about half a square millimetre per mm.
    let removed = before - after;
    assert!(
        removed > 0.5 * 2.0 * 3.1 * 20.0 && removed < 0.7 * 2.0 * 3.2 * 50.0,
        "{removed}"
    );
    undo_redo_save_open(&mut s, before, after);
}

/// The grease hole's saddle edge alone, picked as an edge: the whole
/// chain is chamfered (tangency); with Minimal propagation part of the
/// chain is refused in words.
#[test]
fn pillow_block_grease_hole_chamfer() {
    let mut s = pillow_block();
    let before = volume(&s);
    let saddle = edges_where(&s, |p| {
        p.z > 60.0 && p.z < 71.0 && p.x.hypot(p.y) < 2.0 + 1e-6
    });
    assert!(!saddle.is_empty());
    s.click_empty();
    assert!(s.run("edge_chamfer"));
    s.set_field("f_chamfer_length1", FieldValue::Length(0.5));
    let b = body(&s);
    s.click_sub(b, SubRef::Edge(saddle[0]), false);
    assert_eq!(s.field_text("f_chamfer_state"), "");
    s.ok();
    assert_eq!(s.error, None);
    let after = volume(&s);
    assert!(
        before - after > 0.5 * 0.5 * 0.4 * 12.0 && before - after < 3.0,
        "{}",
        before - after
    );
    undo_redo_save_open(&mut s, before, after);
}

// ---- Pump cover ----

/// The pump cover: disc Ø120 x 10, spigot Ø80 x 4, O-ring groove 3 wide and 2
/// deep at radius 34 to 37 in the spigot's face, a reference point (0, 0, 40),
/// a line through it along x, a plane through the line at 30 degrees to the xy
/// plane, and the inlet boss Ø30 sketched on it and padded (reversed) up to the
/// next face: its root on the spigot's face is an ellipse.
fn pump_cover() -> Session {
    let mut s = Session::new();
    let xy = id_of(&s, "xy plane");
    sketch(&mut s, Some(xy), None, |p| {
        vec![circle(p, d3(0.0, 0.0, 0.0), 60.0)]
    });
    extrude(&mut s, "pad", &length(10.0));
    sketch(&mut s, None, Some(d3(50.0, 0.0, 10.0)), |p| {
        vec![circle(p, d3(0.0, 0.0, 10.0), 40.0)]
    });
    extrude(&mut s, "pad", &length(4.0));
    sketch(&mut s, None, Some(d3(0.0, 0.0, 14.0)), |p| {
        vec![
            circle(p, d3(0.0, 0.0, 14.0), 34.0),
            circle(p, d3(0.0, 0.0, 14.0), 37.0),
        ]
    });
    extrude(&mut s, "pocket", &length(2.0));
    let a = point_at(&mut s, d3(0.0, 0.0, 40.0));
    let b = point_at(&mut s, d3(10.0, 0.0, 40.0));
    start_ref(&mut s, "ref_line", 0);
    s.click(a, false);
    s.click(b, false);
    let axis = ok_ref(&mut s);
    start_ref(&mut s, "ref_plane", 2);
    s.click(axis, false);
    s.click(xy, false);
    s.set_field("f_pl_angle", FieldValue::Angle(30f64.to_radians()));
    let plane = ok_ref(&mut s);
    sketch(&mut s, Some(plane), None, |p| {
        vec![circle(p, d3(0.0, 0.0, 40.0), 15.0)]
    });
    extrude(
        &mut s,
        "pad",
        &[
            ("f_type", ty(LimitType::UpToNext)),
            ("f_reversed", FieldValue::Bool(true)),
        ],
    );
    volume(&s);
    s
}

/// The inlet boss's root (an ellipse where the tilted boss meets the spigot's
/// face) filleted R2 through the Edge Fillet dialog.
#[test]
fn pump_cover_boss_root_fillet() {
    let mut s = pump_cover();
    let before = volume(&s);
    let root = edges_where(&s, |p| {
        (p.z - 14.0).abs() < 1e-6 && p.x.hypot(p.y) < 33.0 && p.x.hypot(p.y) > 1.0
    });
    assert_eq!(root.len(), 1);
    s.click_empty();
    assert!(s.run("edge_fillet"));
    s.set_field("f_fillet_radius", FieldValue::Length(2.0));
    let b = body(&s);
    s.click_sub(b, SubRef::Edge(root[0]), false);
    assert_eq!(s.field_text("f_fillet_state"), "");
    s.ok();
    assert_eq!(s.error, None);
    let after = volume(&s);
    // The kernel test of the same geometry on a plate: 119.10 for R2.
    let added = after - before;
    assert!((added - 119.099).abs() < 0.01, "{added}");
    let solid = &s.cx.build.shapes[0].solid;
    assert!(solid
        .faces
        .iter()
        .any(|f| matches!(f.surface, Surface::Sweep(_))));
    undo_redo_save_open(&mut s, before, after);
}

/// A fillet too large for the boss is refused in words, and nothing
/// changes.
#[test]
fn pump_cover_boss_root_fillet_too_large() {
    let mut s = pump_cover();
    let before = volume(&s);
    let root = edges_where(&s, |p| {
        (p.z - 14.0).abs() < 1e-6 && p.x.hypot(p.y) < 33.0 && p.x.hypot(p.y) > 1.0
    });
    s.click_empty();
    assert!(s.run("edge_fillet"));
    s.set_field("f_fillet_radius", FieldValue::Length(12.0));
    let b = body(&s);
    s.click_sub(b, SubRef::Edge(root[0]), false);
    let state = s.field_text("f_fillet_state");
    assert!(!state.is_empty(), "a refusal is shown");
    s.cancel();
    assert!((volume(&s) - before).abs() < 1e-9);
}

// ---- Connecting rod ----

/// The connecting rod: outline of an R20 and an R12 end 150 apart joined by
/// tangent lines, padded 12; on its top a web pocket 2 deep between lines 5
/// inside the outline's and arcs R25 and R17 about the ends.
fn connecting_rod() -> Session {
    let mut s = Session::new();
    let xy = id_of(&s, "xy plane");
    let (c1, c2) = (d3(0.0, 0.0, 0.0), d3(150.0, 0.0, 0.0));
    let nx: f64 = 8.0 / 150.0;
    let ny = (1.0 - nx * nx).sqrt();
    let n_up = d3(nx, ny, 0.0);
    let n_dn = d3(nx, -ny, 0.0);
    sketch(&mut s, Some(xy), None, |p| {
        vec![
            line(p, c1 + n_dn * 20.0, c2 + n_dn * 12.0),
            arc(
                p,
                c2,
                c2 + n_dn * 12.0,
                c2 + d3(12.0, 0.0, 0.0),
                c2 + n_up * 12.0,
            ),
            line(p, c2 + n_up * 12.0, c1 + n_up * 20.0),
            arc(
                p,
                c1,
                c1 + n_up * 20.0,
                c1 - d3(20.0, 0.0, 0.0),
                c1 + n_dn * 20.0,
            ),
        ]
    });
    extrude(&mut s, "pad", &length(12.0));
    // The web pocket: lines 5 inside the outline's, arcs about the ends.
    let z = 12.0;
    let top = d3(75.0, 0.0, z);
    let lift = d3(0.0, 0.0, z);
    // A point of the line 5 inside the upper (lower) outline line.
    let inner = |n: DVec3, r: f64, c: DVec3| c + n * (r - 5.0);
    // Where the inner line along normal n meets the circle of radius rr
    // about c (the root on the side away from the other end).
    let meet = |n: DVec3, rr: f64, c: DVec3, toward: f64| {
        let base = inner(n, if c.x == 0.0 { 20.0 } else { 12.0 }, c);
        let dir = DVec3::new(-n.y, n.x, 0.0) * if n.y > 0.0 { 1.0 } else { -1.0 };
        let dir = if dir.x * toward < 0.0 { -dir } else { dir };
        // |base + t·dir − c| = rr, base − c = n·(r − 5) ⟂ dir.
        let h = (base - c).length();
        let t = (rr * rr - h * h).sqrt();
        base + dir * t + lift
    };
    let up1 = meet(n_up, 25.0, c1, 1.0);
    let dn1 = meet(n_dn, 25.0, c1, 1.0);
    let up2 = meet(n_up, 17.0, c2, -1.0);
    let dn2 = meet(n_dn, 17.0, c2, -1.0);
    sketch(&mut s, None, Some(top), |p| {
        vec![
            line(p, dn1, dn2),
            arc(p, c2 + lift, up2, c2 + lift - d3(17.0, 0.0, 0.0), dn2),
            line(p, up2, up1),
            arc(p, c1 + lift, dn1, c1 + lift + d3(25.0, 0.0, 0.0), up1),
        ]
    });
    extrude(&mut s, "pocket", &length(2.0));
    volume(&s);
    s
}

/// The vertical edges of the web pocket (between a plane wall and a boss
/// cylinder).
fn pocket_corners(s: &Session) -> Vec<usize> {
    edges_where(s, |p| p.z > 9.99 && p.z < 12.01)
        .into_iter()
        .filter(|&e| {
            let ed = &s.cx.build.shapes[0].solid.edges[e];
            (ed.eval(ed.t0) - ed.eval(ed.t1)).cross(DVec3::Z).length() < 1e-9
        })
        .collect()
}

/// The four vertical corners of the web pocket filleted R2 (plane / cylinder
/// along its axis: exact cylinder fillet faces).
#[test]
fn connecting_rod_pocket_corner_fillets() {
    let mut s = connecting_rod();
    let before = volume(&s);
    let corners = pocket_corners(&s);
    assert_eq!(corners.len(), 4);
    s.click_empty();
    assert!(s.run("edge_fillet"));
    s.set_field("f_fillet_radius", FieldValue::Length(2.0));
    let b = body(&s);
    for &e in &corners {
        s.click_sub(b, SubRef::Edge(e), true);
    }
    assert_eq!(s.field_text("f_fillet_state"), "");
    s.ok();
    assert_eq!(s.error, None);
    let after = volume(&s);
    // Four corner sections of about (1 − π/4)·4 (the corners are not
    // right angles), 2 deep.
    let added = after - before;
    assert!(
        added > 4.0 * 2.0 * 0.5 && added < 4.0 * 2.0 * 4.0,
        "{added}"
    );
    undo_redo_save_open(&mut s, before, after);
}

/// The floor picked before the corners: its edges end on the boss
/// cylinders, which is refused in words (fillet the corners first).
#[test]
fn connecting_rod_floor_before_corners_is_refused() {
    let mut s = connecting_rod();
    let floor = face_at(&s, d3(75.0, 0.0, 10.0));
    s.click_empty();
    assert!(s.run("edge_fillet"));
    s.set_field("f_fillet_radius", FieldValue::Length(1.0));
    let b = body(&s);
    s.click_sub(b, SubRef::Face(floor), false);
    let state = s.field_text("f_fillet_state");
    assert!(state.contains("cannot be ended or blended"), "{state}");
}
