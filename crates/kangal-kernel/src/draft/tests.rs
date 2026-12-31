// SPDX-License-Identifier: AGPL-3.0-or-later
//! Draft angle tests (docs/design/draft_angle.md §6): volumes against hand
//! values.

use super::*;
use crate::boolean::subtract;
use crate::check::check_solid_deep;
use crate::measure::solid_properties;
use crate::primitive::{make_box, make_cylinder};
use crate::tess::tessellate_with;
use crate::testing::assert_watertight;

pub(super) fn at(x: f64, y: f64, z: f64) -> Frame {
    Frame {
        origin: DVec3::new(x, y, z),
        ..Frame::WORLD
    }
}

pub(super) fn bx(o: [f64; 3], d: [f64; 3]) -> Solid {
    make_box(&at(o[0], o[1], o[2]), d[0], d[1], d[2]).unwrap()
}

/// The horizontal plane at height `z`.
pub(super) fn level(z: f64) -> Plane {
    Plane {
        origin: DVec3::new(0.0, 0.0, z),
        ..Plane::XY
    }
}

/// The planar face with outward normal `n` through `p`.
pub(super) fn plane_face(s: &Solid, p: [f64; 3], n: [f64; 3]) -> FaceId {
    let (p, n) = (DVec3::from(p), DVec3::from(n));
    (0..s.faces.len())
        .find(|&f| match s.faces[f].plane() {
            Some(pl) => {
                pl.normal().dot(n) > 1.0 - 1e-9 && pl.normal().dot(p - pl.origin).abs() < 1e-9
            }
            None => false,
        })
        .expect("no such face")
}

/// The side faces of a box `[0, dx] × [0, dy]`.
fn sides(s: &Solid, dx: f64, dy: f64) -> Vec<FaceId> {
    vec![
        plane_face(s, [0.0, 0.0, 0.0], [-1.0, 0.0, 0.0]),
        plane_face(s, [dx, 0.0, 0.0], [1.0, 0.0, 0.0]),
        plane_face(s, [0.0, 0.0, 0.0], [0.0, -1.0, 0.0]),
        plane_face(s, [0.0, dy, 0.0], [0.0, 1.0, 0.0]),
    ]
}

pub(super) fn curved_faces(s: &Solid) -> Vec<FaceId> {
    (0..s.faces.len())
        .filter(|&f| matches!(s.faces[f].surface, Surface::Cylinder(_)))
        .collect()
}

/// Every property a draft must have; returns its exact volume.
pub(super) fn valid(r: &Drafted) -> f64 {
    let s = &r.solid;
    assert_eq!(check_solid(s), Ok(()));
    if let Err(d) = check_solid_deep(s) {
        panic!("deep check: {d:?}");
    }
    assert_eq!(r.faces.len(), s.faces.len());
    assert!(s.is_closed());
    assert_watertight(&tessellate_with(s, 64));
    solid_properties(s).expect("measurable").volume
}

pub(super) fn close(a: f64, b: f64, rel: f64) {
    assert!(
        (a - b).abs() <= rel * b.abs().max(1.0),
        "{a} != {b} (rel {})",
        (a - b).abs() / b.abs()
    );
}

/// `∫ (dx − 2tz)(dy − 2tz) dz` from `z0` to `z1`: a box whose four sides
/// lean in by `t` per unit of height above `z = 0`.
fn tapered(dx: f64, dy: f64, t: f64, z0: f64, z1: f64) -> f64 {
    let f = |z: f64| dx * dy * z - t * (dx + dy) * z * z + 4.0 * t * t * z * z * z / 3.0;
    f(z1) - f(z0)
}

#[test]
fn box_sides_lean_in_about_the_bottom() {
    let s = bx([0.0; 3], [40.0, 20.0, 10.0]);
    let a = 5f64.to_radians();
    let spec = DraftSpec::new(sides(&s, 40.0, 20.0), a, level(0.0));
    let r = draft(&s, &spec).unwrap();
    close(valid(&r), tapered(40.0, 20.0, a.tan(), 0.0, 10.0), 1e-9);
    // Same topology, every face named by its input face.
    assert_eq!(r.solid.faces.len(), s.faces.len());
    let drafted = r
        .faces
        .iter()
        .filter(|f| matches!(f, DraftFace::Input { drafted: true, .. }))
        .count();
    assert_eq!(drafted, 4);
    // The neutral curve stays: the bottom vertices did not move.
    for (v, p) in s.vertices.iter().enumerate() {
        if p.z.abs() < 1e-12 {
            assert!(r.solid.vertices[v].distance(*p) < 1e-9);
        }
    }
    // Each side makes the angle with the pulling direction.
    let top_x = r
        .solid
        .vertices
        .iter()
        .filter(|p| p.z > 5.0)
        .map(|p| p.x)
        .fold(f64::INFINITY, f64::min);
    close(top_x, 10.0 * a.tan(), 1e-9);
}

#[test]
fn a_neutral_at_the_top_makes_the_bottom_grow() {
    let s = bx([0.0; 3], [40.0, 20.0, 10.0]);
    let a = 3f64.to_radians();
    let r = draft(&s, &DraftSpec::new(sides(&s, 40.0, 20.0), a, level(10.0))).unwrap();
    // Below the neutral the faces lean out: the part is tapered from z = −10.
    close(valid(&r), tapered(40.0, 20.0, a.tan(), -10.0, 0.0), 1e-9);
}

#[test]
fn a_reversed_pulling_direction_widens_the_top() {
    let s = bx([0.0; 3], [40.0, 20.0, 10.0]);
    let a = 4f64.to_radians();
    let spec = DraftSpec::new(sides(&s, 40.0, 20.0), a, level(0.0)).with_pull(-DVec3::Z);
    let r = draft(&s, &spec).unwrap();
    close(valid(&r), tapered(40.0, 20.0, -a.tan(), 0.0, 10.0), 1e-9);
}

#[test]
fn a_cylinder_boss_becomes_a_cone() {
    let base = bx([-30.0, -30.0, -5.0], [60.0, 60.0, 5.0]);
    let boss = make_cylinder(&at(0.0, 0.0, -5.0), 10.0, 25.0).unwrap();
    let s = crate::boolean::unite(&base, &boss)
        .unwrap()
        .solid()
        .unwrap()
        .clone();
    let a = 6f64.to_radians();
    let faces = curved_faces(&s);
    assert!(!faces.is_empty());
    let r = draft(&s, &DraftSpec::new(faces.clone(), a, level(0.0))).unwrap();
    for &f in &faces {
        assert!(matches!(r.solid.faces[f].surface, Surface::Cone(_)));
    }
    let top = 10.0 - 20.0 * a.tan();
    let frustum = PI * 20.0 / 3.0 * (100.0 + 10.0 * top + top * top);
    close(valid(&r), 60.0 * 60.0 * 5.0 + frustum, 1e-6);
}

#[test]
fn a_hole_widens_along_the_pulling_direction() {
    let block = bx([-20.0, -20.0, 0.0], [40.0, 40.0, 10.0]);
    let pin = make_cylinder(&at(0.0, 0.0, -1.0), 5.0, 12.0).unwrap();
    let s = subtract(&block, &pin).unwrap().solid().unwrap().clone();
    let a = 5f64.to_radians();
    let r = draft(&s, &DraftSpec::new(curved_faces(&s), a, level(0.0))).unwrap();
    let top = 5.0 + 10.0 * a.tan();
    let hole = PI * 10.0 / 3.0 * (25.0 + 5.0 * top + top * top);
    close(valid(&r), 40.0 * 40.0 * 10.0 - hole, 1e-6);
}

#[test]
fn both_sides_taper_away_from_the_parting_plane() {
    let s = bx([0.0, 0.0, -10.0], [40.0, 20.0, 20.0]);
    let a = 5f64.to_radians();
    let spec = DraftSpec::new(sides(&s, 40.0, 20.0), a, level(0.0))
        .with_parting(level(0.0))
        .with_both_sides(true);
    let r = draft(&s, &spec).unwrap();
    close(
        valid(&r),
        2.0 * tapered(40.0, 20.0, a.tan(), 0.0, 10.0),
        1e-9,
    );
    // Each side face is now two pieces, both named by it.
    assert_eq!(r.solid.faces.len(), 10);
    for f in sides(&s, 40.0, 20.0) {
        let pieces = r
            .faces
            .iter()
            .filter(|d| {
                **d == DraftFace::Input {
                    face: f,
                    drafted: true,
                }
            })
            .count();
        assert_eq!(pieces, 2);
    }
    assert!(!r.faces.contains(&DraftFace::Parting));
}

#[test]
fn each_side_of_the_parting_has_its_own_angle() {
    let s = bx([0.0, 0.0, -10.0], [40.0, 20.0, 20.0]);
    let (a, b) = (5f64.to_radians(), 2f64.to_radians());
    let spec = DraftSpec::new(sides(&s, 40.0, 20.0), a, level(0.0))
        .with_parting(level(0.0))
        .with_both_sides(true)
        .with_other_angle(Some(b));
    let r = draft(&s, &spec).unwrap();
    let side = |a: f64| tapered(40.0, 20.0, a.tan(), 0.0, 10.0);
    close(valid(&r), side(a) + side(b), 1e-9);
}

#[test]
fn two_limits_draft_what_lies_between_them() {
    let s = bx([0.0; 3], [40.0, 20.0, 30.0]);
    let a = 5f64.to_radians();
    let down = Plane {
        origin: DVec3::new(0.0, 0.0, 20.0),
        x: DVec3::Y,
        y: DVec3::X,
    };
    let spec = DraftSpec::new(sides(&s, 40.0, 20.0), a, level(0.0))
        .with_limit(level(8.0))
        .with_limit(down);
    let r = draft(&s, &spec).unwrap();
    let kept = 40.0 * 20.0 * (30.0 - 12.0);
    close(
        valid(&r),
        kept + tapered(40.0, 20.0, a.tan(), 8.0, 20.0),
        1e-9,
    );
    assert!(r.faces.contains(&DraftFace::Parting));
    // A limit works with a parting element too.
    let spec = DraftSpec::new(sides(&s, 40.0, 20.0), a, level(0.0))
        .with_parting(level(10.0))
        .with_limit(down);
    let r = draft(&s, &spec).unwrap();
    close(
        valid(&r),
        40.0 * 20.0 * 20.0 + tapered(40.0, 20.0, a.tan(), 10.0, 20.0),
        1e-9,
    );
}

#[test]
fn parting_at_the_neutral_keeps_the_side_below() {
    let s = bx([0.0, 0.0, -10.0], [40.0, 20.0, 20.0]);
    let a = 5f64.to_radians();
    let spec = DraftSpec::new(sides(&s, 40.0, 20.0), a, level(0.0)).with_parting(level(0.0));
    let r = draft(&s, &spec).unwrap();
    close(
        valid(&r),
        40.0 * 20.0 * 10.0 + tapered(40.0, 20.0, a.tan(), 0.0, 10.0),
        1e-9,
    );
}

#[test]
fn a_parting_plane_above_the_neutral_leaves_a_step() {
    let s = bx([0.0; 3], [40.0, 20.0, 10.0]);
    let a = 5f64.to_radians();
    let spec = DraftSpec::new(sides(&s, 40.0, 20.0), a, level(0.0)).with_parting(level(5.0));
    let r = draft(&s, &spec).unwrap();
    close(
        valid(&r),
        40.0 * 20.0 * 5.0 + tapered(40.0, 20.0, a.tan(), 5.0, 10.0),
        1e-9,
    );
    assert!(r.faces.contains(&DraftFace::Parting));
}

#[test]
fn an_angle_too_large_makes_the_top_vanish() {
    let s = bx([0.0; 3], [40.0, 20.0, 10.0]);
    let spec = DraftSpec::new(sides(&s, 40.0, 20.0), 60f64.to_radians(), level(0.0));
    assert!(matches!(
        draft(&s, &spec),
        Err(DraftError::DoesNotFit { .. })
    ));
}

#[test]
fn a_cone_past_its_apex_is_refused() {
    let s = make_cylinder(&at(0.0, 0.0, 0.0), 2.0, 30.0).unwrap();
    let spec = DraftSpec::new(curved_faces(&s), 10f64.to_radians(), level(0.0));
    assert!(matches!(
        draft(&s, &spec),
        Err(DraftError::DoesNotFit { .. })
    ));
}

#[test]
fn refusals_name_the_face() {
    let s = bx([0.0; 3], [40.0, 20.0, 10.0]);
    let top = plane_face(&s, [0.0, 0.0, 10.0], [0.0, 0.0, 1.0]);
    let a = 5f64.to_radians();
    assert_eq!(
        draft(&s, &DraftSpec::new(vec![top], a, level(0.0))),
        Err(DraftError::ParallelToNeutral { face: top })
    );
    assert_eq!(
        draft(&s, &DraftSpec::new(Vec::new(), a, level(0.0))),
        Err(DraftError::NoFaces)
    );
    assert!(matches!(
        draft(&s, &DraftSpec::new(vec![top], 0.0, level(0.0))),
        Err(DraftError::BadValue(_))
    ));
    assert_eq!(
        draft(&s, &DraftSpec::new(vec![99], a, level(0.0))),
        Err(DraftError::UnknownFace(99))
    );
    // A cylinder lying across the pulling direction.
    let lying = make_cylinder(
        &Frame::new(DVec3::ZERO, DVec3::X, DVec3::Y).unwrap(),
        5.0,
        20.0,
    )
    .unwrap();
    let f = curved_faces(&lying)[0];
    assert!(matches!(
        draft(&lying, &DraftSpec::new(vec![f], a, level(0.0))),
        Err(DraftError::UnsupportedSurface { face, .. }) if face == f
    ));
}

/// A slot-shaped pad: flat sides tangent to round ends.
fn obround() -> Solid {
    let mid = bx([-10.0, -5.0, 0.0], [20.0, 10.0, 10.0]);
    let a = make_cylinder(&at(-10.0, 0.0, 0.0), 5.0, 10.0).unwrap();
    let b = make_cylinder(&at(10.0, 0.0, 0.0), 5.0, 10.0).unwrap();
    let s = crate::boolean::unite(&mid, &a)
        .unwrap()
        .solid()
        .unwrap()
        .clone();
    crate::boolean::unite(&s, &b)
        .unwrap()
        .solid()
        .unwrap()
        .clone()
}

#[test]
fn tangent_sides_and_round_ends_stay_tangent() {
    let s = obround();
    let a = 5f64.to_radians();
    let faces: Vec<FaceId> = (0..s.faces.len())
        .filter(|&f| match s.faces[f].plane() {
            Some(p) => p.normal().z.abs() < 0.5,
            None => true,
        })
        .collect();
    let r = draft(&s, &DraftSpec::new(faces, a, level(0.0))).unwrap();
    // A tapered slot: area at height z is 20·w + π (w/2)² with w = 10 − 2tz.
    let t = a.tan();
    let area = |z: f64| {
        let w = 10.0 - 2.0 * t * z;
        20.0 * w + PI * w * w / 4.0
    };
    // Simpson is exact for this quadratic.
    let v = 10.0 / 6.0 * (area(0.0) + 4.0 * area(5.0) + area(10.0));
    close(valid(&r), v, 1e-6);
}

#[test]
fn a_side_tangent_to_an_undrafted_face_is_refused() {
    let s = obround();
    let side = plane_face(&s, [0.0, 5.0, 0.0], [0.0, 1.0, 0.0]);
    assert!(matches!(
        draft(
            &s,
            &DraftSpec::new(vec![side], 5f64.to_radians(), level(0.0))
        ),
        Err(DraftError::TangentFaces { .. })
    ));
}

#[test]
fn faces_around_a_neutral_face_with_tangency() {
    let s = obround();
    let bottom = plane_face(&s, [0.0, 0.0, 0.0], [0.0, 0.0, -1.0]);
    let top = plane_face(&s, [0.0, 0.0, 10.0], [0.0, 0.0, 1.0]);
    let around = faces_around(&s, &[bottom]);
    assert!(!around.contains(&top) && !around.contains(&bottom));
    assert_eq!(around.len(), s.faces.len() - 2);
    // One flat side reaches every wall through the tangent edges.
    let side = plane_face(&s, [0.0, 5.0, 0.0], [0.0, 1.0, 0.0]);
    assert_eq!(tangent_closure(&s, &[side], &[]), around);
}

// ---- a round following the draft ----------------------------

/// A shaft: a half profile turned about z, flange Ø130 × 12, hub Ø60 up to z =
/// 45, an R5 round in the corner between the hub and the flange top (cylinder →
/// torus → plane, tangent).
fn shaft() -> Solid {
    use crate::profile::{find_loops, regions, Curve2};
    use glam::DVec2;
    let p = |r: f64, h: f64| DVec2::new(r, h);
    let line = |a: DVec2, b: DVec2| Curve2::Line { a, b };
    let curves = vec![
        line(p(0.0, 0.0), p(65.0, 0.0)),
        line(p(65.0, 0.0), p(65.0, 12.0)),
        line(p(65.0, 12.0), p(35.0, 12.0)),
        Curve2::Arc {
            center: p(35.0, 17.0),
            start: p(30.0, 17.0),
            end: p(35.0, 12.0),
        },
        line(p(30.0, 17.0), p(30.0, 45.0)),
        line(p(30.0, 45.0), p(0.0, 45.0)),
        line(p(0.0, 45.0), p(0.0, 0.0)),
    ];
    // Profile x = r, y = h on the plane holding the z axis.
    let plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Z,
    };
    let regs = regions(&find_loops(&curves, 1e-9));
    crate::revolve::revolve(&plane, &regs, DVec2::ZERO, DVec2::Y, 2.0 * PI)
        .unwrap()
        .0
}

fn hub(s: &Solid) -> FaceId {
    (0..s.faces.len())
        .find(|&f| matches!(&s.faces[f].surface, Surface::Cylinder(c) if (c.radius - 30.0).abs() < 1e-9))
        .expect("the hub cylinder")
}

/// A piece of a profile boundary in the (r, h) half plane.
enum Piece {
    Line([f64; 2], [f64; 2]),
    /// Centre, radius, start and end angle (clockwise when end < start).
    Arc([f64; 2], f64, f64, f64),
}

/// `∫∫ r dA` over a region bounded counter-clockwise by `boundary`, by
/// Green's theorem `∮ r²/2 dh`; the arcs are integrated with Simpson's
/// rule in fine steps.
fn moment(boundary: &[Piece]) -> f64 {
    let mut sum = 0.0;
    for piece in boundary {
        match *piece {
            Piece::Line(a, b) => {
                // r linear in t, dh = (b.h − a.h) dt: ∫ r²/2 dh.
                let (r0, r1) = (a[0], b[0]);
                sum += (b[1] - a[1]) * (r0 * r0 + r0 * r1 + r1 * r1) / 6.0;
            }
            Piece::Arc(c, rad, t0, t1) => {
                let f = |t: f64| {
                    let r = c[0] + rad * t.cos();
                    0.5 * r * r * rad * t.cos()
                };
                let n = 2000;
                let h = (t1 - t0) / n as f64;
                let mut s = f(t0) + f(t1);
                for k in 1..n {
                    s += f(t0 + h * k as f64) * if k % 2 == 1 { 4.0 } else { 2.0 };
                }
                sum += s * h / 3.0;
            }
        }
    }
    sum
}

/// The volume of the shaft with its hub drafted by `a` about the neutral
/// plane at height `zn` (pulled along +z) and the R5 round between the
/// hub cone and the flange top rebuilt: Pappus on the drafted profile.
fn drafted_shaft_volume(a: f64, zn: f64) -> f64 {
    drafted_shaft_with_top_round(a, zn, None)
}

/// [`drafted_shaft_volume`], the hub's top edge rounded with radius
/// `top` (a convex round between the cone and the hub top, rebuilt too).
fn drafted_shaft_with_top_round(a: f64, zn: f64, top: Option<f64>) -> f64 {
    let t = a.tan();
    // The hub's generator: r(h) = 30 − (h − zn)·t.
    let r_at = |h: f64| 30.0 - (h - zn) * t;
    // The round's centre: 5 above the flange top and 5 off the cone line
    // (outside it): r = r(17) + 5 / cos a.
    let (ch, cr) = (17.0, r_at(17.0) + 5.0 / a.cos());
    // Contact with the cone: the foot of the centre on the generator,
    // whose outward normal is (cos a, sin a).
    let (nr, nh) = (a.cos(), a.sin());
    let foot = [cr - 5.0 * nr, ch - 5.0 * nh];
    let ang_foot = (foot[1] - ch).atan2(foot[0] - cr);
    let boundary = [
        Piece::Line([0.0, 0.0], [65.0, 0.0]),
        Piece::Line([65.0, 0.0], [65.0, 12.0]),
        Piece::Line([65.0, 12.0], [cr, 12.0]),
        // From the flange top (angle −90°) clockwise to the cone contact.
        Piece::Arc([cr, ch], 5.0, -FRAC_PI_2, ang_foot),
    ];
    let rest = match top {
        None => vec![
            Piece::Line(foot, [r_at(45.0), 45.0]),
            Piece::Line([r_at(45.0), 45.0], [0.0, 45.0]),
        ],
        Some(r) => {
            // Centre r below the top and r inside the cone line; it touches
            // the cone along the outward normal, the top straight above.
            let (th, tr) = (45.0 - r, r_at(45.0 - r) - r / a.cos());
            let touch = [tr + r * nr, th + r * nh];
            vec![
                Piece::Line(foot, touch),
                Piece::Arc([tr, th], r, a, FRAC_PI_2),
                Piece::Line([tr, 45.0], [0.0, 45.0]),
            ]
        }
    };
    let mut boundary: Vec<Piece> = boundary.into_iter().collect();
    boundary.extend(rest);
    boundary.push(Piece::Line([0.0, 45.0], [0.0, 0.0]));
    2.0 * PI * moment(&boundary)
}

#[test]
fn hand_value_of_the_undrafted_shaft() {
    // The formula of the drafted profile at a vanishing angle is the shaft.
    let s = shaft();
    let v = solid_properties(&s).unwrap().volume;
    let corner = 812.5 - 25.0 * PI / 4.0 * (35.0 - 20.0 / (3.0 * PI));
    let exact = PI * 65.0 * 65.0 * 12.0 + PI * 900.0 * 33.0 + 2.0 * PI * corner;
    close(v, exact, 1e-9);
    close(drafted_shaft_volume(1e-9, 12.0), exact, 1e-9);
}

#[test]
fn the_round_follows_a_hub_drafted_about_the_flange_top() {
    let s = shaft();
    let a = 1f64.to_radians();
    let hub = hub(&s);
    let flange_top = plane_face(&s, [0.0, 0.0, 12.0], [0.0, 0.0, 1.0]);
    let faces = tangent_closure_to_draft(&s, &[hub], &[flange_top], DVec3::Z);
    assert_eq!(faces.len(), 2, "the hub and its round: {faces:?}");
    let r = draft(&s, &DraftSpec::new(faces.clone(), a, level(12.0))).unwrap();
    close(valid(&r), drafted_shaft_volume(a, 12.0), 1e-7);
    let round = faces.iter().copied().find(|&f| f != hub).unwrap();
    assert!(matches!(r.solid.faces[round].surface, Surface::Torus(_)));
    assert!(matches!(r.solid.faces[hub].surface, Surface::Cone(_)));
}

#[test]
fn the_hub_drafts_about_any_level_and_the_round_follows() {
    let s = shaft();
    let a = 1f64.to_radians();
    let hub = hub(&s);
    // Neutral: the hub top, the xy plane, a plane across the hub.
    for zn in [45.0, 0.0, 30.0] {
        let faces = tangent_closure_to_draft(&s, &[hub], &[], DVec3::Z);
        assert_eq!(faces.len(), 2, "z = {zn}: {faces:?}");
        let r = draft(&s, &DraftSpec::new(faces, a, level(zn)))
            .unwrap_or_else(|e| panic!("z = {zn}: {e}"));
        close(valid(&r), drafted_shaft_volume(a, zn), 1e-7);
    }
}

#[test]
fn a_rounded_hub_top_follows_too() {
    // R2 on the hub's top edge. Both rounds of the hub follow its draft.
    let s = shaft();
    let e = (0..s.edges.len())
        .find(|&e| {
            let ed = &s.edges[e];
            let p = ed.eval(0.5 * (ed.t0 + ed.t1));
            !ed.seam && (p.z - 45.0).abs() < 1e-9 && (p.x.hypot(p.y) - 30.0).abs() < 1e-9
        })
        .unwrap();
    let s = crate::fillet::fillet(&s, &[e], 2.0).unwrap().solid;
    let hub = hub(&s);
    let a = 1f64.to_radians();
    let faces = tangent_closure_to_draft(&s, &[hub], &[], DVec3::Z);
    assert_eq!(faces.len(), 3, "the hub and both rounds: {faces:?}");
    for zn in [12.0, 45.0] {
        let r = draft(&s, &DraftSpec::new(faces.clone(), a, level(zn))).unwrap();
        close(
            valid(&r),
            drafted_shaft_with_top_round(a, zn, Some(2.0)),
            1e-7,
        );
    }
}

/// A side face drafted into a pocket behind it: a block 40 × 20 × 10 with a
/// pocket 36 × 16 × 6 open at the bottom, its wall 2 thick at `x = 38`. The
/// side `x = 40` leans in by `z·tan a` about the bottom. Only the side and
/// its neighbours change, but the deep check of the changed faces still
/// sees the side cross the untouched pocket wall when `6 tan a > 2`.
#[test]
fn a_side_drafted_through_an_untouched_pocket_wall_is_refused() {
    let block = bx([0.0; 3], [40.0, 20.0, 10.0]);
    let pocket = bx([2.0, 2.0, -1.0], [36.0, 16.0, 7.0]);
    let s = subtract(&block, &pocket).unwrap().solid().unwrap().clone();
    let side = plane_face(&s, [40.0, 0.0, 0.0], [1.0, 0.0, 0.0]);
    let a = 15f64.to_radians();
    let r = draft(&s, &DraftSpec::new(vec![side], a, level(0.0))).unwrap();
    // The wedge 20 · ∫₀¹⁰ z tan a dz leaves the block.
    close(
        valid(&r),
        8000.0 - 36.0 * 16.0 * 6.0 - 1000.0 * a.tan(),
        1e-9,
    );
    let spec = DraftSpec::new(vec![side], 25f64.to_radians(), level(0.0));
    assert!(matches!(
        draft(&s, &spec),
        Err(DraftError::DoesNotFit { .. })
    ));
}

/// The volume of the passage `P` of [`passage_touching_the_top_round`]
/// outside the shaft drafted by `a` about `z = 12` with its R2 top round:
/// at height `z` the passage is the strip `|s| ≤ w`, `15 ≤ x ≤ 55` and the
/// shaft the disc of radius `R(z)`, so the part outside is
/// `110 w − (w √(R² − w²) + R² asin(w / R))`. Below the flange top the
/// passage lies in the flange (`√(55² + 20²) < 65`). Simpson's rule in `θ`,
/// `z = 23 + 20 sin θ`, split where `R` changes from round to cone.
fn passage_outside(a: f64) -> f64 {
    let t = a.tan();
    let cr = 30.0 - 5.0 * t + 5.0 / a.cos();
    let foot_z = 17.0 - 5.0 * a.sin();
    let radius = |z: f64| {
        if z < foot_z {
            cr - (25.0 - (z - 17.0) * (z - 17.0)).sqrt()
        } else {
            30.0 - (z - 12.0) * t
        }
    };
    let f = |th: f64| {
        let z = 23.0 + 20.0 * th.sin();
        let w = 20.0 * th.cos();
        let r = radius(z);
        let inside = w * (r * r - w * w).sqrt() + r * r * (w / r).asin();
        (110.0 * w - inside) * 20.0 * th.cos()
    };
    let simpson = |t0: f64, t1: f64| {
        let n = 4000;
        let h = (t1 - t0) / n as f64;
        let mut s = f(t0) + f(t1);
        for k in 1..n {
            s += f(t0 + h * k as f64) * if k % 2 == 1 { 4.0 } else { 2.0 };
        }
        s * h / 3.0
    };
    let th = |z: f64| ((z - 23.0) / 20.0).asin();
    simpson(th(12.0), th(foot_z)) + simpson(th(foot_z), FRAC_PI_2)
}

/// The shaft with its R2 top round and a passage `P`, a cylinder of radius 20
/// along the radial direction `psi`, its axis at `z = 23 − delta` from `x = 15`
/// to `55`: its top reaches the round's contact circle on the hub (z = 43) at
/// one point.
fn passage_touching_the_top_round(psi: f64, delta: f64) -> Solid {
    let s = shaft();
    let e = (0..s.edges.len())
        .find(|&e| {
            let ed = &s.edges[e];
            let p = ed.eval(0.5 * (ed.t0 + ed.t1));
            !ed.seam && (p.z - 45.0).abs() < 1e-9 && (p.x.hypot(p.y) - 30.0).abs() < 1e-9
        })
        .unwrap();
    let s = crate::fillet::fillet(&s, &[e], 2.0).unwrap().solid;
    let dir = DVec3::new(psi.cos(), psi.sin(), 0.0);
    let frame = Frame {
        origin: dir * 15.0 + DVec3::Z * (23.0 - delta),
        x: DVec3::Z.cross(dir),
        y: DVec3::Z,
        z: dir,
    };
    let p = make_cylinder(&frame, 20.0, 40.0).unwrap();
    match crate::boolean::unite(&s, &p).unwrap() {
        BooleanResult::Solid { solid, .. } => solid,
        other => panic!("one solid expected: {other:?}"),
    }
}

/// A draft after a fillet. The passage touches the tangent edge between the hub
/// and its top round; drafting the hub moves the contact up (to z ≈ 43.035), so
/// the touch opens and the hub closes between the passage and the round.
#[test]
fn a_draft_opens_a_passage_touching_the_top_round() {
    let a = 1f64.to_radians();
    let expected = drafted_shaft_with_top_round(a, 12.0, Some(2.0)) + passage_outside(a);
    for (psi, delta) in [(0.02f64, 0.0), (0.6, 0.0), (0.02, 2.5e-7)] {
        let s = passage_touching_the_top_round(psi, delta);
        let hub = hub(&s);
        let faces = tangent_closure_to_draft(&s, &[hub], &[], DVec3::Z);
        assert_eq!(faces.len(), 3, "the hub and both rounds: {faces:?}");
        let r = draft(&s, &DraftSpec::new(faces, a, level(12.0)))
            .unwrap_or_else(|e| panic!("psi {psi} delta {delta}: {e}"));
        close(valid(&r), expected, 1e-7);
    }
}

/// A pad with a closed spline outline, 20 high.
fn styled_pad() -> Solid {
    use crate::profile::{find_loops, regions, Curve2};
    let outline = Curve2::Spline {
        points: [
            (8.0, 6.0),
            (42.0, 3.0),
            (63.0, 19.0),
            (47.0, 36.0),
            (12.0, 35.0),
        ]
        .map(|(x, y)| DVec2::new(x, y))
        .to_vec(),
        closed: true,
        start_tangent: None,
        end_tangent: None,
        shape: Default::default(),
    };
    let regions = regions(&find_loops(&[outline], 1e-6));
    crate::prism::prism(&Plane::XY, &regions, 0.0, 20.0).0
}

#[test]
fn a_spline_wall_leans_in_along_its_normals() {
    let s = styled_pad();
    let wall = (0..s.faces.len())
        .find(|&f| matches!(s.faces[f].surface, Surface::Extrusion(_)))
        .unwrap();
    let props = solid_properties(&s).unwrap();
    let area = props.volume / 20.0;
    let around = (props.area - 2.0 * area) / 20.0;
    // The section at height h is the curve parallel to the outline at
    // d = h tan(a): its area is A - L d + pi d^2. Integrated from the
    // neutral plane over a height h:
    let a = 3f64.to_radians();
    let over = |h: f64, t: f64| area * h - around * t * h * h / 2.0 + PI * t * t * h * h * h / 3.0;
    for sign in [1.0, -1.0] {
        let spec = DraftSpec::new(vec![wall], sign * a, level(0.0));
        let r = draft(&s, &spec).unwrap();
        close(valid(&r), over(20.0, sign * a.tan()), 1e-6);
    }
    // Both sides of a parting plane that is the neutral one.
    let spec = DraftSpec::new(vec![wall], a, level(8.0))
        .with_parting(level(8.0))
        .with_both_sides(true);
    let r = draft(&s, &spec).unwrap();
    close(valid(&r), over(12.0, a.tan()) + over(8.0, a.tan()), 1e-6);
}
