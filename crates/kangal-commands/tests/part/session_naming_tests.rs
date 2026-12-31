// SPDX-License-Identifier: AGPL-3.0-or-later
//! Topological naming (docs/design/naming.md), driven through the session like
//! a user on machine parts: pieces of split faces on the finned plate; faces
//! merged into coplanar ones on the pillow block; edges between the same faces
//! on the pump cover and the connecting rod; Deactivate listing what would
//! break; Assemble of coincident bodies on the clamp.

use crate::command::FieldValue;
use crate::doc::FeatureId;
use crate::naming::{FaceName, Meet, Role, SubName, SubRef};
use crate::session::Session;
use crate::sketch::SketchEntity;
use glam::{DVec2, DVec3};
use kangal_kernel::geom::Plane;
use std::f64::consts::{PI, TAU};

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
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

/// A closed polygon sketched on the xy plane.
fn sketch_xy(s: &mut Session, polygon: &[DVec2]) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    let xy = id_of(s, "xy plane");
    s.click(xy, false);
    let id = s.cx.active_sketch.expect("the plane was accepted");
    let sk = s.cx.doc.sketch_mut(id).unwrap();
    for i in 0..polygon.len() {
        sk.add(SketchEntity::Line {
            a: polygon[i],
            b: polygon[(i + 1) % polygon.len()],
        });
    }
    assert!(s.run("exit_sketch"));
    id
}

fn extrude(s: &mut Session, command: &str, length: f64) -> FeatureId {
    assert!(s.run(command));
    s.set_field("f_length", FieldValue::Length(length));
    s.ok();
    assert_eq!(s.error, None, "{command} was refused");
    last(s)
}

fn int(value: i64) -> FieldValue {
    FieldValue::Integer {
        value,
        min: 1,
        max: 1000,
    }
}

fn volume(s: &Session) -> f64 {
    let shape = &s.cx.build.shapes[0];
    assert_eq!(kangal_kernel::check_solid(&shape.solid), Ok(()));
    crate::measure::solid_properties(&shape.solid)
        .expect("measurable")
        .volume
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 * b.abs().max(1.0)
}

/// The face of the (first) body that holds `p` on its surface and in its
/// bounds.
fn face_at(s: &Session, p: DVec3) -> usize {
    face_of(s, s.cx.build.shapes[0].feature, p)
}

/// The body new features go into.
fn work_body(s: &Session) -> FeatureId {
    s.cx.doc
        .in_work_body()
        .unwrap_or(s.cx.build.shapes[0].feature)
}

/// The face of `body` that holds `p` on its surface and in its bounds.
fn face_of(s: &Session, body: FeatureId, p: DVec3) -> usize {
    use kangal_kernel::measure::{closest, Target};
    let shape =
        s.cx.build
            .shapes
            .iter()
            .find(|sh| sh.feature == body)
            .expect("the body has a shape");
    (0..shape.solid.faces.len())
        .find(|&face| {
            let solid = &shape.solid;
            closest(&Target::Point(p), &Target::Face { solid, face })
                .is_some_and(|c| c.distance < 1e-6)
        })
        .unwrap_or_else(|| panic!("no face at {p}"))
}

/// The straight edge of the body from `a` to `b` (either way).
fn edge_at(s: &Session, a: DVec3, b: DVec3) -> SubRef {
    let solid = &s.cx.build.shapes[0].solid;
    let e = solid
        .edges
        .iter()
        .position(|e| {
            let (p, q) = (e.eval(e.t0), e.eval(e.t1));
            (p.abs_diff_eq(a, 1e-9) && q.abs_diff_eq(b, 1e-9))
                || (p.abs_diff_eq(b, 1e-9) && q.abs_diff_eq(a, 1e-9))
        })
        .unwrap_or_else(|| panic!("no edge {a} {b}"));
    SubRef::Edge(e)
}

/// The face the sketch's support resolves to now (as the update does it).
fn support_face(s: &Session, sketch: FeatureId) -> usize {
    let sk = s.cx.doc.sketch(sketch).unwrap();
    let crate::sketch::Support::Face(name) = sk.support else {
        panic!("a sketch on a face")
    };
    let shape = &s.cx.build.shapes[0];
    let near = crate::build::sketch_near(&s.cx.doc, &s.cx.build, sk);
    match crate::body::resolve_named(&shape.named(), &SubName::Face(name), Some(&near)) {
        Ok(SubRef::Face(f)) => f,
        other => panic!("the support does not resolve: {other:?}"),
    }
}

const PLATE: f64 = 100.0 * 80.0 * 6.0;
const FIN: f64 = 2.0 * 80.0 * 30.0;
/// The hole sketched between the last fin and the plate's +x end.
const AT: DVec3 = DVec3::new(47.5, 0.0, 6.0);
const HOLE: f64 = PI * 1.0 * 3.0;

struct Fins {
    s: Session,
    plate: FeatureId,
    fin: FeatureId,
    pattern: FeatureId,
    sketch: FeatureId,
    pocket: FeatureId,
}

/// A plate 100 x 80 x 6, a fin 2 x 80 x 30 at x = -45, a rectangular pattern of
/// 12 fins 8 apart along x, then a sketch on the piece of the plate's top
/// beyond the last fin (piece 12) with a circle and the projected edge of the
/// plate's +x end, pocketed 3 deep.
fn fins() -> Fins {
    let mut s = Session::new();
    sketch_xy(
        &mut s,
        &[
            v(-50.0, -40.0),
            v(50.0, -40.0),
            v(50.0, 40.0),
            v(-50.0, 40.0),
        ],
    );
    let plate = extrude(&mut s, "pad", 6.0);
    sketch_xy(
        &mut s,
        &[
            v(-45.0, -40.0),
            v(-43.0, -40.0),
            v(-43.0, 40.0),
            v(-45.0, 40.0),
        ],
    );
    let fin = extrude(&mut s, "pad", 36.0);
    s.click_empty();
    s.click(fin, false);
    assert!(s.run("rect_pattern"));
    let yz = id_of(&s, "yz plane");
    s.click(yz, false);
    s.set_field("f_pat_instances1", int(12));
    s.set_field("f_pat_spacing1", FieldValue::Length(8.0));
    s.ok();
    assert_eq!(s.error, None);
    let pattern = last(&s);
    assert!(close(volume(&s), PLATE + 12.0 * FIN));
    // The top is split in 13 pieces; the one beyond the last fin is 12.
    let top = face_at(&s, AT);
    let shape = &s.cx.build.shapes[0];
    assert_eq!(
        shape.faces[top],
        FaceName::new(plate, Role::EndCap, shape.faces[top].element, 12)
    );
    s.click_empty();
    assert!(s.run("sketch"));
    s.click_sub(plate, SubRef::Face(top), false);
    let sketch = s.cx.active_sketch.expect("the face was accepted");
    let plane = s.cx.sketch_plane(sketch).unwrap();
    s.cx.doc
        .sketch_mut(sketch)
        .unwrap()
        .add(SketchEntity::Circle {
            center: plane.project(AT),
            radius: 1.0,
        });
    // The plate's +x top edge, projected (what a point on the boundary adds by
    // itself).
    assert!(s.run("project_3d"));
    let edge = edge_at(
        &s,
        DVec3::new(50.0, -40.0, 6.0),
        DVec3::new(50.0, 40.0, 6.0),
    );
    s.click_sub(plate, edge, false);
    s.ok();
    assert_eq!(s.error, None);
    assert!(s.run("exit_sketch"));
    let pocket = extrude(&mut s, "pocket", 3.0);
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    assert!(close(volume(&s), PLATE + 12.0 * FIN - HOLE));
    Fins {
        s,
        plate,
        fin,
        pattern,
        sketch,
        pocket,
    }
}

/// The sketch and the pocket update, the sketch on the piece that holds
/// the hole, its projected edge not lost.
fn sketch_holds(f: &Fins) {
    let s = &f.s;
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
    assert!(s.cx.build.broken_links.is_empty());
    let face = support_face(s, f.sketch);
    assert_eq!(s.cx.build.shapes[0].faces[face].feature, f.plate);
    assert_eq!(face, face_at(s, CORNER), "the piece beyond the last fin");
    assert!(s.cx.build.error(f.pocket).is_none());
}

/// A point of the top near the plate's +x end.
const CORNER: DVec3 = DVec3::new(49.5, 39.5, 6.0);

#[test]
fn a_sketch_on_a_piece_of_the_finned_plate_survives_deactivating_the_pattern() {
    let mut f = fins();
    sketch_holds(&f);
    f.s.click_empty();
    f.s.click(f.pattern, false);
    assert!(f.s.run("deactivate"));
    if f.s.active_id().is_some() {
        f.s.ok();
    }
    assert!(f.s.cx.doc.feature(f.pattern).unwrap().deactivated);
    assert!(!f.s.cx.doc.feature(f.sketch).unwrap().deactivated);
    // The top is in two pieces now (one fin): the sketch is on the second.
    assert!(f.s.cx.build.errors.is_empty(), "{:?}", f.s.cx.build.errors);
    assert!(close(volume(&f.s), PLATE + FIN - HOLE));
    sketch_holds(&f);
    let face = support_face(&f.s, f.sketch);
    assert_eq!(f.s.cx.build.shapes[0].faces[face].piece, 1);
    // Without the fin either, the top is whole again.
    f.s.click_empty();
    f.s.click(f.fin, false);
    assert!(f.s.run("deactivate"));
    if f.s.active_id().is_some() {
        f.s.ok();
    }
    assert!(f.s.cx.doc.feature(f.fin).unwrap().deactivated);
    assert!(f.s.cx.build.errors.is_empty(), "{:?}", f.s.cx.build.errors);
    assert!(close(volume(&f.s), PLATE - HOLE));
    sketch_holds(&f);
    let face = support_face(&f.s, f.sketch);
    assert_eq!(f.s.cx.build.shapes[0].faces[face].piece, 0);
    // Back: the same piece as before.
    assert!(f.s.run("undo"));
    assert!(f.s.run("undo"));
    sketch_holds(&f);
}

#[test]
fn a_sketch_on_a_piece_of_the_finned_plate_stays_where_it_was_when_the_fins_change() {
    let mut f = fins();
    f.s.activate(f.pattern);
    f.s.set_field("f_pat_instances1", int(16));
    f.s.set_field("f_pat_spacing1", FieldValue::Length(5.5));
    f.s.ok();
    assert_eq!(f.s.error, None);
    assert!(close(volume(&f.s), PLATE + 16.0 * FIN - HOLE));
    // The piece beyond the last fin is number 16 now; the sketch is on it,
    // not on piece 12 (between fins 12 and 13).
    sketch_holds(&f);
    let face = support_face(&f.s, f.sketch);
    assert_eq!(f.s.cx.build.shapes[0].faces[face].piece, 16);
    // Saved and opened: the same.
    let text = f.s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    let g = Fins { s: t, ..f };
    sketch_holds(&g);
    // Fewer fins than the piece number: 8, still beyond the last.
    let mut f = g;
    f.s.activate(f.pattern);
    f.s.set_field("f_pat_instances1", int(8));
    f.s.ok();
    assert_eq!(f.s.error, None);
    sketch_holds(&f);
    assert_eq!(
        f.s.cx.build.shapes[0].faces[support_face(&f.s, f.sketch)].piece,
        8
    );
}

// ---- Merged faces, edges between the same faces ----

/// Starts a sketch on the plane feature `plane` or, with `at`, on the face
/// of the first shape that holds `at`; adds the curves `make` gives in the
/// sketch's plane and leaves the sketch. Returns the sketch.
fn sketch_on(
    s: &mut Session,
    plane: Option<&str>,
    at: Option<DVec3>,
    make: impl FnOnce(&Plane) -> Vec<SketchEntity>,
) -> FeatureId {
    s.click_empty();
    assert!(s.run("sketch"));
    match (plane, at) {
        (Some(name), _) => {
            let id = id_of(s, name);
            s.click(id, false);
        }
        (None, Some(p)) => {
            let body = work_body(s);
            let face = face_of(s, body, p);
            s.click_sub(body, SubRef::Face(face), false);
        }
        _ => panic!("a plane or a face"),
    }
    let sketch = s.cx.active_sketch.expect("the support was accepted");
    let plane = s.cx.sketch_plane(sketch).unwrap();
    let curves = make(&plane);
    let sk = s.cx.doc.sketch_mut(sketch).unwrap();
    for c in curves {
        sk.add(c);
    }
    assert!(s.run("exit_sketch"));
    sketch
}

/// The arc from `a` through `mid` to `b` about `c` (3D points in `plane`),
/// running counter-clockwise in the sketch as sketch arcs do.
fn arc3(plane: &Plane, c: DVec3, a: DVec3, mid: DVec3, b: DVec3) -> SketchEntity {
    let (c, a, mid, b) = (
        plane.project(c),
        plane.project(a),
        plane.project(mid),
        plane.project(b),
    );
    let angle = |p: DVec2| (p - c).y.atan2((p - c).x);
    let through = (angle(mid) - angle(a)).rem_euclid(TAU) < (angle(b) - angle(a)).rem_euclid(TAU);
    let (start, end) = if through { (a, b) } else { (b, a) };
    SketchEntity::Arc {
        center: c,
        start,
        end,
    }
}

fn line3(plane: &Plane, a: DVec3, b: DVec3) -> SketchEntity {
    SketchEntity::Line {
        a: plane.project(a),
        b: plane.project(b),
    }
}

fn circle3(plane: &Plane, c: DVec3, radius: f64) -> SketchEntity {
    SketchEntity::Circle {
        center: plane.project(c),
        radius,
    }
}

fn d3(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

/// Every face, edge and vertex of every shape is found again by its name:
/// names tell every element apart.
fn names_round_trip(s: &Session) {
    for shape in &s.cx.build.shapes {
        let solid = &shape.solid;
        let subs = (0..solid.faces.len())
            .map(SubRef::Face)
            .chain((0..solid.edges.len()).map(SubRef::Edge))
            .chain((0..solid.vertices.len()).map(SubRef::Vertex));
        for sub in subs {
            let name = shape.name_of(sub);
            assert_eq!(shape.resolve(&name), Ok(sub), "{name:?}");
        }
    }
}

fn no_errors(s: &Session) {
    assert!(s.cx.build.errors.is_empty(), "{:?}", s.cx.build.errors);
}

fn set_length(s: &mut Session, feature: FeatureId, length: f64) {
    s.activate(feature);
    s.set_field("f_length", FieldValue::Length(length));
    s.ok();
    assert_eq!(s.error, None);
}

/// Saved and opened again.
fn reopened(s: &Session) -> Session {
    let text = s.document_text();
    let mut t = Session::new();
    assert!(t.opened(&text, None));
    t
}

/// The edges of the first shape whose points all pass `on`.
fn edges_where(s: &Session, on: impl Fn(DVec3) -> bool) -> Vec<usize> {
    let solid = &s.cx.build.shapes[0].solid;
    (0..solid.edges.len())
        .filter(|&e| {
            let edge = &solid.edges[e];
            (0..=8).all(|k| on(edge.eval(edge.t0 + (edge.t1 - edge.t0) * f64::from(k) / 8.0)))
        })
        .collect()
}

/// On the circle of radius `r` about `c` in the plane y = `c.y`.
fn on_circle_y(p: DVec3, c: DVec3, r: f64) -> bool {
    (p.y - c.y).abs() < 1e-6 && ((p - c).length() - r).abs() < 1e-6
}

/// On the circle of radius `r` about `c` in the plane z = `c.z`.
fn on_circle_z(p: DVec3, c: DVec3, r: f64) -> bool {
    (p.z - c.z).abs() < 1e-6 && ((p - c).length() - r).abs() < 1e-6
}

struct Pillow {
    s: Session,
    housing: FeatureId,
    bore_sketch: FeatureId,
    counterbore_sketch: FeatureId,
}

/// The pillow block with a housing of half-width `l` (a mirrored Pad of
/// length `l`): base 140 x 50 x 15, housing outline 70 wide from z 15 to
/// 50 with an R35 top, bore Ø40 through, counterbore Ø48 x 3 and a 1 mm
/// chamfer on the bore's front rim.
fn pillow_volume(l: f64) -> f64 {
    let base = 140.0 * 50.0 * 15.0;
    let outline = 70.0 * 35.0 + PI * 35.0 * 35.0 / 2.0;
    let bore = PI * 20.0 * 20.0;
    let counterbore = PI * (24.0 * 24.0 - 20.0 * 20.0) * 3.0;
    let chamfer = PI * (20.0 + 1.0 / 3.0);
    base + (outline - bore) * 2.0 * l - counterbore - chamfer
}

/// The pillow block: base, housing Pad 20 mirrored on the zx plane, bore and
/// counterbore sketched on the housing's front face (y = -20) and pocketed, a
/// chamfer on the bore's front rim.
fn pillow_block() -> Pillow {
    let mut s = Session::new();
    sketch_xy(
        &mut s,
        &[
            v(-70.0, -25.0),
            v(70.0, -25.0),
            v(70.0, 25.0),
            v(-70.0, 25.0),
        ],
    );
    extrude(&mut s, "pad", 15.0);
    sketch_on(&mut s, Some("zx plane"), None, |p| {
        vec![
            line3(p, d3(-35.0, 0.0, 15.0), d3(35.0, 0.0, 15.0)),
            line3(p, d3(35.0, 0.0, 15.0), d3(35.0, 0.0, 50.0)),
            arc3(
                p,
                d3(0.0, 0.0, 50.0),
                d3(35.0, 0.0, 50.0),
                d3(0.0, 0.0, 85.0),
                d3(-35.0, 0.0, 50.0),
            ),
            line3(p, d3(-35.0, 0.0, 50.0), d3(-35.0, 0.0, 15.0)),
        ]
    });
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(20.0));
    s.set_field("f_mirrored", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    let housing = last(&s);
    // The front face of the housing, by a point of it.
    let front = d3(0.0, -20.0, 80.0);
    let bore_sketch = sketch_on(&mut s, None, Some(front), |p| {
        vec![circle3(p, d3(0.0, -20.0, 50.0), 20.0)]
    });
    extrude(&mut s, "pocket", 100.0);
    let counterbore_sketch = sketch_on(&mut s, None, Some(front), |p| {
        vec![circle3(p, d3(0.0, -20.0, 50.0), 24.0)]
    });
    extrude(&mut s, "pocket", 3.0);
    // The chamfer on the bore's rim at the counterbore floor.
    s.click_empty();
    assert!(s.run("edge_chamfer"));
    let rim = edges_where(&s, |p| on_circle_y(p, d3(0.0, -17.0, 50.0), 20.0));
    let body = s.cx.build.shapes[0].feature;
    for &e in &rim {
        s.click_sub(body, SubRef::Edge(e), true);
    }
    s.set_field("f_chamfer_length1", FieldValue::Length(1.0));
    s.ok();
    assert_eq!(s.error, None);
    let p = Pillow {
        s,
        housing,
        bore_sketch,
        counterbore_sketch,
    };
    pillow_holds(&p, 20.0);
    p
}

/// Everything updates, the sketches on the housing's front face with it,
/// and the volume is that of half-width `l`.
fn pillow_holds(p: &Pillow, l: f64) {
    no_errors(&p.s);
    assert!(
        close(volume(&p.s), pillow_volume(l)),
        "{} {}",
        volume(&p.s),
        pillow_volume(l)
    );
    for sketch in [p.bore_sketch, p.counterbore_sketch] {
        let plane = p.s.cx.sketch_plane(sketch).unwrap();
        assert!((plane.origin.y + l).abs() < 1e-9, "on the front face");
    }
    names_round_trip(&p.s);
}

#[test]
fn sketches_on_a_face_that_merged_with_a_coplanar_face_keep_their_support() {
    let mut p = pillow_block();
    // 25: the housing's front face lies in the plane of the base's front face
    // and merges with it.
    set_length(&mut p.s, p.housing, 25.0);
    pillow_holds(&p, 25.0);
    assert_eq!(
        face_at(&p.s, d3(0.0, -25.0, 80.0)),
        face_at(&p.s, d3(60.0, -25.0, 5.0)),
        "one face"
    );
    let mut q = Pillow {
        s: reopened(&p.s),
        ..p
    };
    pillow_holds(&q, 25.0);
    set_length(&mut q.s, q.housing, 20.0);
    pillow_holds(&q, 20.0);
    assert!(q.s.run("undo"));
    pillow_holds(&q, 25.0);
    assert!(q.s.run("redo"));
    pillow_holds(&q, 20.0);
    assert!(q.s.run("undo"));
    let r = Pillow {
        s: reopened(&q.s),
        ..q
    };
    pillow_holds(&r, 25.0);
}

/// The pump cover: disc Ø120 x 10, boss Ø40 x 15 on it, and a slot 60 x 8 x 4
/// pocketed across the disc's top under the boss. The boss's root circle is cut
/// by the slot into two arcs on the disc's top, both between that face and the
/// boss's side.
fn pump_cover() -> (Session, FeatureId) {
    let mut s = Session::new();
    sketch_on(&mut s, Some("xy plane"), None, |p| {
        vec![circle3(p, d3(0.0, 0.0, 0.0), 60.0)]
    });
    extrude(&mut s, "pad", 10.0);
    sketch_on(&mut s, None, Some(d3(50.0, 0.0, 10.0)), |p| {
        vec![circle3(p, d3(0.0, 0.0, 10.0), 20.0)]
    });
    let boss = extrude(&mut s, "pad", 15.0);
    sketch_on(&mut s, None, Some(d3(50.0, 0.0, 10.0)), |p| {
        let c = [
            d3(-30.0, -4.0, 10.0),
            d3(30.0, -4.0, 10.0),
            d3(30.0, 4.0, 10.0),
            d3(-30.0, 4.0, 10.0),
        ];
        (0..4).map(|i| line3(p, c[i], c[(i + 1) % 4])).collect()
    });
    extrude(&mut s, "pocket", 4.0);
    no_errors(&s);
    let disc = PI * 60.0 * 60.0 * 10.0;
    let expected = disc + PI * 20.0 * 20.0 * 15.0 - 60.0 * 8.0 * 4.0;
    assert!(close(volume(&s), expected), "{}", volume(&s));
    (s, boss)
}

/// The edges of the boss's foot circle (z = 10, R20): the root arcs
/// between the disc's top and the boss's side (|y| > 4), or (`over_slot`)
/// the arcs over the slot, between the boss's exposed bottom and its side
/// (|y| < 4; the one at x > 0 is also cut at the side's seam). Either kind
/// lies between the same two faces.
fn foot_arcs(s: &Session, over_slot: bool) -> Vec<usize> {
    edges_where(s, |p| {
        on_circle_z(p, d3(0.0, 0.0, 10.0), 20.0)
            && if over_slot {
                p.y.abs() <= 4.0 + 1e-6
            } else {
                p.y.abs() >= 4.0 - 1e-6
            }
    })
}

#[test]
fn two_arcs_between_the_same_faces_get_their_own_names() {
    let (s, _) = pump_cover();
    for (over_slot, count) in [(false, 2), (true, 3)] {
        let arcs = foot_arcs(&s, over_slot);
        assert_eq!(arcs.len(), count, "over the slot: {over_slot}");
        let shape = &s.cx.build.shapes[0];
        let meets: Vec<Meet> = arcs
            .iter()
            .map(|&e| match shape.edge_name(e) {
                SubName::Edge(m) => m,
                other => panic!("{other:?}"),
            })
            .collect();
        let mut ks: Vec<u32> = meets.iter().map(|m| m.k).collect();
        ks.sort();
        assert_eq!(ks, (1..=count as u32).collect::<Vec<_>>());
        assert!(meets.iter().all(|m| m.faces == meets[0].faces));
        // A name without its number is ambiguous.
        assert_eq!(
            shape.resolve(&SubName::Edge(Meet::new(meets[0].faces.clone()))),
            Err("err_ref_ambiguous")
        );
    }
    names_round_trip(&s);
    names_round_trip(&reopened(&s));
}

/// The pump cover with two indexing notches 4 deep in the flange's rim, at
/// x > 0 and x < 0, their walls radial (10 degrees apart). The rim circle
/// (z = 10, R60) is cut in two arcs, both between the disc's top and its
/// side.
fn notched_pump_cover() -> (Session, FeatureId) {
    let (mut s, boss) = pump_cover();
    let delta = 5f64.to_radians();
    let at = |r: f64, a: f64| d3(r * a.cos(), r * a.sin(), 10.0);
    sketch_on(&mut s, None, Some(d3(40.0, 30.0, 10.0)), |p| {
        let mut out = Vec::new();
        for a in [0.0, PI] {
            let q = [
                at(50.0, a - delta),
                at(70.0, a - delta),
                at(70.0, a + delta),
                at(50.0, a + delta),
            ];
            out.extend((0..4).map(|i| line3(p, q[i], q[(i + 1) % 4])));
        }
        out
    });
    extrude(&mut s, "pocket", 4.0);
    no_errors(&s);
    (s, boss)
}

/// The arcs of the notched rim on the side y > 0 (`upper`) or y < 0.
fn rim_arcs(s: &Session, upper: bool) -> Vec<usize> {
    edges_where(s, |p| {
        on_circle_z(p, d3(0.0, 0.0, 10.0), 60.0) && (p.y >= 0.0) == upper
    })
}

/// A dress-up `command` with `field` = `value` on the rim arc on side
/// `upper`, picked by its edge, or by its edge with the point of the click
/// (`with_point`). Returns the change of volume.
fn dress_rim_arc(command: &str, field: &str, value: f64, upper: bool, with_point: bool) -> f64 {
    let (mut s, boss) = notched_pump_cover();
    let before = volume(&s);
    let arcs = rim_arcs(&s, upper);
    assert_eq!(arcs.len(), 1, "{arcs:?}");
    let edge = arcs[0];
    let (SubName::Edge(a), SubName::Edge(b)) = (
        s.cx.build.shapes[0].edge_name(edge),
        s.cx.build.shapes[0].edge_name(rim_arcs(&s, !upper)[0]),
    ) else {
        panic!("edge names")
    };
    assert_eq!(a.faces, b.faces, "between the same faces");
    assert_ne!(a.k, b.k);
    let at = {
        let e = &s.cx.build.shapes[0].solid.edges[edge];
        e.eval(0.5 * (e.t0 + e.t1))
    };
    s.click_empty();
    assert!(s.run(command));
    let body = s.cx.build.shapes[0].feature;
    if with_point {
        s.click_sub_at(body, SubRef::Edge(edge), at, false);
    } else {
        s.click_sub(body, SubRef::Edge(edge), false);
    }
    s.set_field(field, FieldValue::Length(value));
    s.ok();
    assert_eq!(s.error, None, "{command}");
    no_errors(&s);
    let dressed = last(&s);
    let change = volume(&s) - before;
    // Only the picked arc was dressed: its twin is still there.
    let twin_stays = |s: &Session| assert_eq!(rim_arcs(s, !upper).len(), 1);
    twin_stays(&s);
    assert!(rim_arcs(&s, upper).is_empty(), "the picked arc is dressed");
    names_round_trip(&s);
    // Undo, redo, save and open: the same.
    assert!(s.run("undo"));
    assert!(close(volume(&s), before));
    assert!(s.run("redo"));
    no_errors(&s);
    assert!(close(volume(&s) - before, change));
    let mut t = reopened(&s);
    no_errors(&t);
    assert!(close(volume(&t) - before, change));
    twin_stays(&t);
    // A taller boss, then the dress-up redefined and confirmed: it stays on
    // its arc.
    set_length(&mut t, boss, 20.0);
    no_errors(&t);
    t.activate(dressed);
    t.ok();
    assert_eq!(t.error, None);
    no_errors(&t);
    twin_stays(&t);
    assert!(close(volume(&t) - before - PI * 20.0 * 20.0 * 5.0, change));
    change
}

#[test]
fn a_fillet_and_a_chamfer_take_one_of_two_arcs_between_the_same_faces() {
    for (command, field, value) in [
        ("edge_chamfer", "f_chamfer_length1", 1.0),
        ("edge_fillet", "f_fillet_radius", 1.0),
    ] {
        let upper = dress_rim_arc(command, field, value, true, false);
        let lower = dress_rim_arc(command, field, value, false, true);
        assert!(upper < -1e-3, "{command} removed material: {upper}");
        // The part is symmetric about y = 0: either arc gives the same.
        assert!(close(upper, lower), "{command}: {upper} {lower}");
    }
}

/// The connecting rod's big end: an outline of an R20 and an R12 end 100 apart
/// joined by tangent lines, padded 6 both ways; a boss Ø40 x 4 on its top over
/// the R20 end, and its Mirror about the xy plane. The boss's side merges with
/// the outline's R20 end.
fn connecting_rod() -> (Session, FeatureId) {
    let mut s = Session::new();
    let (r1, r2, d) = (20.0, 12.0, 100.0);
    let phi = f64::acos((r1 - r2) / d);
    let (c, s_) = (phi.cos(), phi.sin());
    sketch_on(&mut s, Some("xy plane"), None, |p| {
        let t1a = d3(r1 * c, r1 * s_, 0.0);
        let t1b = d3(r1 * c, -r1 * s_, 0.0);
        let t2a = d3(d + r2 * c, r2 * s_, 0.0);
        let t2b = d3(d + r2 * c, -r2 * s_, 0.0);
        vec![
            arc3(p, d3(0.0, 0.0, 0.0), t1a, d3(-r1, 0.0, 0.0), t1b),
            line3(p, t1b, t2b),
            arc3(p, d3(d, 0.0, 0.0), t2b, d3(d + r2, 0.0, 0.0), t2a),
            line3(p, t2a, t1a),
        ]
    });
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(6.0));
    s.set_field("f_mirrored", FieldValue::Bool(true));
    s.ok();
    assert_eq!(s.error, None);
    sketch_on(&mut s, None, Some(d3(50.0, 0.0, 6.0)), |p| {
        vec![circle3(p, d3(0.0, 0.0, 6.0), r1)]
    });
    let boss = extrude(&mut s, "pad", 4.0);
    s.click_empty();
    s.click(boss, false);
    assert!(s.run("part_mirror"));
    let xy = id_of(&s, "xy plane");
    s.click(xy, false);
    s.ok();
    assert_eq!(s.error, None);
    no_errors(&s);
    let l = (d * d - (r1 - r2) * (r1 - r2)).sqrt();
    let area = r1 * r1 * (PI - phi) + r2 * r2 * phi + (r1 + r2) * l;
    let expected = area * 12.0 + 2.0 * PI * r1 * r1 * 4.0;
    assert!(close(volume(&s), expected), "{} {expected}", volume(&s));
    (s, boss)
}

#[test]
fn the_boss_circle_of_a_pad_and_of_its_mirror_have_names_of_their_own() {
    let (s, boss) = connecting_rod();
    // The foot of the boss (z = 6) and of its mirror (z = -6): where the boss
    // stands on the outline's face, its circle is cut at the seam of the side
    // it shares with the outline's end, in two edges between the same two
    // faces.
    let foot = |s: &Session, z: f64| edges_where(s, |p| on_circle_z(p, d3(0.0, 0.0, z), 20.0));
    let distinct = |s: &Session| {
        for z in [6.0, -6.0] {
            let edges = foot(s, z);
            assert_eq!(edges.len(), 2, "z = {z}: {edges:?}");
            let shape = &s.cx.build.shapes[0];
            let (a, b) = (shape.edge_name(edges[0]), shape.edge_name(edges[1]));
            let (SubName::Edge(ma), SubName::Edge(mb)) = (&a, &b) else {
                panic!("edge names")
            };
            assert_eq!(ma.faces, mb.faces);
            assert_ne!(ma.k, mb.k);
            assert_eq!(shape.resolve(&a), Ok(SubRef::Edge(edges[0])));
            assert_eq!(shape.resolve(&b), Ok(SubRef::Edge(edges[1])));
        }
    };
    distinct(&s);
    names_round_trip(&s);
    // A 1 mm chamfer on the top rims of both bosses (z = ±10), picked one
    // by one.
    let before = volume(&s);
    let ring = PI * (20.0 - 1.0 / 3.0);
    let mut s = s;
    s.click_empty();
    assert!(s.run("edge_chamfer"));
    let body = s.cx.build.shapes[0].feature;
    for e in foot(&s, 10.0).into_iter().chain(foot(&s, -10.0)) {
        s.click_sub(body, SubRef::Edge(e), true);
    }
    s.set_field("f_chamfer_length1", FieldValue::Length(1.0));
    s.ok();
    assert_eq!(s.error, None);
    no_errors(&s);
    assert!(
        close(before - volume(&s), 2.0 * ring),
        "{}",
        before - volume(&s)
    );
    distinct(&s);
    names_round_trip(&s);
    assert!(s.run("undo"));
    assert!(close(volume(&s), before));
    assert!(s.run("redo"));
    assert!(close(before - volume(&s), 2.0 * ring));
    let mut t = reopened(&s);
    no_errors(&t);
    assert!(close(before - volume(&t), 2.0 * ring));
    distinct(&t);
    // A taller boss: the chamfer follows its rims, on both sides, and the
    // feet keep their names.
    set_length(&mut t, boss, 5.0);
    no_errors(&t);
    let taller = before + 2.0 * PI * 20.0 * 20.0;
    assert!(
        close(taller - volume(&t), 2.0 * ring),
        "{}",
        taller - volume(&t)
    );
    distinct(&t);
    names_round_trip(&t);
}

// ---- Deactivate lists what would break ----

/// The pump cover with the slot filled again by a Pad on its floor, and a
/// 1 mm chamfer on the boss's root circle, whole again. The chamfer names
/// the disc's top and the boss's side, not the filling Pad.
fn refilled_pump_cover() -> (Session, FeatureId, FeatureId) {
    let (mut s, _) = pump_cover();
    sketch_on(&mut s, None, Some(d3(25.0, 0.0, 6.0)), |p| {
        let c = [
            d3(-30.0, -4.0, 6.0),
            d3(30.0, -4.0, 6.0),
            d3(30.0, 4.0, 6.0),
            d3(-30.0, 4.0, 6.0),
        ];
        (0..4).map(|i| line3(p, c[i], c[(i + 1) % 4])).collect()
    });
    let fill = extrude(&mut s, "pad", 4.0);
    no_errors(&s);
    let whole = PI * 60.0 * 60.0 * 10.0 + PI * 20.0 * 20.0 * 15.0;
    assert!(close(volume(&s), whole), "{}", volume(&s));
    let root = edges_where(&s, |p| on_circle_z(p, d3(0.0, 0.0, 10.0), 20.0));
    assert_eq!(root.len(), 1, "the root circle is whole again");
    s.click_empty();
    assert!(s.run("edge_chamfer"));
    let body = s.cx.build.shapes[0].feature;
    s.click_sub(body, SubRef::Edge(root[0]), false);
    s.set_field("f_chamfer_length1", FieldValue::Length(1.0));
    s.ok();
    assert_eq!(s.error, None);
    no_errors(&s);
    let chamfer = last(&s);
    assert!(!s.cx.doc.deactivation_children(&[fill]).contains(&chamfer));
    (s, fill, chamfer)
}

fn deactivated(s: &Session, id: FeatureId) -> bool {
    s.cx.doc.feature(id).unwrap().deactivated
}

#[test]
fn deactivate_lists_features_whose_references_would_break() {
    let (mut s, fill, chamfer) = refilled_pump_cover();
    // Without the filling Pad the root is two arcs again: the chamfer's
    // edge, named without a number, could be either. Deactivate lists it.
    s.click_empty();
    s.click(fill, false);
    assert!(s.run("deactivate"));
    assert_eq!(s.active_id(), Some("deactivate"), "the dialog stays open");
    let listed: Vec<String> = s
        .list_rows("f_deact_children")
        .iter()
        .map(|r| s.list_row_text(r))
        .collect();
    let name = s.cx.doc.feature(chamfer).unwrap().name.clone();
    assert!(
        listed.iter().any(|r| r.contains(&name)),
        "{listed:?} lists {name}"
    );
    // Taken along: both are deactivated and nothing fails.
    s.ok();
    assert!(deactivated(&s, fill) && deactivated(&s, chamfer));
    no_errors(&s);
    // Undo, redo, save and open.
    assert!(s.run("undo"));
    assert!(!deactivated(&s, fill) && !deactivated(&s, chamfer));
    no_errors(&s);
    assert!(s.run("redo"));
    assert!(deactivated(&s, fill) && deactivated(&s, chamfer));
    let t = reopened(&s);
    no_errors(&t);
    assert!(deactivated(&t, fill) && deactivated(&t, chamfer));
    // Left active, the chamfer fails, as the list said it would.
    let (mut s, fill, chamfer) = refilled_pump_cover();
    s.click_empty();
    s.click(fill, false);
    assert!(s.run("deactivate"));
    s.set_field("f_deact_all", FieldValue::Bool(false));
    s.ok();
    assert!(deactivated(&s, fill) && !deactivated(&s, chamfer));
    assert_eq!(s.cx.build.error(chamfer), Some("err_ref_ambiguous"));
}

// ---- Assemble of coincident bodies ----

/// A clamp in the in-work body, symmetric about the yz plane: block 60 x 40 x
/// 30, a bore Ø25 along x at z 15 (Hole Up to last from the +x face), a boss 20
/// x 24 up to z 42, a split slot 2 wide from the bore up through the boss
/// (sketched on the +x face), a counterbored screw hole Ø6.6 / Ø11 x 6 across
/// the slot (Hole Up to last from the boss's +y face), R5 fillets on the
/// block's four vertical edges.
fn clamp(s: &mut Session) {
    let rect = |p: &Plane, a: DVec3, b: DVec3, c: DVec3, d: DVec3| -> Vec<SketchEntity> {
        let q = [a, b, c, d];
        (0..4).map(|i| line3(p, q[i], q[(i + 1) % 4])).collect()
    };
    sketch_on(s, Some("xy plane"), None, |p| {
        rect(
            p,
            d3(-30.0, -20.0, 0.0),
            d3(30.0, -20.0, 0.0),
            d3(30.0, 20.0, 0.0),
            d3(-30.0, 20.0, 0.0),
        )
    });
    extrude(s, "pad", 30.0);
    sketch_on(s, Some("xy plane"), None, |p| {
        rect(
            p,
            d3(-10.0, -12.0, 0.0),
            d3(10.0, -12.0, 0.0),
            d3(10.0, 12.0, 0.0),
            d3(-10.0, 12.0, 0.0),
        )
    });
    extrude(s, "pad", 42.0);
    let choice = |options: &'static [&'static str], selected: usize| FieldValue::Choice {
        options,
        selected,
    };
    let hole = |s: &mut Session, at: DVec3, fields: &[(&str, FieldValue)]| {
        let body = work_body(s);
        let face = face_of(s, body, at);
        s.click_empty();
        assert!(s.run("hole"));
        s.click_sub_at(body, SubRef::Face(face), at, false);
        for (key, value) in fields {
            s.set_field(key, *value);
        }
        s.ok();
        assert_eq!(s.error, None, "the hole was refused");
    };
    let up_to_last = (
        "f_hole_extension",
        choice(crate::commands::HOLE_EXTENSIONS, 2),
    );
    hole(
        s,
        d3(30.0, 0.0, 15.0),
        &[
            // The Hole dialog starts from the last hole's values.
            ("f_hole_type", choice(crate::commands::HOLE_TYPES, 0)),
            ("f_hole_diameter", FieldValue::Length(25.0)),
            up_to_last,
        ],
    );
    sketch_on(s, None, Some(d3(30.0, 15.0, 25.0)), |p| {
        rect(
            p,
            d3(30.0, -1.0, 15.0),
            d3(30.0, 1.0, 15.0),
            d3(30.0, 1.0, 50.0),
            d3(30.0, -1.0, 50.0),
        )
    });
    extrude(s, "pocket", 70.0);
    hole(
        s,
        d3(0.0, 12.0, 36.0),
        &[
            ("f_hole_diameter", FieldValue::Length(6.6)),
            ("f_hole_type", choice(crate::commands::HOLE_TYPES, 2)),
            ("f_hole_head_diameter", FieldValue::Length(11.0)),
            ("f_hole_head_depth", FieldValue::Length(6.0)),
            up_to_last,
        ],
    );
    s.click_empty();
    assert!(s.run("edge_fillet"));
    let body = work_body(s);
    let shape =
        s.cx.build
            .shapes
            .iter()
            .find(|sh| sh.feature == body)
            .unwrap();
    let vertical: Vec<usize> = (0..shape.solid.edges.len())
        .filter(|&e| {
            let edge = &shape.solid.edges[e];
            let (a, b) = (edge.eval(edge.t0), edge.eval(edge.t1));
            (a.x.abs() - 30.0).abs() < 1e-9
                && (a.y.abs() - 20.0).abs() < 1e-9
                && (a.x - b.x).abs() < 1e-9
                && (a.y - b.y).abs() < 1e-9
        })
        .collect();
    assert_eq!(vertical.len(), 4);
    for e in vertical {
        s.click_sub(body, SubRef::Edge(e), true);
    }
    s.set_field("f_fillet_radius", FieldValue::Length(5.0));
    s.ok();
    assert_eq!(s.error, None);
}

fn body_solid(s: &Session, body: FeatureId) -> kangal_kernel::brep::Solid {
    s.cx.build
        .shapes
        .iter()
        .find(|sh| sh.feature == body)
        .expect("the body has a shape")
        .solid
        .clone()
}

#[test]
fn assembling_coincident_bodies_leaves_no_face_split() {
    let mut s = Session::new();
    clamp(&mut s);
    no_errors(&s);
    let part = s.cx.doc.main_body().unwrap();
    let alone = body_solid(&s, part);
    let alone_volume = crate::measure::solid_properties(&alone).unwrap().volume;
    // The same body again, mirrored about the yz plane (it falls on
    // itself), then assembled into PartBody.
    assert!(s.run("insert_body"));
    let body2 = id_of(&s, "Body.2");
    clamp(&mut s);
    s.click_empty();
    assert!(s.run("part_symmetry"));
    let yz = id_of(&s, "yz plane");
    s.click(yz, false);
    s.ok();
    assert_eq!(s.error, None);
    s.click_empty();
    s.click(body2, false);
    assert!(s.run("boolean_assemble"));
    s.ok();
    assert_eq!(s.error, None);
    // The same material again adds nothing, and the feature says so.
    let told: Vec<_> = s.cx.build.errors.iter().map(|e| e.1).collect();
    assert_eq!(told, ["warn_adds_nothing"]);
    let check = |s: &Session| {
        let solid = body_solid(s, part);
        assert_eq!(kangal_kernel::check_solid(&solid), Ok(()));
        let v = crate::measure::solid_properties(&solid).unwrap().volume;
        assert!(close(v, alone_volume), "{v} {alone_volume}");
        assert_eq!(solid.faces.len(), alone.faces.len(), "no face left split");
        names_round_trip(s);
    };
    check(&s);
    assert!(s.run("undo"));
    assert_eq!(body_solid(&s, part).faces.len(), alone.faces.len());
    assert!(s.run("redo"));
    check(&s);
    check(&reopened(&s));
}

// ---- An edge on a merged face after the merging feature goes ----

/// A robot arm link: boss 1 Ø60 x 20 on xy, boss 2 Ø50 x 20 at x = 220, and a
/// web 30 wide joining them with its top in the bosses' top plane (z = 20), so
/// the three tops merge into one face. A bore Ø35 is concentric to boss 1's top
/// arc (the circle the web cuts open). Returns the session, the web pad and the
/// hole.
fn arm_link() -> (Session, FeatureId, FeatureId) {
    let mut s = Session::new();
    sketch_on(&mut s, Some("xy plane"), None, |p| {
        vec![circle3(p, d3(0.0, 0.0, 0.0), 30.0)]
    });
    extrude(&mut s, "pad", 20.0);
    sketch_on(&mut s, Some("xy plane"), None, |p| {
        vec![circle3(p, d3(220.0, 0.0, 0.0), 25.0)]
    });
    extrude(&mut s, "pad", 20.0);
    sketch_xy(
        &mut s,
        &[v(0.0, -15.0), v(220.0, -15.0), v(220.0, 15.0), v(0.0, 15.0)],
    );
    let web = extrude(&mut s, "pad", 20.0);
    no_errors(&s);
    assert_eq!(
        face_at(&s, d3(-20.0, 0.0, 20.0)),
        face_at(&s, d3(110.0, 0.0, 20.0)),
        "the boss top merged with the web top"
    );
    s.click_empty();
    assert!(s.run("hole"));
    let body = s.cx.build.shapes[0].feature;
    let top = face_at(&s, d3(-20.0, 0.0, 20.0));
    s.click_sub_at(body, SubRef::Face(top), d3(-5.0, 3.0, 20.0), false);
    let arc = edges_where(&s, |p| on_circle_z(p, d3(0.0, 0.0, 20.0), 30.0));
    assert_eq!(arc.len(), 1, "one arc of boss 1 on the top");
    s.click_sub(body, SubRef::Edge(arc[0]), false);
    s.set_field("f_hole_diameter", FieldValue::Length(35.0));
    s.set_field("f_hole_depth", FieldValue::Length(10.0));
    s.ok();
    assert_eq!(s.error, None);
    let hole = last(&s);
    no_errors(&s);
    (s, web, hole)
}

/// The hole's centre in the model.
fn bore_centre(s: &Session, hole: FeatureId) -> DVec3 {
    let crate::doc::FeatureKind::Hole(h) = s.cx.doc.feature(hole).unwrap().kind.clone() else {
        panic!("not a hole")
    };
    let sketch = s.cx.doc.sketch(h.sketch).unwrap();
    let (_, p) = crate::hole::point_of(sketch).unwrap();
    s.cx.sketch_plane(h.sketch).unwrap().point(p, 0.0)
}

/// The kind of the hole's projected boss edge: true for a whole circle.
fn projected_is_circle(s: &Session, hole: FeatureId) -> bool {
    let crate::doc::FeatureKind::Hole(h) = s.cx.doc.feature(hole).unwrap().kind.clone() else {
        panic!("not a hole")
    };
    let sketch = s.cx.doc.sketch(h.sketch).unwrap();
    let element = sketch.element(sketch.links[0].element).unwrap();
    match element.curve {
        SketchEntity::Circle { radius, .. } => {
            assert!((radius - 30.0).abs() < 1e-9);
            true
        }
        SketchEntity::Arc { .. } => false,
        ref other => panic!("{other:?}"),
    }
}

/// The web opens boss 1's top circle into an arc; a bore concentric to that arc
/// stays concentric when the web is deleted (the edge is a whole circle again)
/// and when it is deactivated and activated again (circle, then arc).
#[test]
fn a_hole_concentric_to_a_boss_arc_on_a_merged_top_survives_deleting_the_web() {
    let (mut s, web, hole) = arm_link();
    let centre = d3(0.0, 0.0, 20.0);
    assert!(bore_centre(&s, hole).abs_diff_eq(centre, 1e-9));
    assert!(!projected_is_circle(&s, hole));
    let bosses = PI * (30.0 * 30.0 + 25.0 * 25.0) * 20.0;
    let bore = PI * 17.5 * 17.5 * 10.0;
    let with_web = volume(&s);
    // Delete with its children: the hole is not one of them.
    s.click_empty();
    s.click(web, false);
    assert!(s.run("delete"));
    s.ok();
    assert_eq!(s.error, None);
    assert!(s.cx.doc.feature(web).is_none());
    assert!(s.cx.doc.feature(hole).is_some());
    no_errors(&s);
    assert!(close(volume(&s), bosses - bore), "{}", volume(&s));
    assert!(bore_centre(&s, hole).abs_diff_eq(centre, 1e-9));
    assert!(projected_is_circle(&s, hole));
    names_round_trip(&s);
    let t = reopened(&s);
    no_errors(&t);
    assert!(close(volume(&t), bosses - bore));
    assert!(s.run("undo"));
    no_errors(&s);
    assert!(close(volume(&s), with_web));
    assert!(!projected_is_circle(&s, hole));
    // Deactivate and activate: circle, then arc again.
    s.click_empty();
    s.click(web, false);
    assert!(s.run("deactivate"));
    s.ok();
    assert!(deactivated(&s, web));
    no_errors(&s);
    assert!(close(volume(&s), bosses - bore));
    assert!(projected_is_circle(&s, hole));
    s.click_empty();
    s.click(web, false);
    assert!(s.run("activate"));
    if s.active_id().is_some() {
        s.ok();
    }
    assert!(!deactivated(&s, web));
    no_errors(&s);
    assert!(close(volume(&s), with_web));
    assert!(bore_centre(&s, hole).abs_diff_eq(centre, 1e-9));
    assert!(!projected_is_circle(&s, hole));
}
