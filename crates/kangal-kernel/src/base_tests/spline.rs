// SPDX-License-Identifier: AGPL-3.0-or-later
//! Solids with extruded spline faces: prisms of profiles with splines and
//! booleans with planar solids (docs/design/spline.md).

use crate::boolean::{intersect, subtract, unite, BooleanResult};
use crate::brep::Solid;
use crate::check::{check_solid, check_solid_deep};
use crate::geom::{Frame, Plane};
use crate::measure::solid_properties;
use crate::primitive::make_box;
use crate::prism::prism;
use crate::profile::{area, find_loops, regions, Curve2};
use crate::surface::Surface;
use crate::tess::tessellate;
use crate::testing::assert_watertight;
use glam::{DVec2, DVec3};

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

/// A closed spline blob around (20, 10), inside the box 0..40 × 0..20.
fn blob() -> Curve2 {
    Curve2::Spline {
        points: vec![
            v(8.0, 6.0),
            v(22.0, 3.0),
            v(33.0, 9.0),
            v(27.0, 16.0),
            v(12.0, 15.0),
        ],
        closed: true,
        start_tangent: None,
        end_tangent: None,
        shape: Default::default(),
    }
}

/// A "D": an open spline bulging to the right, closed by a straight line.
fn d_shape() -> Vec<Curve2> {
    vec![
        Curve2::Spline {
            points: vec![v(0.0, 0.0), v(12.0, 4.0), v(14.0, 12.0), v(0.0, 18.0)],
            closed: false,
            start_tangent: None,
            end_tangent: None,
            shape: Default::default(),
        },
        Curve2::Line {
            a: v(0.0, 18.0),
            b: v(0.0, 0.0),
        },
    ]
}

/// The area of the profile from a very fine polygon of its curves.
fn fine_area(curves: &[Curve2]) -> f64 {
    let mut pts: Vec<DVec2> = Vec::new();
    for c in curves {
        match c.spline_curve() {
            Some(s) => {
                let [a, b] = s.domain();
                let n = 200_000;
                pts.extend((0..n).map(|k| s.eval(a + (b - a) * k as f64 / n as f64)));
            }
            None => {
                if let Curve2::Line { a, .. } = c {
                    pts.push(*a);
                }
            }
        }
    }
    area(&pts).abs()
}

fn valid(s: &Solid) -> f64 {
    assert_eq!(check_solid(s), Ok(()));
    assert_eq!(check_solid_deep(s), Ok(()));
    assert!(s.is_closed());
    assert_watertight(&tessellate(s));
    let props = solid_properties(s).expect("properties");
    let mesh = tessellate(s).volume();
    // The display mesh is only a coarse check of the exact measure.
    assert!(
        (mesh - props.volume).abs() <= 2e-3 * props.volume,
        "mesh {mesh} exact {}",
        props.volume
    );
    props.volume
}

fn solid_of(r: BooleanResult) -> Solid {
    match r {
        BooleanResult::Solid { solid, .. } => solid,
        BooleanResult::Empty => panic!("empty result"),
    }
}

fn spline_prism(curves: &[Curve2], h0: f64, h1: f64) -> Solid {
    let regs = regions(&find_loops(curves, 1e-6));
    assert_eq!(regs.len(), 1);
    prism(&Plane::XY, &regs, h0, h1).0
}

fn block() -> Solid {
    make_box(&Frame::WORLD, 40.0, 20.0, 10.0).unwrap()
}

#[test]
fn closed_spline_prism_volume_is_exact() {
    let c = [blob()];
    let s = spline_prism(&c, 0.0, 7.0);
    // Caps, one side face with a seam.
    assert_eq!(s.faces.len(), 3);
    assert!(s
        .faces
        .iter()
        .any(|f| matches!(f.surface, Surface::Extrusion(_))));
    let loops = find_loops(&c, 1e-6);
    let exact = loops[0].exact_area();
    assert!((exact - fine_area(&c)).abs() < 1e-6 * exact, "{exact}");
    let vol = valid(&s);
    assert!(
        (vol - 7.0 * exact).abs() < 1e-7 * vol,
        "{vol} vs {}",
        7.0 * exact
    );
}

#[test]
fn open_spline_and_line_prism_volume_is_exact() {
    let c = d_shape();
    let s = spline_prism(&c, -2.0, 3.0);
    assert_eq!(s.faces.len(), 4);
    let exact = find_loops(&c, 1e-6)[0].exact_area();
    assert!((exact - fine_area(&c)).abs() < 1e-6 * exact);
    let vol = valid(&s);
    assert!((vol - 5.0 * exact).abs() < 1e-7 * vol);
}

#[test]
fn pocket_through_a_block() {
    let c = [blob()];
    let tool = spline_prism(&c, -5.0, 15.0);
    let r = solid_of(subtract(&block(), &tool).unwrap());
    let area = find_loops(&c, 1e-6)[0].exact_area();
    let vol = valid(&r);
    let want = 40.0 * 20.0 * 10.0 - 10.0 * area;
    assert!((vol - want).abs() < 1e-7 * want, "{vol} vs {want}");
}

#[test]
fn blind_pocket_into_a_block() {
    let c = [blob()];
    let tool = spline_prism(&c, 4.0, 15.0);
    let r = solid_of(subtract(&block(), &tool).unwrap());
    let area = find_loops(&c, 1e-6)[0].exact_area();
    let vol = valid(&r);
    let want = 40.0 * 20.0 * 10.0 - 6.0 * area;
    assert!((vol - want).abs() < 1e-7 * want, "{vol} vs {want}");
}

#[test]
fn pad_onto_the_top_face() {
    let c = [blob()];
    let pad = spline_prism(&c, 10.0, 18.0);
    let r = solid_of(unite(&block(), &pad).unwrap());
    let area = find_loops(&c, 1e-6)[0].exact_area();
    let vol = valid(&r);
    let want = 40.0 * 20.0 * 10.0 + 8.0 * area;
    assert!((vol - want).abs() < 1e-7 * want, "{vol} vs {want}");
}

#[test]
fn spline_prism_across_the_block_sides() {
    // The D crosses the block's side faces (x = 0): unite, subtract and
    // intersect agree with each other.
    let c: Vec<Curve2> = d_shape()
        .into_iter()
        .map(|c| match c {
            Curve2::Spline { points, .. } => Curve2::Spline {
                points: points.iter().map(|p| *p + v(-6.0, 1.0)).collect(),
                closed: false,
                start_tangent: None,
                end_tangent: None,
                shape: Default::default(),
            },
            Curve2::Line { a, b } => Curve2::Line {
                a: a + v(-6.0, 1.0),
                b: b + v(-6.0, 1.0),
            },
            other => other,
        })
        .collect();
    let tool = spline_prism(&c, 3.0, 14.0);
    let (a, b) = (valid(&block()), valid(&tool));
    let u = valid(&solid_of(unite(&block(), &tool).unwrap()));
    let d = valid(&solid_of(subtract(&block(), &tool).unwrap()));
    let i = valid(&solid_of(intersect(&block(), &tool).unwrap()));
    assert!((u - (a + b - i)).abs() < 1e-6 * u, "{u} {a} {b} {i}");
    assert!((d - (a - i)).abs() < 1e-6 * a, "{d} {a} {i}");
    assert!(i > 0.0 && i < b);
}

#[test]
fn mirrored_spline_prism_stays_valid() {
    let s = spline_prism(&[blob()], 0.0, 5.0);
    let m = s.transformed(&crate::transform::Transform::mirror(&Plane {
        origin: DVec3::ZERO,
        x: DVec3::Y,
        y: DVec3::Z,
    }));
    let (a, b) = (valid(&s), valid(&m));
    assert!((a - b).abs() < 1e-9 * a);
}

// ---- extruded spline faces against surfaces without a closed form ----
//
// A cam plate (the blob extruded 0..12) machined by tools that meet its
// spline side in general position: no closed form, so the side's exact
// B-spline form is intersected by the general method.

fn cam_plate() -> Solid {
    spline_prism(&[blob()], 0.0, 12.0)
}

/// Unite, subtract and intersect of `a` and `b`, each valid, and the
/// volumes consistent; returns the common volume (positive: the tool
/// really meets the plate).
fn identities(a: &Solid, b: &Solid) -> f64 {
    // A deep-checked, closed, watertight solid; its exact volume (the
    // display mesh of a small ball or torus is too coarse for `valid`).
    let ok = |s: &Solid| {
        assert_eq!(check_solid(s), Ok(()));
        assert_eq!(check_solid_deep(s), Ok(()));
        assert!(s.is_closed());
        assert_watertight(&tessellate(s));
        solid_properties(s).expect("properties").volume
    };
    let (va, vb) = (ok(a), ok(b));
    let u = ok(&solid_of(unite(a, b).expect("unite")));
    let d = ok(&solid_of(subtract(a, b).expect("subtract")));
    let i = ok(&solid_of(intersect(a, b).expect("intersect")));
    assert!((u - (va + vb - i)).abs() < 1e-5 * u, "{u} {va} {vb} {i}");
    assert!((d - (va - i)).abs() < 1e-5 * va, "{d} {va} {i}");
    assert!(i > 1e-3 * vb && i < vb, "{i} of {vb}");
    i
}

fn frame(origin: DVec3, z: DVec3) -> Frame {
    let hint = if z.cross(DVec3::Z).length() > 0.5 {
        DVec3::Z
    } else {
        DVec3::X
    };
    Frame::new(origin, z, hint).unwrap()
}

#[test]
fn cross_hole_through_a_spline_side() {
    // A horizontal hole d 5 drilled along x through the plate's thickness
    // middle (the cylinder across the extrusion direction).
    let hole =
        crate::primitive::make_cylinder(&frame(DVec3::new(-5.0, 9.0, 6.0), DVec3::X), 2.5, 50.0)
            .unwrap();
    let plate = cam_plate();
    identities(&plate, &hole);
    // The common part is the hole inside the blob: its length is the
    // chord of the blob at y = 9 (two side crossings), a bit less at the
    // hole's top and bottom; compare with that chord.
    let i = valid(&solid_of(intersect(&plate, &hole).unwrap()));
    let chord = blob_chord(9.0);
    let cyl = std::f64::consts::PI * 2.5 * 2.5;
    assert!((i / cyl - chord).abs() < 1.0, "{} vs {chord}", i / cyl);
}

/// The length of the blob's chord along x at height `y` (fine samples).
fn blob_chord(y: f64) -> f64 {
    let c = blob();
    let s = c.spline_curve().unwrap();
    let [a, b] = s.domain();
    let n = 20_000;
    let mut xs = Vec::new();
    for k in 0..n {
        let (p, q) = (
            s.eval(a + (b - a) * k as f64 / n as f64),
            s.eval(a + (b - a) * (k + 1) as f64 / n as f64),
        );
        if (p.y - y) * (q.y - y) < 0.0 {
            xs.push(p.x + (q.x - p.x) * (y - p.y) / (q.y - p.y));
        }
    }
    assert_eq!(xs.len(), 2);
    (xs[0] - xs[1]).abs()
}

#[test]
fn oblique_hole_through_a_spline_side() {
    // A hole d 4 tilted 30 degrees from x in the plate's plane and 20
    // degrees up out of it.
    let dir = DVec3::new(30f64.to_radians().cos(), 30f64.to_radians().sin(), 0.36).normalize();
    let start = DVec3::new(20.0, 10.0, 6.0) - dir * 30.0;
    let hole = crate::primitive::make_cylinder(&frame(start, dir), 2.0, 60.0).unwrap();
    identities(&cam_plate(), &hole);
}

#[test]
fn ball_dimple_on_a_spline_side() {
    // A ball r 4 centred on the side face at mid-height: a spherical dimple.
    let s = blob().spline_curve().unwrap();
    let [a, b] = s.domain();
    let q = s.eval(a + 0.3 * (b - a));
    let ball =
        crate::primitive::make_sphere(&frame(DVec3::new(q.x, q.y, 6.0), DVec3::Z), 4.0).unwrap();
    let i = identities(&cam_plate(), &ball);
    // About half the ball is inside (the side is gently curved).
    let half = 2.0 / 3.0 * std::f64::consts::PI * 64.0;
    assert!((i - half).abs() < 0.2 * half, "{i} vs {half}");
}

#[test]
fn countersink_cone_into_a_spline_side() {
    // A cone (r 5 to 1 over 8) pointing into the side along -y.
    let s = blob().spline_curve().unwrap();
    let [a, b] = s.domain();
    let q = s.eval(a + 0.55 * (b - a));
    let tip = DVec3::new(q.x, q.y, 6.0);
    let cone = crate::primitive::make_cone(&frame(tip + DVec3::Y * 4.0, -DVec3::Y), 5.0, 1.0, 8.0)
        .unwrap();
    identities(&cam_plate(), &cone);
}

#[test]
fn o_ring_torus_across_a_spline_side() {
    // A torus around the plate's z axis (parallel to the extrusion, but
    // still no closed form) whose tube cuts the side all round.
    let torus =
        crate::primitive::make_torus(&frame(DVec3::new(20.0, 10.0, 6.0), DVec3::Z), 9.0, 2.0)
            .unwrap();
    identities(&cam_plate(), &torus);
}

#[test]
fn spline_slot_milled_across_a_spline_plate() {
    // A second spline profile in the zx plane, extruded along y across the
    // plate: two extruded spline faces in different directions.
    let profile = Curve2::Spline {
        points: vec![v(10.0, 8.0), v(18.0, 15.0), v(26.0, 9.0), v(19.0, 4.0)],
        closed: true,
        start_tangent: None,
        end_tangent: None,
        shape: Default::default(),
    };
    let regs = regions(&find_loops(&[profile], 1e-6));
    let zx = Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Z,
    };
    // The zx plane's normal is -y: extrude from y = 25 down to y = -5.
    let tool = prism(&zx, &regs, -25.0, 5.0).0;
    identities(&cam_plate(), &tool);
}
