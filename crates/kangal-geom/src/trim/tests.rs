// SPDX-License-Identifier: AGPL-3.0-or-later
//! Unit tests of the trimmed face triangulation.

use super::*;
use crate::geom::Frame;
use crate::surface::Cylinder;

fn cylinder() -> Surface {
    Surface::Cylinder(Cylinder {
        frame: Frame::new(DVec3::ZERO, DVec3::Z, DVec3::X).unwrap(),
        radius: 10.0,
    })
}

fn ring(surface: &Surface, uv: &[(f64, f64)]) -> Vec<(DVec2, DVec3)> {
    uv.iter()
        .map(|&(u, v)| {
            let w = DVec2::new(u, v);
            (w, surface.eval(w))
        })
        .collect()
}

/// The check of the links and the orientation finds what it is for.
#[test]
fn the_mesh_check_finds_a_clockwise_triangle_and_a_broken_link() {
    let uv = vec![
        DVec2::new(0.0, 0.0),
        DVec2::new(1.0, 0.0),
        DVec2::new(0.0, 1.0),
        DVec2::new(1.0, 1.0),
    ];
    let p = uv.iter().map(|w| w.extend(0.0)).collect::<Vec<_>>();
    let good = Mesh2::new(uv.clone(), p.clone(), vec![[0, 1, 2], [1, 3, 2]]);
    assert_eq!(good.problem(), None);
    let clockwise = Mesh2::new(uv.clone(), p.clone(), vec![[0, 2, 1]]);
    assert!(clockwise.problem().unwrap().contains("counter-clockwise"));
    let mut broken = good;
    // Every edge of the first triangle claims the second as neighbour.
    broken.n[0] = [1; 3];
    assert!(broken.problem().unwrap().contains("not symmetric"));
}

/// Rings for which the check above fails return their triangles in a debug
/// build as in a release build. Degenerate rings of every kind triangulate.
#[test]
fn degenerate_rings_triangulate_without_stopping() {
    let s = cylinder();
    let chart = Chart::Param(&s, DVec2::ONE);
    let cases: Vec<Vec<Vec<(f64, f64)>>> = vec![
        // A bow tie.
        vec![vec![(0.0, 0.0), (1.0, 1.0), (1.0, 0.0), (0.0, 1.0)]],
        // Clockwise.
        vec![vec![(0.0, 0.0), (0.0, 1.0), (1.0, 1.0), (1.0, 0.0)]],
        // A hole across the outer ring, and one outside it.
        vec![
            vec![(0.0, 0.0), (2.0, 0.0), (2.0, 2.0), (0.0, 2.0)],
            vec![(1.0, 1.0), (1.0, 3.0), (3.0, 3.0), (3.0, 1.0)],
        ],
        vec![
            vec![(0.0, 0.0), (2.0, 0.0), (2.0, 2.0), (0.0, 2.0)],
            vec![(5.0, 5.0), (5.0, 6.0), (6.0, 6.0), (6.0, 5.0)],
        ],
        // Repeated points, a spike, a slit.
        vec![vec![
            (0.0, 0.0),
            (2.0, 0.0),
            (2.0, 0.0),
            (2.0, 2.0),
            (1.0, 1.0),
            (2.0, 2.0),
            (0.0, 2.0),
        ]],
        vec![vec![(0.0, 0.0), (3.0, 0.0), (1.0, 0.0), (2.0, 2.0)]],
        vec![vec![
            (0.0, 0.0),
            (6.0, 0.0),
            (6.0, 6.0),
            (0.0, 6.0),
            (0.0, 3.0),
            (5.0, 3.0),
            (0.0, 3.0),
        ]],
    ];
    for rings in cases {
        let rs: Vec<_> = rings.iter().map(|r| ring(&s, r)).collect();
        let tris = triangulate_rings(&chart, &s, rs, false, Steps::even(16), Vec::new());
        assert!(!tris.is_empty(), "{rings:?}");
    }
}

/// A rational B-spline cylinder of radius `r` along `z` from 0 to `h`.
fn spline_tube(r: f64, h: f64) -> Surface {
    use crate::bspline::BsplineSurface;
    let w = std::f64::consts::FRAC_1_SQRT_2;
    let ring = [
        (1.0, 0.0, 1.0),
        (1.0, 1.0, w),
        (0.0, 1.0, 1.0),
        (-1.0, 1.0, w),
        (-1.0, 0.0, 1.0),
        (-1.0, -1.0, w),
        (0.0, -1.0, 1.0),
        (1.0, -1.0, w),
    ];
    let (mut points, mut weights) = (Vec::new(), Vec::new());
    for i in 0..10 {
        let (x, y, wu) = ring[i % 8];
        for z in [0.0, h] {
            points.push(DVec3::new(r * x, r * y, z));
            weights.push(wu);
        }
    }
    let ku = vec![
        -1.0, 0.0, 0.0, 1.0, 1.0, 2.0, 2.0, 3.0, 3.0, 4.0, 4.0, 5.0, 5.0,
    ];
    let b = BsplineSurface::new_periodic(
        [2, 1],
        [ku, vec![0.0, 0.0, 1.0, 1.0]],
        [10, 2],
        points,
        Some(weights),
        [true, false],
    )
    .expect("a valid periodic NURBS cylinder");
    Surface::Bspline(std::sync::Arc::new(b))
}

/// The size floor bounds the radius a spline face is tessellated for, not its
/// chord tolerance: a thin tube on a face 57 across keeps its own 0.004, not
/// the floor's 0.057 (the sample `imported_spline`).
#[test]
fn a_spline_face_wider_than_its_radius_keeps_its_own_tolerance() {
    let s = spline_tube(1.8, 70.0);
    let Surface::Bspline(b) = &s else {
        unreachable!()
    };
    let r = b.display_radius();
    assert!(r > 0.4 * 1.8 && r <= 1.8 + 1e-9, "{r}");
    let sagitta = |r: f64| 2.0 * r * (1.0 - (PI / 64.0).cos());
    // A boundary 57 by 74 across (a swept tube's face).
    let pts = [
        DVec3::new(0.0, 0.0, 0.0),
        DVec3::new(57.0, 23.0, 74.0),
        DVec3::new(10.0, 5.0, 30.0),
    ];
    let tol = chord_tolerance(&s, &pts, Steps::even(64));
    assert!((tol - sagitta(r)).abs() < 1e-15, "{tol} vs {}", sagitta(r));
    // A radius spike far below the face's size is still floored.
    let floor = sagitta(SIZE_FLOOR * 57.0);
    assert!(floor < tol);
}

/// Slanted slots side by side, finely sampled along and wide apart across:
/// many of their sides are no edges of the first triangulation. All are found
/// again, whatever they cross.
#[test]
fn every_side_of_many_slots_is_recovered() {
    let (slots, along) = (30, 60);
    let mut pts = vec![
        DVec2::new(-1.0, -1.0),
        DVec2::new(41.0, -1.0),
        DVec2::new(41.0, 11.0),
        DVec2::new(-1.0, 11.0),
    ];
    let mut rings = vec![4];
    for k in 0..slots {
        // Of uneven spacing: the slots' samples do not face each other.
        let at = |i: usize, wide: f64| {
            let y = 10.0 * (i as f64 / along as f64).powf(1.0 + 0.05 * k as f64);
            DVec2::new(k as f64 * 1.2 + 0.3 * y + wide, y)
        };
        pts.extend((0..=along).map(|i| at(i, 0.0)));
        pts.extend((0..=along).rev().step_by(20).map(|i| at(i, 0.02)));
        rings.push(along + 1 + along / 20 + 1);
    }
    let tris = delaunay::constrained_delaunay(&pts, &rings).unwrap();
    // Euler: a triangle for each point and two for each hole, less two.
    assert_eq!(tris.len(), pts.len() + 2 * slots - 2);
    let area = |t: &[usize; 3]| 0.5 * (pts[t[1]] - pts[t[0]]).perp_dot(pts[t[2]] - pts[t[0]]);
    assert!(tris.iter().all(|t| area(t) > 0.0));
    let sum: f64 = tris.iter().map(area).sum();
    let want = 42.0 * 12.0 - slots as f64 * 0.02 * 10.0;
    assert!((sum - want).abs() < 1e-9 * want, "{sum} {want}");
}

/// The whole of a spline tube, its seam run up and down: samples of the seam
/// off by the rounding of a projection make no triangles without width.
#[test]
fn a_seam_with_rounded_parameters_makes_no_triangle_without_width() {
    let s = spline_tube(5.0, 40.0);
    let Surface::Bspline(b) = &s else {
        unreachable!()
    };
    let [[u0, u1], [v0, v1]] = b.domain();
    let (around, up) = (32, 20);
    let at = |i: usize, n: usize, [lo, hi]: [f64; 2]| lo + (hi - lo) * i as f64 / n as f64;
    // A different error at every sample, to either side.
    let off = |k: usize| 1e-11 * ((k * 7 % 11) as f64 - 5.0);
    let mut uv: Vec<DVec2> = Vec::new();
    uv.extend((0..around).map(|i| DVec2::new(at(i, around, [u0, u1]), v0)));
    uv.extend((0..up).map(|i| DVec2::new(u1 + off(i), at(i, up, [v0, v1]))));
    uv.extend((0..around).map(|i| DVec2::new(at(around - i, around, [u0, u1]), v1)));
    uv.extend((0..up).map(|i| DVec2::new(u0 + off(i + 3), at(up - i, up, [v0, v1]))));
    let ring: Vec<UvPoint> = uv.iter().map(|&uv| UvPoint { uv, p: s.eval(uv) }).collect();
    let face = Face {
        surface: s.clone(),
        reversed: false,
        loops: Vec::new(),
    };
    let tris = triangulate_face(&face, &[ring], Steps::even(32));
    let mut area = 0.0;
    for [p, q, r] in tris {
        let twice = (q - p).cross(r - p).length();
        let long = p.distance(q).max(q.distance(r)).max(r.distance(p));
        assert!(twice > 1e-4 * long * long, "{p} {q} {r}");
        area += 0.5 * twice;
    }
    let want = TAU * 5.0 * 40.0;
    assert!((area - want).abs() < 0.01 * want, "{area} {want}");
}

/// A piece of a fillet whose ends have two chords each, as a mesher asks for:
/// the chords stay where they are, and no split near them brings the triangles
/// nearer to the surface. Points once came within a millionth of the ends.
#[test]
fn a_coarse_boundary_draws_no_points_to_itself() {
    let (radius, long) = (2.28, 6.0);
    let s = spline_tube(radius, long);
    let corners = [
        (0.0, 0.0),
        (0.5, 0.0),
        (1.0, 0.0),
        (1.0, 0.5),
        (1.0, 1.0),
        (0.5, 1.0),
        (0.0, 1.0),
        (0.0, 0.5),
    ];
    let on = |&(u, v): &(f64, f64)| {
        let uv = DVec2::new(u, v);
        UvPoint { uv, p: s.eval(uv) }
    };
    let ring: Vec<UvPoint> = corners.iter().map(on).collect();
    let face = Face {
        surface: s.clone(),
        reversed: false,
        loops: Vec::new(),
    };
    let tris = triangulate_face(&face, &[ring], Steps::even(16));
    let from_ends = tris.iter().flatten().map(|p| p.z.min(long - p.z));
    let nearest = from_ends.filter(|d| *d > 0.0).fold(long, f64::min);
    println!("{} triangles, the nearest point {nearest:.2e}", tris.len());
    assert!(nearest > 0.05 * radius, "{nearest}");
    let area: f64 = tris
        .iter()
        .map(|[p, q, r]| 0.5 * (*q - *p).cross(*r - *p).length())
        .sum();
    let want = 0.25 * TAU * radius * long;
    assert!((area - want).abs() < 0.05 * want, "{area} {want}");
}
