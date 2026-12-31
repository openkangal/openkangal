// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the depth options (docs/design/gsd-depth.md): lofts along a
//! spine and sweeps with an implicit profile. Shapes and continuity are
//! measured on the finished faces.

use super::*;
use crate::body::surface_patch;
use crate::check::check_sheet;
use crate::gsd_ops::support_normal;
use crate::surface::{Cylinder, Sphere};
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, FRAC_PI_6, PI, TAU};

pub(super) fn frame() -> crate::geom::Frame {
    crate::geom::Frame {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Y,
        z: DVec3::Z,
    }
}

pub(super) fn line(a: DVec3, b: DVec3) -> BsplineCurve {
    BsplineCurve::bezier(vec![a, b], None).unwrap()
}

pub(super) fn arc(o: DVec3, x: DVec3, y: DVec3, r: f64, from: f64, to: f64) -> BsplineCurve {
    BsplineCurve::circle_arc(o, x, y, r, from, to).unwrap()
}

pub(super) fn open(curves: Vec<BsplineCurve>) -> Chain {
    Chain {
        curves,
        closed: false,
    }
}

pub(super) fn round(curves: Vec<BsplineCurve>) -> Chain {
    Chain {
        curves,
        closed: true,
    }
}

pub(super) fn section(chain: Chain) -> SectionInput {
    SectionInput {
        chain,
        closing: None,
        reversed: false,
    }
}

/// Points inside every face of a sheet of whole patches.
pub(super) fn inside(s: &Solid, n: usize) -> Vec<DVec3> {
    let mut out = Vec::new();
    for f in &s.faces {
        let Surface::Bspline(b) = &f.surface else {
            panic!("a patch");
        };
        let [[ua, ub], [va, vb]] = b.domain();
        for i in 0..=n {
            for j in 0..=n {
                out.push(b.eval(DVec2::new(
                    ua + (ub - ua) * i as f64 / n as f64,
                    va + (vb - va) * j as f64 / n as f64,
                )));
            }
        }
    }
    out
}

pub(super) fn off(s: &Solid, p: DVec3) -> f64 {
    support_normal(s, p).unwrap().1
}

/// The angle between the tangent planes of two sheets at `p`.
pub(super) fn angle(a: &Solid, b: &Solid, p: DVec3) -> f64 {
    let (m, n) = (
        support_normal(a, p).unwrap().0,
        support_normal(b, p).unwrap().0,
    );
    m.angle_between(n).min(m.angle_between(-n))
}

/// The wall of the cylinder of radius `r` about z between two heights.
pub(super) fn wall(r: f64, from: f64, to: f64) -> Solid {
    let s = Surface::Cylinder(Cylinder {
        frame: frame(),
        radius: r,
    });
    surface_patch(&s, [0.0, TAU], [from, to]).unwrap()
}

/// The quarter bend of radius 50 in the xz plane.
fn bend() -> Chain {
    open(vec![arc(
        DVec3::new(50.0, 0.0, 0.0),
        -DVec3::X,
        DVec3::Z,
        50.0,
        0.0,
        FRAC_PI_2,
    )])
}

/// The circle of radius `r` square to the bend at the angle `a`.
fn ring_on_bend(a: f64, r: f64) -> Chain {
    let out = DVec3::new(-a.cos(), 0.0, a.sin());
    round(vec![arc(
        DVec3::new(50.0, 0.0, 0.0) + out * 50.0,
        out,
        DVec3::Y,
        r,
        0.0,
        TAU,
    )])
}

#[test]
fn a_loft_along_a_bend_is_the_pipe_and_runs_on_to_its_ends() {
    for past in [false, true] {
        let opts = MultiOptions {
            spine: Some(bend()),
            past_start: past,
            past_end: past,
            ..MultiOptions::default()
        };
        let sections = [
            section(ring_on_bend(0.3, 8.0)),
            section(ring_on_bend(1.2, 8.0)),
        ];
        let s = multi_sections_with(&sections, Coupling::Ratio, &opts).unwrap();
        assert_eq!(check_sheet(&s), Ok(()));
        let (mut lo, mut hi) = (f64::INFINITY, 0.0f64);
        for p in inside(&s, 12) {
            let q = p - DVec3::new(50.0, 0.0, 0.0);
            let a = q.z.atan2(-q.x);
            let out = DVec3::new(-a.cos(), 0.0, a.sin());
            assert!(
                (q - out * 50.0).length() - 8.0 < 3e-4,
                "off the pipe at {p}"
            );
            assert!(
                (q - out * 50.0).length() - 8.0 > -3e-4,
                "off the pipe at {p}"
            );
            lo = lo.min(a);
            hi = hi.max(a);
        }
        let (from, to) = if past { (0.0, FRAC_PI_2) } else { (0.3, 1.2) };
        assert!(
            (lo - from).abs() < 1e-6 && (hi - to).abs() < 1e-6,
            "{lo} {hi}"
        );
    }
}

#[test]
fn a_spine_that_misses_a_section_or_runs_across_is_refused() {
    let s = |z: f64| {
        section(round(vec![arc(
            DVec3::new(0.0, 0.0, z),
            DVec3::X,
            DVec3::Y,
            5.0,
            0.0,
            TAU,
        )]))
    };
    let with = |spine: BsplineCurve| MultiOptions {
        spine: Some(open(vec![spine])),
        ..MultiOptions::default()
    };
    let short = with(line(DVec3::ZERO, DVec3::new(0.0, 0.0, 10.0)));
    assert_eq!(
        multi_sections_with(&[s(0.0), s(20.0)], Coupling::Ratio, &short).err(),
        Some(SurfError::SpineMiss { section: 1 })
    );
    // Run the other way the spine is as good.
    let back = with(line(DVec3::new(0.0, 0.0, 30.0), DVec3::new(0.0, 0.0, -5.0)));
    let made = multi_sections_with(&[s(0.0), s(20.0)], Coupling::Ratio, &back).unwrap();
    assert_eq!(check_sheet(&made), Ok(()));
    // An open end with nothing to say how far.
    let loose = MultiOptions {
        past_end: true,
        ..MultiOptions::default()
    };
    assert_eq!(
        multi_sections_with(&[s(0.0), s(20.0)], Coupling::Ratio, &loose).err(),
        Some(SurfError::NoLimit)
    );
}

/// A mirror stalk: rings of 12, 9 and 7 along a bent spine, the first on a
/// cylinder it leaves tangent, a guide on its back tangent to it too.
#[test]
fn a_loft_leaves_its_support_tangent_with_a_spine_and_a_guide() {
    let ring = |z: f64, x: f64, r: f64| {
        section(round(vec![arc(
            DVec3::new(x, 0.0, z),
            DVec3::X,
            DVec3::Y,
            r,
            0.0,
            TAU,
        )]))
    };
    let sections = [
        ring(0.0, 0.0, 12.0),
        ring(25.0, 1.0, 9.0),
        ring(50.0, 4.0, 7.0),
    ];
    let support = wall(12.0, -10.0, 0.0);
    let guide = BsplineCurve::interpolate(
        &[
            DVec3::new(12.0, 0.0, 0.0),
            DVec3::new(10.0, 0.0, 25.0),
            DVec3::new(11.0, 0.0, 50.0),
        ],
        &Interpolation {
            start_tangent: Some(DVec3::Z),
            ..Default::default()
        },
    )
    .unwrap();
    for guides in [Vec::new(), vec![open(vec![guide.clone()])]] {
        let opts = MultiOptions {
            start_support: Some(support.faces[0].surface.clone()),
            guides: guides.clone(),
            spine: Some(open(vec![BsplineCurve::interpolate(
                &[
                    DVec3::ZERO,
                    DVec3::new(1.0, 0.0, 25.0),
                    DVec3::new(4.0, 0.0, 50.0),
                ],
                &Interpolation {
                    start_tangent: Some(DVec3::Z),
                    ..Default::default()
                },
            )
            .unwrap()])),
            ..MultiOptions::default()
        };
        let s = multi_sections_with(&sections, Coupling::Ratio, &opts).unwrap();
        assert_eq!(check_sheet(&s), Ok(()));
        for k in 0..64 {
            let a = TAU * f64::from(k) / 64.0;
            let p = DVec3::new(12.0 * a.cos(), 12.0 * a.sin(), 0.0);
            assert!(off(&s, p) < 1e-6);
            let x = angle(&s, &support, p).to_degrees();
            assert!(x < 0.05, "{x} degrees at {a}, {} guides", guides.len());
        }
        for g in &guides {
            for k in 0..=40 {
                let p = chain_point(g, f64::from(k) / 40.0);
                assert!(off(&s, p) < 5e-4, "off the guide: {}", off(&s, p));
            }
        }
    }
}

fn chain_point(c: &Chain, x: f64) -> DVec3 {
    let [a, b] = c.curves[0].domain();
    c.curves[0].eval(a + (b - a) * x)
}

#[test]
fn guides_longer_than_the_sections_carry_the_ends() {
    let row = |z: f64| {
        section(open(vec![line(
            DVec3::new(0.0, 0.0, z),
            DVec3::new(20.0, 0.0, z),
        )]))
    };
    let guide =
        |x: f64, to: f64| open(vec![line(DVec3::new(x, 0.0, -5.0), DVec3::new(x, 0.0, to))]);
    let opts = MultiOptions {
        guides: vec![guide(0.0, 40.0), guide(20.0, 33.0)],
        past_end: true,
        ..MultiOptions::default()
    };
    let s = multi_sections_with(&[row(0.0), row(20.0)], Coupling::Ratio, &opts).unwrap();
    assert_eq!(check_sheet(&s), Ok(()));
    let z: Vec<f64> = s.vertices.iter().map(|p| p.z).collect();
    let (lo, hi) = (
        z.iter().copied().fold(f64::INFINITY, f64::min),
        z.iter().copied().fold(0.0, f64::max),
    );
    // From the first section to where the shorter guide ends.
    assert!(lo.abs() < 1e-6 && (hi - 33.0).abs() < 1e-4, "{lo} to {hi}");
}

/// A point of one ring coupled by hand to a point 40 degrees on on the
/// other: the straight line between them lies in the surface, the surface has
/// no crease along it, and couplings that cross are refused.
#[test]
fn a_coupling_by_hand_joins_its_points_without_a_crease() {
    let at = |r: f64, z: f64, a: f64| DVec3::new(r * a.cos(), r * a.sin(), z);
    let ring = |r: f64, z: f64| {
        section(round(vec![arc(
            DVec3::new(0.0, 0.0, z),
            DVec3::X,
            DVec3::Y,
            r,
            0.0,
            TAU,
        )]))
    };
    let sections = [ring(10.0, 0.0), ring(6.0, 20.0)];
    let turn = 40f64.to_radians();
    let couplings = vec![
        vec![at(10.0, 0.0, 1.0), at(6.0, 20.0, 1.0 + turn)],
        vec![at(10.0, 0.0, 3.0), at(6.0, 20.0, 3.0)],
    ];
    let opts = MultiOptions {
        couplings: couplings.clone(),
        ..MultiOptions::default()
    };
    let s = multi_sections_with(&sections, Coupling::Ratio, &opts).unwrap();
    assert_eq!(check_sheet(&s), Ok(()));
    assert_eq!(s.faces.len(), 2, "no face more for a coupling");
    for c in &couplings {
        for k in 0..=10 {
            let p = c[0].lerp(c[1], f64::from(k) / 10.0);
            assert!(off(&s, p) < 5e-4, "off the coupling: {}", off(&s, p));
            // No crease: the normals either side agree.
            let side = DVec3::Z.cross(p).normalize() * 0.02;
            let (a, b) = (
                support_normal(&s, p + side).unwrap().0,
                support_normal(&s, p - side).unwrap().0,
            );
            assert!(a.angle_between(b).to_degrees() < 1.0);
        }
    }
    let crossed = MultiOptions {
        couplings: vec![
            vec![at(10.0, 0.0, 1.0), at(6.0, 20.0, 2.5)],
            vec![at(10.0, 0.0, 2.0), at(6.0, 20.0, 1.5)],
        ],
        ..MultiOptions::default()
    };
    assert!(matches!(
        multi_sections_with(&sections, Coupling::Ratio, &crossed),
        Err(SurfError::CouplingOrder { .. })
    ));
    let astray = MultiOptions {
        couplings: vec![vec![at(10.0, 0.0, 1.0), DVec3::ZERO]],
        ..MultiOptions::default()
    };
    assert_eq!(
        multi_sections_with(&sections, Coupling::Ratio, &astray).err(),
        Some(SurfError::CouplingOff {
            coupling: 0,
            section: 1
        })
    );
}

fn straight(x: f64, y: f64) -> Chain {
    open(vec![line(DVec3::new(x, y, 0.0), DVec3::new(x, y, 40.0))])
}

#[test]
fn line_sweeps_take_a_middle_a_surface_a_curve_and_a_tangent_surface() {
    let zero = Value::default();
    let guide = straight(20.0, 0.0);
    let middle = straight(20.0, 6.0);
    let shape = LineShape::LimitMiddle { middle: &middle };
    let s = sweep_line_shape(&guide, None, &shape, &zero, &zero, 0).unwrap();
    assert_eq!(check_sheet(&s), Ok(()));
    let far = inside(&s, 4).iter().map(|p| p.y).fold(0.0, f64::max);
    assert!((far - 12.0).abs() < 1e-6, "as far beyond the middle: {far}");
    // A fin on a cylinder leaning out by a law from 90 to 30 degrees, its
    // height from 5 to 9.
    let drum = wall(20.0, 0.0, 40.0);
    let lean = Value::Law(std::sync::Arc::new(|x: f64| FRAC_PI_2 - PI / 3.0 * x * x));
    let shape = LineShape::ReferenceSurface {
        support: &drum,
        angle: lean,
    };
    let s = sweep_line_shape(&guide, None, &shape, &Value::Linear(5.0, 9.0), &zero, 0).unwrap();
    assert_eq!(check_sheet(&s), Ok(()));
    for p in inside(&s, 10) {
        let x = p.z / 40.0;
        let (lean, tall) = (FRAC_PI_2 - PI / 3.0 * x * x, 5.0 + 4.0 * x);
        let d = DVec2::new(p.x - 20.0, p.y);
        assert!(d.length() < tall + 1e-3, "no taller than the law: {p}");
        if d.length() > 1e-3 {
            assert!((d.x / d.length() - lean.sin()).abs() < 1e-3, "leaning: {p}");
        }
    }
    let shape = LineShape::ReferenceCurve {
        curve: &middle,
        angle: Value::Constant(FRAC_PI_6),
    };
    let s = sweep_line_shape(&guide, None, &shape, &Value::Constant(10.0), &zero, 0).unwrap();
    assert!(inside(&s, 4)
        .iter()
        .all(|p| (p.x - 20.0).abs() <= 5.0 + 1e-6 && p.y < 10.0 * FRAC_PI_6.cos() + 1e-6));
    // From a line outside the drum to where it touches it, either side.
    let outside = straight(50.0, 0.0);
    for side in [0, 1] {
        let shape = LineShape::TangencySurface { support: &drum };
        let s = sweep_line_shape(&outside, None, &shape, &zero, &zero, side).unwrap();
        assert_eq!(check_sheet(&s), Ok(()));
        for k in 0..=8 {
            let y = (1.0 - 0.16f64).sqrt() * 20.0;
            let sign = if s.vertices.iter().any(|p| p.y > 1.0) {
                1.0
            } else {
                -1.0
            };
            let p = DVec3::new(8.0, y * sign, 40.0 * f64::from(k) / 8.0);
            assert!(off(&s, p) < 5e-4, "reaches the drum: {}", off(&s, p));
            assert!(angle(&s, &drum, p).to_degrees() < 0.01);
        }
    }
}

#[test]
fn circle_sweeps_take_a_radius_two_angles_and_tangent_surfaces() {
    let (a, b) = (straight(20.0, 0.0), straight(20.0, 12.0));
    let law = Value::Law(std::sync::Arc::new(|x: f64| 8.0 + 3.0 * (PI * x).sin()));
    for solution in 0..4 {
        let shape = CircleShape::TwoGuidesRadius {
            second: &b,
            radius: law.clone(),
        };
        let s = sweep_circle_shape(&a, None, &shape, solution).unwrap();
        assert_eq!(check_sheet(&s), Ok(()));
        let side = if solution % 2 == 0 { -1.0 } else { 1.0 };
        for p in inside(&s, 10) {
            let r = 8.0 + 3.0 * (PI * p.z / 40.0).sin();
            let o = DVec2::new(20.0 + side * (r * r - 36.0).sqrt(), 6.0);
            let d = DVec2::new(p.x, p.y).distance(o);
            assert!((d - r).abs() < 5e-4, "solution {solution}: {d} for {r}");
        }
        let wide = inside(&s, 10).iter().any(|p| p.y > 12.5);
        assert_eq!(wide, solution >= 2, "the rest of the circle");
    }
    let tight = CircleShape::TwoGuidesRadius {
        second: &b,
        radius: Value::Constant(5.0),
    };
    assert!(matches!(
        sweep_circle_shape(&a, None, &tight, 0),
        Err(SurfError::NoShape { .. })
    ));
    let shape = CircleShape::CenterAngles {
        reference: &b,
        start: Value::Constant(0.0),
        end: Value::Constant(TAU),
    };
    let s = sweep_circle_shape(&a, None, &shape, 0).unwrap();
    assert_eq!(check_sheet(&s), Ok(()));
    assert_eq!(s.free_edges().len(), 4, "a whole tube");
    for p in inside(&s, 8) {
        assert!((DVec2::new(p.x - 20.0, p.y).length() - 12.0).abs() < 5e-4);
    }
    // An arc that leaves the drum tangent, and one that lands on it.
    let drum = wall(20.0, 0.0, 40.0);
    let out = straight(30.0, 18.0);
    let shape = CircleShape::TangentGuide {
        support: &drum,
        second: &out,
    };
    let s = sweep_circle_shape(&a, None, &shape, 0).unwrap();
    assert_eq!(check_sheet(&s), Ok(()));
    for k in 0..=8 {
        let p = DVec3::new(20.0, 0.0, 40.0 * f64::from(k) / 8.0);
        assert!(angle(&s, &drum, p).to_degrees() < 0.02);
        assert!(off(&s, DVec3::new(30.0, 18.0, p.z)) < 1e-4);
    }
    let shape = CircleShape::GuideTangency {
        support: &drum,
        radius: Value::Constant(15.0),
    };
    let s = sweep_circle_shape(&out, None, &shape, 0).unwrap();
    assert_eq!(check_sheet(&s), Ok(()));
    let touch: Vec<DVec3> = s
        .vertices
        .iter()
        .copied()
        .filter(|p| (DVec2::new(p.x, p.y).length() - 20.0).abs() < 1e-4)
        .collect();
    assert_eq!(touch.len(), 2, "two corners on the drum");
    for p in touch {
        assert!(angle(&s, &drum, p).to_degrees() < 0.02);
    }
}

/// Conics between the walls of two drums: the ways of giving five
/// conditions agree on one ellipse, the parameter 0.5 is a parabola.
#[test]
fn conic_sweeps_follow_their_guides_and_tangencies() {
    // The quarter of an ellipse (30, 20) from (30, 0) to (0, 20), tangent to
    // the planes x = 30 and y = 20.
    let at = |t: f64| straight(30.0 * t.cos(), 20.0 * t.sin());
    let plane = |o: DVec3, x: DVec3| {
        surface_patch(
            &Surface::Plane(Plane {
                origin: o,
                x,
                y: DVec3::Z,
            }),
            [-40.0, 40.0],
            [0.0, 40.0],
        )
        .unwrap()
    };
    let (right, top) = (
        plane(DVec3::new(30.0, 0.0, 0.0), DVec3::Y),
        plane(DVec3::new(0.0, 20.0, 0.0), DVec3::X),
    );
    let hold = |support| {
        Some(Tangency {
            support,
            angle: 0.0,
        })
    };
    let g: Vec<Chain> = (0..5).map(|k| at(FRAC_PI_2 * f64::from(k) / 4.0)).collect();
    let conic = |guides: Vec<usize>, start: bool, end: bool, parameter: f64| ConicSpec {
        guides: guides.into_iter().map(|k| &g[k]).collect(),
        start: if start { hold(&right) } else { None },
        end: if end { hold(&top) } else { None },
        parameter: Value::Constant(parameter),
    };
    // For two guides the parameter of this ellipse: weight cos 45°.
    let w = FRAC_PI_4.cos();
    for spec in [
        conic(vec![0, 4], true, true, w / (1.0 + w)),
        conic(vec![0, 2, 4], true, true, 0.5),
        conic(vec![0, 1, 3, 4], true, false, 0.5),
        conic(vec![0, 1, 2, 3, 4], false, false, 0.5),
    ] {
        let s = sweep_conic(&spec, None).unwrap();
        assert_eq!(check_sheet(&s), Ok(()));
        for p in inside(&s, 10) {
            let e = (p.x / 30.0).powi(2) + (p.y / 20.0).powi(2) - 1.0;
            assert!(e.abs() < 5e-5, "{} guides: {e}", spec.guides.len());
        }
    }
    assert_eq!(
        sweep_conic(&conic(vec![0, 4], true, false, 0.5), None).err(),
        Some(SurfError::ConicSpec)
    );
}

#[test]
fn a_profile_turns_by_a_law_and_a_pipe_swells_by_one() {
    let turn = |x: f64| 0.6 * (TAU * x).sin();
    let law = Value::Law(std::sync::Arc::new(turn));
    let bar = open(vec![line(DVec3::ZERO, DVec3::new(6.0, 0.0, 0.0))]);
    let guide = straight(0.0, 0.0);
    let s = sweep_explicit_law(&bar, &guide, None, &law).unwrap();
    assert_eq!(check_sheet(&s), Ok(()));
    for p in inside(&s, 16) {
        let a = turn(p.z / 40.0);
        let r = DVec2::new(p.x, p.y).length();
        assert!((p.x - r * a.cos()).abs() < 5e-4 && (p.y - r * a.sin()).abs() < 5e-4);
    }
    let radius = |x: f64| 6.0 + 2.0 * (3.0 * TAU * x).cos();
    let s = sweep_pipe_law(&bend(), None, &Value::Law(std::sync::Arc::new(radius))).unwrap();
    assert_eq!(check_sheet(&s), Ok(()));
    for p in inside(&s, 16) {
        let q = p - DVec3::new(50.0, 0.0, 0.0);
        let a = q.z.atan2(-q.x);
        let r = (q - DVec3::new(-a.cos(), 0.0, a.sin()) * 50.0).length();
        assert!((r - radius(a / FRAC_PI_2)).abs() < 5e-4, "{r} at {a}");
    }
    let nothing = Value::Law(std::sync::Arc::new(|x: f64| 1.0 - x));
    assert_eq!(
        sweep_pipe_law(&bend(), None, &nothing).err(),
        Some(SurfError::Radius)
    );
}

/// The sphere a circle through a guide touches: a support curved both ways.
#[test]
fn a_line_sweep_touches_a_sphere_along_a_bent_guide() {
    let ball = surface_patch(
        &Surface::Sphere(Sphere {
            frame: frame(),
            radius: 15.0,
        }),
        [0.0, PI],
        [-1.0, 1.0],
    )
    .unwrap();
    // Round an arc over the ball's front side.
    let guide = open(vec![arc(
        DVec3::new(0.0, 0.0, 0.0),
        DVec3::new(0.0, 1.0, 0.0),
        DVec3::Z,
        40.0,
        -0.2,
        0.2,
    )]);
    let shape = LineShape::TangencySurface { support: &ball };
    let zero = Value::default();
    let s = sweep_line_shape(&guide, None, &shape, &zero, &zero, 0).unwrap();
    assert_eq!(check_sheet(&s), Ok(()));
    let ends: Vec<DVec3> = s
        .vertices
        .iter()
        .copied()
        .filter(|p| (p.length() - 15.0).abs() < 1e-4)
        .collect();
    assert_eq!(ends.len(), 2);
    for p in ends {
        assert!(angle(&s, &ball, p).to_degrees() < 0.02);
    }
}
