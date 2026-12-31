// SPDX-License-Identifier: AGPL-3.0-or-later
//! Edge Fillet at concave corners (docs/design/fillet-corners.md): a housing
//! built step by step through the session like a user would, then filleted
//! with the Edge Fillet command.
//!
//! The volumes are hand calculations (the fillet section `r²(1 − π/4)`
//! along each edge, `r³(1 − π/6)` for each vertex blend) or a Simpson
//! integration where a fillet face is trimmed by a cylindrical boss. The
//! body is measured on a fine tessellation (512 segments per turn), whose
//! error is far below the tolerances used here.

use crate::command::FieldValue;
use crate::doc::FeatureId;
use crate::naming::{Role, SubRef};
use crate::session::Session;
use crate::sketch::SketchEntity;
use glam::DVec3;
use kangal_kernel::geom::Plane;
use kangal_kernel::tess::tessellate_with;
use std::f64::consts::PI;

fn last(s: &Session) -> FeatureId {
    s.cx.doc.state.features.last().unwrap().id
}

/// The body's feature (what the view shows).
fn body(s: &Session) -> FeatureId {
    s.cx.build.shapes[0].feature
}

/// The body's volume on a fine tessellation.
fn fine_volume(s: &Session) -> f64 {
    tessellate_with(&s.cx.build.shapes[0].solid, 512).volume()
}

fn assert_valid(s: &Session) {
    for shape in &s.cx.build.shapes {
        assert_eq!(kangal_kernel::check_solid(&shape.solid), Ok(()));
    }
}

/// `got` equals `expected` up to the fine tessellation's error, relative to
/// the material the step added or removed.
fn near(got: f64, expected: f64, changed: f64) {
    assert!(
        (got - expected).abs() <= 2e-4 * changed.abs() + 1e-3,
        "{got} vs {expected} (changed {changed})"
    );
}

/// A closed polygon through world points, in the sketch's plane.
fn poly(plane: &Plane, points: &[DVec3]) -> Vec<SketchEntity> {
    let p: Vec<_> = points.iter().map(|q| plane.project(*q)).collect();
    (0..p.len())
        .map(|i| SketchEntity::Line {
            a: p[i],
            b: p[(i + 1) % p.len()],
        })
        .collect()
}

/// The rectangle `[x0, x1] × [y0, y1]` at height `z`.
fn rect(plane: &Plane, x0: f64, y0: f64, x1: f64, y1: f64, z: f64) -> Vec<SketchEntity> {
    poly(
        plane,
        &[
            DVec3::new(x0, y0, z),
            DVec3::new(x1, y0, z),
            DVec3::new(x1, y1, z),
            DVec3::new(x0, y1, z),
        ],
    )
}

/// The planar face of the body facing up at height `z`.
fn face_up_at(s: &Session, z: f64) -> usize {
    let solid = &s.cx.build.shapes[0].solid;
    let found: Vec<usize> = (0..solid.faces.len())
        .filter(|&f| {
            solid.faces[f]
                .plane()
                .is_some_and(|p| p.normal().z > 1.0 - 1e-12 && (p.origin.z - z).abs() < 1e-9)
        })
        .collect();
    assert_eq!(found.len(), 1, "one face up at z = {z}");
    found[0]
}

/// The edge of the body from `a` to `b` (either way round).
fn edge_at(s: &Session, a: [f64; 3], b: [f64; 3]) -> usize {
    let solid = &s.cx.build.shapes[0].solid;
    let (a, b) = (DVec3::from(a), DVec3::from(b));
    (0..solid.edges.len())
        .find(|&e| {
            let ed = &solid.edges[e];
            let (p, q) = (solid.vertices[ed.start], solid.vertices[ed.end]);
            ((p - a).length() < 1e-6 && (q - b).length() < 1e-6)
                || ((p - b).length() < 1e-6 && (q - a).length() < 1e-6)
        })
        .unwrap_or_else(|| panic!("no edge {a} - {b}"))
}

/// Starts a sketch, lets `pick` choose its support, draws `curves` and
/// leaves the Sketcher; then `command` (Pad or Pocket) with `length`.
fn extrude(
    s: &mut Session,
    pick: impl FnOnce(&mut Session),
    curves: impl Fn(&Plane) -> Vec<SketchEntity>,
    command: &str,
    length: f64,
) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    pick(s);
    let id = s.cx.active_sketch.expect("the support was accepted");
    let plane = s.cx.sketch_plane(id).unwrap();
    for c in curves(&plane) {
        s.cx.doc.sketch_mut(id).unwrap().add(c);
    }
    assert!(s.run("exit_sketch"));
    assert!(s.run(command));
    s.set_field("f_length", FieldValue::Length(length));
    s.ok();
    assert_eq!(s.error, None, "{command} was refused");
    assert_eq!(s.active_id(), None);
    last(s)
}

fn on_xy(s: &mut Session) {
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
}

/// Clicks the body's face facing up at height `z`.
fn on_face_up_at(z: f64) -> impl FnOnce(&mut Session) {
    move |s: &mut Session| {
        let f = face_up_at(s, z);
        let b = body(s);
        s.click_sub(b, SubRef::Face(f), false);
    }
}

/// The inner corners of the housing's cavity.
const CAVITY: [[f64; 2]; 4] = [[5.0, 5.0], [55.0, 5.0], [55.0, 35.0], [5.0, 35.0]];

/// A housing: a 60 × 40 × 20 block (Pad.1) with a 50 × 30 cavity 15 deep
/// pocketed from its top (Pocket.1): walls and floor 5 thick, the floor at
/// z = 5, volume 48000 − 22500 = 25500.
fn housing() -> Session {
    let mut s = Session::new();
    extrude(
        &mut s,
        on_xy,
        |p| rect(p, 0.0, 0.0, 60.0, 40.0, 0.0),
        "pad",
        20.0,
    );
    extrude(
        &mut s,
        on_face_up_at(20.0),
        |p| rect(p, 5.0, 5.0, 55.0, 35.0, 20.0),
        "pocket",
        15.0,
    );
    assert_valid(&s);
    near(fine_volume(&s), 25500.0, 0.0);
    s
}

/// The section a fillet of radius `r` adds in a right-angled concave edge.
fn section(r: f64) -> f64 {
    r * r * (1.0 - PI / 4.0)
}

/// The part of the corner cell `[0, r]³` outside the ball: a vertex blend.
fn blend(r: f64) -> f64 {
    r * r * r * (1.0 - PI / 6.0)
}

/// The overlap of two perpendicular edge fillets at a mitre (fillet.md §6):
/// what a floor filleted alone adds less at each corner.
fn mitre(r: f64) -> f64 {
    r * r * r * (5.0 / 3.0 - PI / 2.0)
}

/// The material the eight inner edges of the cavity get at radius `r`: the
/// section along each edge, short of the vertex blends by `r` at the
/// corners, and the four blends.
fn cavity_added(r: f64) -> f64 {
    let floor = 2.0 * (50.0 - 2.0 * r) + 2.0 * (30.0 - 2.0 * r);
    let walls = 4.0 * (15.0 - r);
    section(r) * (floor + walls) + 4.0 * blend(r)
}

/// Opens Edge Fillet with radius `r`, picks the floor face (standing for
/// its four edges) when `floor`, and the four vertical cavity edges when
/// `walls`, then OK. Returns the new fillet.
fn fillet_cavity(s: &mut Session, r: f64, floor: bool, walls: bool) -> FeatureId {
    s.click_empty();
    assert!(s.run("edge_fillet"));
    s.set_field("f_fillet_radius", FieldValue::Length(r));
    let b = body(s);
    if floor {
        let f = face_up_at(s, 5.0);
        s.click_sub(b, SubRef::Face(f), false);
    }
    if walls {
        for [x, y] in CAVITY {
            // Found by the top end: the lower end moves when the floor was
            // filleted first.
            let solid = &s.cx.build.shapes[0].solid;
            let top = DVec3::new(x, y, 20.0);
            let e = (0..solid.edges.len())
                .find(|&e| {
                    let ed = &solid.edges[e];
                    let (p, q) = (solid.vertices[ed.start], solid.vertices[ed.end]);
                    (p - q).cross(DVec3::Z).length() < 1e-9
                        && ((p - top).length() < 1e-9 || (q - top).length() < 1e-9)
                })
                .expect("a vertical cavity edge");
            s.click_sub(b, SubRef::Edge(e), false);
        }
    }
    assert!(s.preview.is_some(), "{}", s.field_text("f_fillet_state"));
    s.ok();
    assert_eq!(s.error, None);
    assert_eq!(s.active_id(), None);
    let id = last(s);
    assert_eq!(s.cx.build.error(id), None);
    assert_valid(s);
    id
}

/// The faces of `feature` with `role` in the body.
fn count(s: &Session, feature: FeatureId, role: Role) -> usize {
    s.cx.build.shapes[0]
        .faces
        .iter()
        .filter(|f| f.feature == feature && f.role == role)
        .count()
}

/// Saves `s` and opens the text in a new session: the same body.
fn save_and_open(s: &Session) -> Session {
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    assert_eq!(t.cx.build.errors, vec![]);
    assert_valid(&t);
    assert_eq!(t.cx.build.shapes[0].faces, s.cx.build.shapes[0].faces);
    near(fine_volume(&t), fine_volume(s), 0.0);
    t
}

#[test]
fn the_floor_and_wall_edges_of_a_housing_at_once_with_undo_redo_save_and_open() {
    let mut s = housing();
    let r = 3.0;
    let id = fillet_cavity(&mut s, r, true, true);
    let added = cavity_added(r);
    near(fine_volume(&s), 25500.0 + added, added);
    // Eight fillet faces and a sphere blend in each floor corner.
    assert_eq!(count(&s, id, Role::Fillet), 8);
    assert_eq!(count(&s, id, Role::FilletCorner), 4);

    // One undo step, and redo.
    assert!(s.run("undo"));
    assert!(s.cx.doc.feature(id).is_none());
    near(fine_volume(&s), 25500.0, 0.0);
    assert!(s.run("redo"));
    near(fine_volume(&s), 25500.0 + added, added);

    save_and_open(&s);
}

#[test]
fn a_housing_step_by_step_floor_then_walls_then_rib_roots_at_a_boss() {
    let mut s = housing();
    let r = 3.0;

    // EdgeFillet.1: the floor, picked as a face. Its four edges meet in
    // mitres at the corners, where the vertical edges are still sharp.
    let floor = fillet_cavity(&mut s, r, true, false);
    let floor_added = section(r) * 2.0 * (50.0 + 30.0) - 4.0 * mitre(r);
    near(fine_volume(&s), 25500.0 + floor_added, floor_added);
    assert_eq!(count(&s, floor, Role::Fillet), 4);

    // EdgeFillet.2: the vertical edges now end on the floor fillet. They
    // run to the corner the floor fillet cut away and blend into it: the
    // same body as all eight edges at once.
    let walls = fillet_cavity(&mut s, r, false, true);
    let added = cavity_added(r);
    near(fine_volume(&s), 25500.0 + added, added);
    assert_eq!(count(&s, walls, Role::Fillet), 4);
    assert_eq!(count(&s, walls, Role::FilletCorner), 4);
    let v2 = fine_volume(&s);

    // A boss on the floor (radius 6 around (20, 20), up to z = 17) and a
    // rib from the boss to x = 40 (3 wide, up to z = 13).
    extrude(
        &mut s,
        on_face_up_at(5.0),
        |p| {
            vec![SketchEntity::Circle {
                center: p.project(DVec3::new(20.0, 20.0, 5.0)),
                radius: 6.0,
            }]
        },
        "pad",
        12.0,
    );
    extrude(
        &mut s,
        on_face_up_at(5.0),
        |p| rect(p, 20.0, 18.5, 40.0, 21.5, 5.0),
        "pad",
        8.0,
    );
    assert_valid(&s);
    let v3 = fine_volume(&s);
    // The boss, and the rib less its part inside the boss: for |u| ≤ 1.5
    // the boss reaches x = 20 + √(36 − u²), and ∫√(a² − u²) du is
    // (u√(a² − u²) + a² asin(u / a)) / 2.
    let inside = |u: f64| (u * (36.0 - u * u).sqrt() + 36.0 * (u / 6.0).asin()) / 2.0;
    let rib = 8.0 * (3.0 * 20.0 - (inside(1.5) - inside(-1.5)));
    let boss = PI * 36.0 * 12.0;
    assert!(
        (v3 - v2 - boss - rib).abs() < 1e-3 * boss,
        "{v3} vs {}",
        v2 + boss + rib
    );

    // EdgeFillet.3: both rib roots, radius 2. Each ends at the boss: the
    // fillet runs on into the boss and is trimmed by its cylinder.
    s.click_empty();
    assert!(s.run("edge_fillet"));
    let f = 2.0;
    s.set_field("f_fillet_radius", FieldValue::Length(f));
    let b = body(&s);
    let x0 = 20.0 + (36.0f64 - 1.5 * 1.5).sqrt();
    for y in [18.5, 21.5] {
        let e = edge_at(&s, [x0, y, 5.0], [40.0, y, 5.0]);
        s.click_sub(b, SubRef::Edge(e), false);
    }
    assert!(s.preview.is_some(), "{}", s.field_text("f_fillet_state"));
    s.ok();
    assert_eq!(s.error, None);
    let roots = last(&s);
    assert_eq!(s.cx.build.error(roots), None);
    assert_valid(&s);
    assert_eq!(count(&s, roots, Role::Fillet), 2);
    // At distance w from the rib wall the added section is
    // g(w) = f − √(f² − (f − w)²) high and runs from the boss,
    // x = 20 + √(36 − (1.5 + w)²), to the rib's end x = 40. Simpson's rule
    // with 4000 intervals.
    let g = |w: f64| f - (f * f - (f - w) * (f - w)).max(0.0).sqrt();
    let h = |w: f64| g(w) * (20.0 - (36.0 - (1.5 + w) * (1.5 + w)).sqrt());
    let n = 4000;
    let dw = f / n as f64;
    let mut sum = h(0.0) + h(f);
    for k in 1..n {
        sum += h(dw * k as f64) * if k % 2 == 1 { 4.0 } else { 2.0 };
    }
    let one = sum * dw / 3.0;
    near(fine_volume(&s), v3 + 2.0 * one, 2.0 * one);

    // Undo takes the rib fillet away, redo brings it back; the whole
    // housing saves and opens the same.
    assert!(s.run("undo"));
    assert!(s.cx.doc.feature(roots).is_none());
    near(fine_volume(&s), v3, 0.0);
    assert!(s.run("redo"));
    near(fine_volume(&s), v3 + 2.0 * one, 2.0 * one);
    save_and_open(&s);
}

#[test]
fn the_foot_of_a_block_boss_is_filleted_whole_or_half_or_one_edge() {
    // A 40 × 30 × 5 plate with a block boss [10, 30] × [10, 20] up to 15.
    let mut s = Session::new();
    extrude(
        &mut s,
        on_xy,
        |p| rect(p, 0.0, 0.0, 40.0, 30.0, 0.0),
        "pad",
        5.0,
    );
    extrude(
        &mut s,
        on_face_up_at(5.0),
        |p| rect(p, 10.0, 10.0, 30.0, 20.0, 5.0),
        "pad",
        10.0,
    );
    let v0 = fine_volume(&s);
    near(v0, 6000.0 + 2000.0, 0.0);
    let foot = [
        ([10.0, 10.0, 5.0], [30.0, 10.0, 5.0]),
        ([30.0, 10.0, 5.0], [30.0, 20.0, 5.0]),
        ([30.0, 20.0, 5.0], [10.0, 20.0, 5.0]),
        ([10.0, 20.0, 5.0], [10.0, 10.0, 5.0]),
    ];
    let features = s.cx.doc.state.features.len();
    s.click_empty();
    assert!(s.run("edge_fillet"));
    s.set_field("f_fillet_radius", FieldValue::Length(2.0));
    let b = body(&s);
    for (a, c) in &foot[..2] {
        let e = edge_at(&s, *a, *c);
        s.click_sub(b, SubRef::Edge(e), false);
    }
    // Half the foot turns around one of the boss's sharp vertical edges: the
    // two fillets meet there in a mitre. At the distance w from the walls
    // each is longer by w.
    s.ok();
    assert_eq!(s.error, None);
    assert_valid(&s);
    let mitre = 2.0 * 8.0 * (5.0 / 6.0 - PI / 4.0);
    let added = section(2.0) * 30.0 + mitre;
    near(fine_volume(&s), v0 + added, added);
    assert!(s.run("undo"));
    assert_eq!(s.cx.doc.state.features.len(), features);
    // All of it: the fillet runs around the whole foot.
    s.click_empty();
    assert!(s.run("edge_fillet"));
    s.set_field("f_fillet_radius", FieldValue::Length(2.0));
    for (a, c) in &foot {
        let e = edge_at(&s, *a, *c);
        s.click_sub(b, SubRef::Edge(e), false);
    }
    assert!(s.preview.is_some(), "{}", s.field_text("f_fillet_state"));
    s.ok();
    assert_eq!(s.error, None);
    assert_valid(&s);
    // At each corner the section turns a quarter about the vertical edge.
    let turned = PI / 2.0 * 8.0 * (0.5 - (PI / 4.0 - 1.0 / 3.0));
    let added = section(2.0) * 60.0 + 4.0 * turned;
    // Exact: the mesh cuts the swept foot into chords.
    let exact = crate::measure::solid_properties(&s.cx.build.shapes[0].solid)
        .expect("measurable")
        .volume;
    near(exact, v0 + added, added);
    save_and_open(&s);
    assert!(s.run("undo"));

    // One foot edge alone ends flush with the boss's side walls.
    s.click_empty();
    assert!(s.run("edge_fillet"));
    s.set_field("f_fillet_radius", FieldValue::Length(2.0));
    let e = edge_at(&s, foot[0].0, foot[0].1);
    s.click_sub(b, SubRef::Edge(e), false);
    s.ok();
    assert_eq!(s.error, None);
    assert_valid(&s);
    let added = section(2.0) * 20.0;
    near(fine_volume(&s), v0 + added, added);
}
