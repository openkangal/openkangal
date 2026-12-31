// SPDX-License-Identifier: AGPL-3.0-or-later
//! Edges a fillet keeps and limits where it stops
//! (docs/design/fillet-options.md §4, §5).

use super::super::tests::*;
use super::super::*;
use super::tests::{housing, over_unit, styled_block, styled_edge, taken};
use crate::geom::{Frame, Plane};
use crate::prism::prism;
use crate::profile::{find_loops, regions, Curve2};
use crate::surface::Surface;
use glam::DVec2;
use std::f64::consts::PI;

/// The solid over the polygon `points`, `h` high.
pub(super) fn over(points: &[[f64; 2]], h: f64) -> Solid {
    let n = points.len();
    let lines: Vec<Curve2> = (0..n)
        .map(|i| Curve2::Line {
            a: DVec2::from(points[i]),
            b: DVec2::from(points[(i + 1) % n]),
        })
        .collect();
    prism(&Plane::XY, &regions(&find_loops(&lines, 1e-6)), 0.0, h).0
}

fn keeping(r: f64, keep: Vec<EdgeId>) -> FilletSpec {
    FilletSpec {
        keep,
        ..FilletSpec::new(r)
    }
}

/// What a ball of radius `r` takes off a square corner between a wall at
/// `x = 0` it touches and an edge at `(d, 0)` it runs through: the area
/// above the ball for `x` from 0 to `d`.
fn up_to_edge(r: f64, d: f64) -> f64 {
    // The centre at `(r, -c)`, on the edge's far side.
    let c = (r * r - (r - d) * (r - d)).sqrt();
    // Along the angle, so that the steep start at the wall is met evenly.
    let end = ((r - d) / r).acos();
    over_unit(|t| {
        let a = end * t;
        (c - r * a.sin()) * r * a.sin() * end
    })
}

/// A step 3 wide along the whole edge: the ball of 5 runs through its far
/// edge and the step is gone.
#[test]
fn a_fillet_stops_at_a_kept_edge_along_a_step() {
    // Standing: the edge along z at (0, 0), the step from there to (3, 0).
    let s = over(
        &[
            [0.0, 0.0],
            [3.0, 0.0],
            [3.0, 8.0],
            [20.0, 8.0],
            [20.0, 30.0],
            [0.0, 30.0],
        ],
        25.0,
    );
    let e = edge(&s, [0.0, 0.0, 0.0], [0.0, 0.0, 25.0]);
    let keep = edge(&s, [3.0, 0.0, 0.0], [3.0, 0.0, 25.0]);
    assert!(fillet(&s, &[e], 5.0).is_err(), "it would eat the step");
    for shape in [
        SectionShape::Circular,
        SectionShape::Conic(0.4),
        SectionShape::Curvature(0.5),
    ] {
        let spec = FilletSpec {
            shape,
            ..keeping(5.0, vec![keep])
        };
        let f = fillet_spec(&s, &[e], &spec).unwrap();
        assert_eq!(check_solid(&f.solid), Ok(()));
        assert_eq!(f.solid.faces.len(), s.faces.len(), "the step went");
        assert!(f.solid.edges.iter().any(|x| [x.t0, x.t1].iter().all(|&t| {
            let p = x.eval(t);
            (p.x - 3.0).abs() < 1e-9 && p.y.abs() < 1e-9
        })));
        if shape == SectionShape::Circular {
            close(
                integrated(&f.solid),
                integrated(&s) - 25.0 * up_to_edge(5.0, 3.0),
                1e-9,
            );
        }
    }
}

/// A step that narrows: the ball is on it at first, then runs along its far
/// edge.
#[test]
fn a_fillet_runs_onto_a_kept_edge_and_along_it() {
    // A wedge of a step on a wall: 8 wide at z = 0, 2 at z = 30.
    let block = bx([0.0; 3], [40.0, 30.0, 30.0]);
    let slope = |x: f64, y: f64, z: f64| DVec3::new(x, y, z);
    let cutter = {
        // Everything in front of y = 10 and right of the slanting plane.
        let p = [
            slope(8.0, -1.0, 0.0),
            slope(2.0, -1.0, 30.0),
            slope(50.0, -1.0, 30.0),
            slope(50.0, -1.0, 0.0),
        ];
        let frame = Plane {
            origin: DVec3::new(0.0, -1.0, 0.0),
            x: DVec3::Z,
            y: DVec3::X,
        };
        let q: Vec<[f64; 2]> = [
            p[0] + (p[0] - p[1]) * 0.1,
            p[1] + (p[1] - p[0]) * 0.1,
            p[2] + DVec3::Z * 3.0,
            p[3] - DVec3::Z * 3.0,
        ]
        .iter()
        .map(|v| [v.z, v.x])
        .collect();
        let lines: Vec<Curve2> = (0..4)
            .map(|i| Curve2::Line {
                a: DVec2::from(q[i]),
                b: DVec2::from(q[(i + 1) % 4]),
            })
            .collect();
        prism(&frame, &regions(&find_loops(&lines, 1e-6)), 0.0, 11.0).0
    };
    let s = solid_of(crate::boolean::subtract(&block, &cutter));
    let e = edge(&s, [0.0, 0.0, 0.0], [0.0, 0.0, 30.0]);
    let keep = edge(&s, [8.0, 0.0, 0.0], [2.0, 0.0, 30.0]);
    let r = 5.0;
    let f = fillet_spec(&s, &[e], &keeping(r, vec![keep])).unwrap();
    assert_eq!(check_solid(&f.solid), Ok(()));
    assert_eq!(crate::check::check_solid_deep(&f.solid), Ok(()));
    assert_eq!(fillets(&f), 2, "one face on the step, one along its edge");
    // On the step to z = 15, where it is 5 wide; from there the ball runs
    // through the slanting edge. Its contact there lies ahead of its centre
    // along z, so the exact amount is only bounded: at each height the ball
    // reaches no farther than the step is wide.
    let whole = integrated(&s) - integrated(&f.solid);
    let on = 15.0 * corner_area(r);
    let along = 15.0 * over_unit(|t| up_to_edge(r, 5.0 - 3.0 * t));
    close(whole, on + along, 5e-3);
    // Both faces are smooth into each other.
    let i: Vec<FaceId> = (0..f.faces.len())
        .filter(|&i| matches!(f.faces[i], FilletFace::Fillet { .. }))
        .collect();
    let shared = (0..f.solid.edges.len())
        .find(|&x| {
            let g = f.solid.edge_faces(x);
            i.iter().all(|k| g.contains(k))
        })
        .expect("they meet");
    let c = &f.solid.edges[shared];
    for k in 0..=4 {
        let p = c.eval(c.t0 + (c.t1 - c.t0) * k as f64 / 4.0);
        let n = [0, 1].map(|j| general::foot(&f.solid.faces[i[j]], p).1);
        assert!(n[0].dot(n[1]) > 1.0 - 1e-9);
    }
}

pub(super) fn stops(f: &Filleted) -> usize {
    f.faces
        .iter()
        .filter(|x| matches!(x, FilletFace::Stop { .. }))
        .count()
}

pub(super) fn at(p: [f64; 3], flip: bool) -> FilletLimit {
    FilletLimit {
        at: LimitAt::Point(DVec3::from(p)),
        flip,
    }
}

fn plane(o: [f64; 3], n: [f64; 3], flip: bool) -> FilletLimit {
    let z = DVec3::from(n).normalize();
    let x = z.any_orthonormal_vector();
    FilletLimit {
        at: LimitAt::Plane(Plane {
            origin: DVec3::from(o),
            x,
            y: z.cross(x),
        }),
        flip,
    }
}

fn limited(r: f64, limits: Vec<FilletLimit>) -> FilletSpec {
    FilletSpec {
        limits,
        ..FilletSpec::new(r)
    }
}

#[test]
fn a_fillet_stops_at_points_and_planes() {
    let s = bx([0.0; 3], [10.0, 8.0, 6.0]);
    let e = edge(&s, [0.0, 0.0, 6.0], [10.0, 0.0, 6.0]);
    let a = corner_area(2.0);
    for (limits, length, ends) in [
        (vec![at([4.0, 0.0, 6.0], false)], 6.0, 1),
        (vec![at([4.0, 0.0, 6.0], true)], 4.0, 1),
        (
            vec![at([3.0, 0.0, 6.0], false), at([7.5, 0.0, 6.0], true)],
            4.5,
            2,
        ),
        (vec![plane([4.0, 0.0, 0.0], [1.0, 0.0, 0.0], false)], 6.0, 1),
    ] {
        let f = fillet_spec(&s, &[e], &limited(2.0, limits)).unwrap();
        close(exact(&s, &f), 480.0 - a * length, 1e-9);
        assert_eq!(stops(&f), ends);
        assert_eq!(f.solid.faces.len(), 7 + ends);
        // An exact cylinder between exact ends.
        let round = surfaces(&f, |x| matches!(x, FilletFace::Fillet { .. }));
        assert!(matches!(round[0], Surface::Cylinder(_)));
    }
    // A slanting plane: the mean length over the section.
    let slant = plane([4.0, 0.0, 6.0], [1.0, 0.5, 0.0], false);
    let f = fillet_spec(&s, &[e], &limited(2.0, vec![slant])).unwrap();
    // At depth y the plane stands at x = 4 - y / 2.
    let first = taken(SectionShape::Circular, 2.0, |y| y);
    close(exact(&s, &f), 480.0 - (6.0 * a + 0.5 * first), 1e-7);
    // Nothing left, and a point off the edge.
    let none = plane([4.0, 0.0, 0.0], [0.0, 1.0, 0.0], true);
    let gone = plane([14.0, 0.0, 0.0], [1.0, 0.0, 0.0], false);
    for l in [none, gone, at([4.0, 1.0, 6.0], false)] {
        assert!(matches!(
            fillet_spec(&s, &[e], &limited(2.0, vec![l])),
            Err(FilletError::Unsupported { .. })
        ));
    }
}

#[test]
fn a_fillet_stops_inside_concave_edges_and_round_rims() {
    // The inner edge of an angle, stopped short of both ends.
    let s = over(
        &[
            [0.0, 0.0],
            [30.0, 0.0],
            [30.0, 5.0],
            [5.0, 5.0],
            [5.0, 30.0],
            [0.0, 30.0],
        ],
        40.0,
    );
    let e = edge(&s, [5.0, 5.0, 0.0], [5.0, 5.0, 40.0]);
    let limits = vec![at([5.0, 5.0, 10.0], false), at([5.0, 5.0, 32.0], true)];
    for shape in [SectionShape::Circular, SectionShape::Curvature(0.6)] {
        let spec = FilletSpec {
            shape,
            ..limited(6.0, limits.clone())
        };
        let f = fillet_spec(&s, &[e], &spec).unwrap();
        close(
            exact(&s, &f),
            integrated(&s) + 22.0 * taken(shape, 6.0, |_| 1.0),
            1e-8,
        );
        assert_eq!(stops(&f), 2);
    }
    // Half of a shaft's rim.
    let shaft = cyl([0.0; 3], 10.0, 8.0);
    let rim = circle(&shaft, [0.0, 0.0, 8.0], 10.0);
    let half = plane([0.0; 3], [0.0, 1.0, 0.0], false);
    let f = fillet_spec(&shaft, &[rim], &limited(2.0, vec![half])).unwrap();
    let off = PI * taken(SectionShape::Circular, 2.0, |x| 10.0 - x);
    close(exact(&shaft, &f), 800.0 * PI - off, 1e-7);
    assert_eq!(stops(&f), 2);
    // Two points on it, and one alone.
    let two = vec![at([10.0, 0.0, 8.0], false), at([0.0, 10.0, 8.0], false)];
    let f = fillet_spec(&shaft, &[rim], &limited(2.0, two)).unwrap();
    let left = (800.0 * PI - exact(&shaft, &f)) / off;
    assert!(
        (left - 0.5).abs() < 1e-6 || (left - 1.5).abs() < 1e-6,
        "a quarter or three quarters of the rim: {left}"
    );
    let one = limited(2.0, vec![at([10.0, 0.0, 8.0], false)]);
    let e = fillet_spec(&shaft, &[rim], &one).unwrap_err();
    assert!(e.to_string().contains("two points"), "{e}");
}

/// A stretch of a housing's rim over a rounded corner, and of a styled
/// wall; and Minimal propagation on the rim, which stops at both its ends.
#[test]
fn a_fillet_stops_on_real_parts() {
    let s = housing();
    let rim = edge(&s, [8.0, 0.0, 20.0], [52.0, 0.0, 20.0]);
    let cut = plane([30.0, 20.0, 0.0], [1.0, 1.0, 0.0], false);
    for shape in [SectionShape::Circular, SectionShape::Conic(0.6)] {
        let spec = FilletSpec {
            shape,
            ..limited(3.0, vec![cut.clone()])
        };
        let f = fillet_spec(&s, &[rim], &spec).unwrap();
        // The plane runs through the middle: half of the rim, the two
        // slanting ends alike.
        let all = 136.0 * taken(shape, 3.0, |_| 1.0) + 2.0 * PI * taken(shape, 3.0, |x| 8.0 - x);
        close(exact(&s, &f), integrated(&s) - 0.5 * all, 1e-6);
        assert_eq!(stops(&f), 2);
    }
    let minimal = FilletSpec {
        shape: SectionShape::Conic(0.6),
        options: FilletOptions {
            minimal: true,
            ..FilletOptions::default()
        },
        ..FilletSpec::new(3.0)
    };
    let f = fillet_spec(&s, &[rim], &minimal).unwrap();
    let off = 44.0 * taken(SectionShape::Conic(0.6), 3.0, |_| 1.0);
    close(exact(&s, &f), integrated(&s) - off, 1e-8);
    assert_eq!(
        f.faces
            .iter()
            .filter(|x| matches!(x, FilletFace::End { .. }))
            .count(),
        2
    );
    let wall = styled_block();
    let spec = FilletSpec {
        shape: SectionShape::Curvature(0.6),
        ..limited(2.0, vec![plane([30.0, 0.0, 0.0], [1.0, 0.0, 0.0], false)])
    };
    let f = fillet_spec(&wall, &[styled_edge(&wall)], &spec).unwrap();
    valid(&wall, &f);
    assert_eq!(stops(&f), 1);
}

#[test]
fn a_ring_is_kept_round_a_bore() {
    // A shaft's end with a counterbore: 3 wide between rim and bore.
    let shaft = cyl([0.0; 3], 10.0, 20.0);
    let bore = crate::primitive::make_cylinder(
        &Frame {
            origin: DVec3::new(0.0, 0.0, 12.0),
            ..Frame::WORLD
        },
        7.0,
        9.0,
    )
    .unwrap();
    let s = solid_of(crate::boolean::subtract(&shaft, &bore));
    let rim = circle(&s, [0.0, 0.0, 20.0], 10.0);
    let keep = circle(&s, [0.0, 0.0, 20.0], 7.0);
    let f = fillet_spec(&s, &[rim], &keeping(5.0, vec![keep])).unwrap();
    assert_eq!(check_solid(&f.solid), Ok(()));
    assert_eq!(crate::check::check_solid_deep(&f.solid), Ok(()));
    assert_eq!(f.solid.faces.len(), s.faces.len(), "the ring went");
    // The section at `x` from the wall turned about the axis.
    let (r, d): (f64, f64) = (5.0, 3.0);
    let c = (r * r - (r - d) * (r - d)).sqrt();
    let end = ((r - d) / r).acos();
    let off = 2.0
        * PI
        * over_unit(|t| {
            let a = end * t;
            let x = r * (1.0 - a.cos());
            (10.0 - x) * (c - r * a.sin()) * r * a.sin() * end
        });
    close(integrated(&f.solid), integrated(&s) - off, 1e-7);
}
