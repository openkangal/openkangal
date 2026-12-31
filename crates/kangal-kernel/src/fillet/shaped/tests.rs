// SPDX-License-Identifier: AGPL-3.0-or-later
//! Section shapes and the width of an edge fillet
//! (docs/design/fillet-options.md §2). Volumes are compared with sections
//! integrated here from their own equations, not from the fitted surface.

use super::super::tests::*;
use super::super::*;
use crate::boolean::unite;
use crate::curve::Curve;
use crate::geom::{Frame, Plane};
use crate::primitive::make_cylinder;
use crate::prism::prism;
use crate::profile::{find_loops, regions, Curve2};
use crate::surface::Surface;
use glam::DVec2;
use std::f64::consts::PI;

pub(super) fn shaped(r: f64, shape: SectionShape) -> FilletSpec {
    FilletSpec {
        shape,
        ..FilletSpec::new(r)
    }
}

/// The integral of `f` over `[0, 1]` (Simpson).
pub(super) fn over_unit(f: impl Fn(f64) -> f64) -> f64 {
    let n = 2000;
    let w = |i: usize| match i {
        0 => 1.0,
        i if i == n => 1.0,
        i if i % 2 == 1 => 4.0,
        _ => 2.0,
    };
    (0..=n).map(|i| w(i) * f(i as f64 / n as f64)).sum::<f64>() / (3 * n) as f64
}

/// How far from a flat face at `y = 0` the section between it and the face
/// at `x = 0`, square to it, lies at `x` (contacts at distance `r`), and its
/// speed there: a curve `x(t)`, `y(t)`, `t` in `[0, 1]`, from `(r, 0)`.
fn point(shape: SectionShape, r: f64, t: f64) -> [f64; 2] {
    let s = 1.0 - t;
    match shape {
        SectionShape::Circular => {
            let a = 0.5 * PI * t;
            [r * (1.0 - a.sin()), r * (1.0 - a.cos())]
        }
        // Tangent to both axes, through the shoulder at `1 - rho` of the way.
        SectionShape::Conic(rho) => {
            let w = rho / (1.0 - rho);
            let d = s * s + 2.0 * w * s * t + t * t;
            [r * s * s / d, r * t * t / d]
        }
        // Six control points on the axes: at 1, 1 - h, 1 - 2h of the way.
        SectionShape::Curvature(tension) => {
            let h = 0.5 * tension;
            let half = |s: f64, t: f64| {
                r * (s.powi(5)
                    + 5.0 * s.powi(4) * t * (1.0 - h)
                    + 10.0 * s.powi(3) * t * t * (1.0 - 2.0 * h))
            };
            [half(s, t), half(t, s)]
        }
        SectionShape::Flat => [r * s, r * t],
    }
}

/// What the section takes off a corner, weighted with `f(x)`: the integral
/// of `f(x) y dx` over it.
pub(super) fn taken(shape: SectionShape, r: f64, f: impl Fn(f64) -> f64) -> f64 {
    let h = 1e-6;
    over_unit(|t| {
        let [x, y] = point(shape, r, t);
        let dx = (point(shape, r, t + h)[0] - point(shape, r, t - h)[0]) / (2.0 * h);
        -f(x) * y * dx
    })
}

const SHAPES: [SectionShape; 5] = [
    SectionShape::Conic(0.3),
    SectionShape::Conic(0.5),
    SectionShape::Conic(0.8),
    SectionShape::Curvature(0.5),
    SectionShape::Curvature(0.9),
];

/// The largest curvature the fillet has across its contacts beyond that of
/// the faces beside it.
pub(super) fn curvature_gap(f: &Filleted) -> f64 {
    let s = &f.solid;
    let mut worst: f64 = 0.0;
    for (i, _) in f
        .faces
        .iter()
        .enumerate()
        .filter(|(_, o)| matches!(o, FilletFace::Fillet { .. }))
    {
        for ce in s.faces[i].loops.iter().flatten() {
            let e = &s.edges[ce.edge];
            let other = s.edge_faces(ce.edge).into_iter().find(|&g| g != i);
            let Some(other) = other else { continue };
            for k in 1..8 {
                let t = e.t0 + (e.t1 - e.t0) * k as f64 / 8.0;
                let (p, d) = (e.eval(t), e.curve.d1(t));
                let n = general::foot(&s.faces[i], p).1;
                if n.dot(general::foot(&s.faces[other], p).1) < 0.999 {
                    continue;
                }
                let across = n.cross(d).normalize();
                let [a, b] =
                    [i, other].map(|g| profile::bend(&s.faces[g], p, across).unwrap().curvature);
                worst = worst.max((a - b).abs());
            }
        }
    }
    worst
}

#[test]
fn every_shape_along_a_straight_edge() {
    let s = bx([0.0; 3], [10.0, 8.0, 6.0]);
    let e = edge(&s, [0.0, 0.0, 6.0], [10.0, 0.0, 6.0]);
    for shape in SHAPES {
        let f = fillet_spec(&s, &[e], &shaped(2.0, shape)).unwrap();
        let off = taken(shape, 2.0, |_| 1.0) * 10.0;
        close(exact(&s, &f), 480.0 - off, 1e-9);
        assert_eq!(f.solid.faces.len(), 7);
        assert_eq!(fillets(&f), 1);
        let gap = curvature_gap(&f);
        match shape {
            SectionShape::Curvature(_) => assert!(gap < 1e-6, "{shape:?}: {gap}"),
            _ => assert!(gap > 0.01, "{shape:?}: {gap}"),
        }
    }
    // A larger parameter leaves more of the corner.
    let area = |rho| taken(SectionShape::Conic(rho), 1.0, |_| 1.0);
    assert!(area(0.3) > area(0.5) && area(0.5) > area(0.8));
    // The conic of a quarter circle is the circle's.
    close(area(2f64.sqrt() - 1.0), corner_area(1.0), 1e-9);
}

#[test]
fn every_shape_round_a_rim_and_a_root() {
    let (big, h, r) = (10.0, 8.0, 2.0);
    let s = cyl([0.0; 3], big, h);
    let rim = circle(&s, [0.0, 0.0, h], big);
    let boss = solid_of(unite(
        &bx([-20.0, -20.0, -5.0], [40.0, 40.0, 5.0]),
        &make_cylinder(&Frame::WORLD, big, h).unwrap(),
    ));
    let root = circle(&boss, [0.0; 3], big);
    for shape in SHAPES {
        let f = fillet_spec(&s, &[rim], &shaped(r, shape)).unwrap();
        // The section at `x` from the wall goes round at `big - x`.
        let off = 2.0 * PI * taken(shape, r, |x| big - x);
        close(exact(&s, &f), PI * big * big * h - off, 1e-7);
        assert_eq!(f.solid.faces.len(), 4);
        let g = fillet_spec(&boss, &[root], &shaped(r, shape)).unwrap();
        let on = 2.0 * PI * taken(shape, r, |x| big + x);
        close(exact(&boss, &g), integrated(&boss) + on, 1e-7);
        if let SectionShape::Curvature(_) = shape {
            for f in [&f, &g] {
                let gap = curvature_gap(f);
                assert!(gap < 1e-5, "{shape:?}: {gap}");
            }
        }
    }
}

/// A housing: walls of 60 x 40 with corners of 8.
pub(super) fn housing() -> Solid {
    let s = bx([0.0; 3], [60.0, 40.0, 20.0]);
    let upright: Vec<EdgeId> = [[0.0, 0.0], [60.0, 0.0], [60.0, 40.0], [0.0, 40.0]]
        .iter()
        .map(|p| edge(&s, [p[0], p[1], 0.0], [p[0], p[1], 20.0]))
        .collect();
    fillet(&s, &upright, 8.0).unwrap().solid
}

#[test]
fn every_shape_round_a_housing_with_rounded_corners() {
    let s = housing();
    let rim = edge(&s, [8.0, 0.0, 20.0], [52.0, 0.0, 20.0]);
    for shape in [SectionShape::Conic(0.6), SectionShape::Curvature(0.6)] {
        let f = fillet_spec(&s, &[rim], &shaped(3.0, shape)).unwrap();
        // Straight along 44 and 24 twice, and one turn about the corners.
        let off = 136.0 * taken(shape, 3.0, |_| 1.0) + 2.0 * PI * taken(shape, 3.0, |x| 8.0 - x);
        close(exact(&s, &f), integrated(&s) - off, 1e-7);
        assert_eq!(fillets(&f), 8, "one face per edge");
    }
}

/// A block whose front wall follows a spline and whose top is flat.
pub(super) fn styled_block() -> Solid {
    let line = |a: [f64; 2], b: [f64; 2]| Curve2::Line {
        a: DVec2::from(a),
        b: DVec2::from(b),
    };
    let wall = Curve2::Spline {
        points: [(0.0, 0.0), (20.0, -6.0), (45.0, 4.0), (70.0, 0.0)]
            .map(|(x, y)| DVec2::new(x, y))
            .to_vec(),
        closed: false,
        start_tangent: None,
        end_tangent: None,
        shape: Default::default(),
    };
    let profile = [
        wall,
        line([70.0, 0.0], [70.0, 40.0]),
        line([70.0, 40.0], [0.0, 40.0]),
        line([0.0, 40.0], [0.0, 0.0]),
    ];
    prism(&Plane::XY, &regions(&find_loops(&profile, 1e-6)), 0.0, 20.0).0
}

pub(super) fn styled_edge(s: &Solid) -> EdgeId {
    (0..s.edges.len())
        .find(|&e| {
            matches!(s.edges[e].curve, Curve::Spline(_))
                && (s.vertices[s.edges[e].start].z - 20.0).abs() < 1e-9
        })
        .expect("the wall's edge")
}

#[test]
fn every_shape_along_a_free_form_edge() {
    let s = styled_block();
    let e = styled_edge(&s);
    let whole = integrated(&s);
    let off = |shape| {
        let f = fillet_spec(&s, &[e], &shaped(2.0, shape)).unwrap();
        let v = exact(&s, &f);
        if let SectionShape::Curvature(_) = shape {
            let gap = curvature_gap(&f);
            assert!(gap < 1e-5, "{gap}");
        }
        whole - v
    };
    // What the curve's bends add and take evens out nearly: the length of
    // the wall's edge times the section.
    let edge = &s.edges[e];
    let length: f64 = (0..2000)
        .map(|i| {
            let at = |i: usize| edge.eval(edge.t0 + (edge.t1 - edge.t0) * i as f64 / 2000.0);
            at(i).distance(at(i + 1))
        })
        .sum();
    for shape in [SectionShape::Conic(0.3), SectionShape::Curvature(0.7)] {
        close(off(shape), length * taken(shape, 2.0, |_| 1.0), 2e-2);
    }
}

#[test]
fn a_width_keeps_the_contacts_apart_as_the_angle_changes() {
    // Square faces: the ball of width / sqrt 2, an exact cylinder.
    let s = bx([0.0; 3], [10.0, 8.0, 6.0]);
    let e = edge(&s, [0.0, 0.0, 6.0], [10.0, 0.0, 6.0]);
    let spec = FilletSpec {
        size: FilletSize::Width(2.0),
        ..FilletSpec::new(1.0)
    };
    let f = fillet_spec(&s, &[e], &spec).unwrap();
    close(exact(&s, &f), 480.0 - 10.0 * corner_area(2f64.sqrt()), 1e-9);
    let round = surfaces(&f, |f| matches!(f, FilletFace::Fillet { .. }));
    assert!(matches!(round[0], Surface::Cylinder(c) if (c.radius - 2f64.sqrt()).abs() < 1e-9));

    // The root of a boss leaning by 30 degrees: 60 to 120 degrees round it.
    let (sin, cos) = (PI / 6.0).sin_cos();
    let z = DVec3::new(sin, 0.0, cos);
    let x = DVec3::new(cos, 0.0, -sin);
    let lean = Frame {
        origin: DVec3::new(0.0, 0.0, 0.0) - z * 7.0,
        x,
        y: z.cross(x),
        z,
    };
    let plate = bx([-30.0, -30.0, -12.0], [60.0, 60.0, 12.0]);
    let boss = solid_of(unite(&plate, &make_cylinder(&lean, 8.0, 32.0).unwrap()));
    let root = (0..boss.edges.len())
        .find(|&e| matches!(boss.edges[e].curve, Curve::Ellipse(_)))
        .unwrap();
    let f = fillet_spec(&boss, &[root], &spec).unwrap();
    valid(&boss, &f);
    let i = f
        .faces
        .iter()
        .position(|o| matches!(o, FilletFace::Fillet { .. }))
        .unwrap();
    let surface = &f.solid.faces[i].surface;
    let period = surface.domain().u_period.unwrap();
    let mut radii = Vec::new();
    for k in 0..40 {
        let u = period * k as f64 / 40.0;
        let at = |v: f64| surface.eval(DVec2::new(u, v));
        close(at(0.0).distance(at(1.0)), 2.0, 1e-7);
        // The radius from the arc's height over its chord.
        let rise = at(0.5).distance(0.5 * (at(0.0) + at(1.0)));
        radii.push((1.0 + rise * rise) / (2.0 * rise));
    }
    let (least, most) = radii
        .iter()
        .fold((f64::MAX, 0.0f64), |(a, b), &r| (a.min(r), b.max(r)));
    assert!(most > 1.5 * least, "the ball changes: {least} to {most}");
}

#[test]
fn shapes_are_refused_in_words() {
    let s = bx([0.0; 3], [10.0, 8.0, 6.0]);
    let e = edge(&s, [0.0, 0.0, 6.0], [10.0, 0.0, 6.0]);
    let f = edge(&s, [0.0, 0.0, 6.0], [0.0, 8.0, 6.0]);
    let bad = shaped(2.0, SectionShape::Conic(1.0));
    assert_eq!(fillet_spec(&s, &[e], &bad), Err(FilletError::BadShape));
    let conic = shaped(2.0, SectionShape::Conic(0.5));
    // Beside a sharp edge two of them meet in a mitre.
    valid_with(&s, &fillet_spec(&s, &[e, f], &conic).unwrap(), false);
    let large = shaped(7.0, SectionShape::Conic(0.5));
    assert!(matches!(
        fillet_spec(&s, &[e], &large),
        Err(FilletError::DoesNotFit { .. })
    ));
    // A hole just under the edge, which the edges beside it do not show.
    let bore = make_cylinder(
        &Frame {
            origin: DVec3::new(-1.0, 1.0, 5.0),
            x: DVec3::Y,
            y: DVec3::Z,
            z: DVec3::X,
        },
        0.4,
        12.0,
    )
    .unwrap();
    let holed = solid_of(crate::boolean::subtract(&s, &bore));
    let e = edge(&holed, [0.0, 0.0, 6.0], [10.0, 0.0, 6.0]);
    assert!(matches!(
        fillet_spec(&holed, &[e], &shaped(4.0, SectionShape::Conic(0.3))),
        Err(FilletError::DoesNotFit { .. })
    ));
}

/// Later tools on shaped fillets of the housing: a hole through the fillet,
/// a shell with the fillet's face inside, and a second fillet beside it.
#[test]
fn later_tools_work_on_shaped_fillets() {
    let s = housing();
    let rim = edge(&s, [8.0, 0.0, 20.0], [52.0, 0.0, 20.0]);
    for shape in [SectionShape::Conic(0.6), SectionShape::Curvature(0.6)] {
        let f = fillet_spec(&s, &[rim], &shaped(3.0, shape)).unwrap();
        let whole = integrated(&f.solid);
        // A bore of 2 upright through the middle of a long side's fillet.
        let at = Frame {
            origin: DVec3::new(30.0, 1.5, -1.0),
            ..Frame::WORLD
        };
        let bore = make_cylinder(&at, 1.0, 30.0).unwrap();
        let bored = solid_of(crate::boolean::subtract(&f.solid, &bore));
        assert_eq!(crate::check::check_solid_deep(&bored), Ok(()));
        let least = whole - PI * 20.0;
        let v = integrated(&bored);
        assert!(v > least && v < least + PI * 1.0, "{v} {least}");
        // Hollowed from below; the conic bends to a radius of 1.4.
        let floor = (0..f.solid.faces.len())
            .find(|&i| {
                f.solid.faces[i]
                    .plane()
                    .is_some_and(|p| p.normal().z < -0.5)
            })
            .unwrap();
        let hollow = {
            let spec = crate::shell::ShellSpec::new(1.2, 0.0).with_removed(vec![floor]);
            crate::shell::shell(&f.solid, &spec).unwrap()
        };
        assert_eq!(check_solid(&hollow.solid), Ok(()));
        let v = integrated(&hollow.solid);
        assert!(v > 0.12 * whole && v < 0.2 * whole, "{v} of {whole}");
        // The lower rim, on the same walls.
        let low = (0..f.solid.edges.len())
            .find(|&e| {
                let e = &f.solid.edges[e];
                let m = e.eval(0.5 * (e.t0 + e.t1));
                m.distance(DVec3::new(30.0, 0.0, 0.0)) < 1e-6
            })
            .unwrap();
        let g = fillet_spec(&f.solid, &[low], &shaped(3.0, shape)).unwrap();
        close(whole - exact(&f.solid, &g), integrated(&s) - whole, 1e-6);
    }
}
