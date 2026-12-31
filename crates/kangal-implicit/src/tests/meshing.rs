// SPDX-License-Identifier: AGPL-3.0-or-later
//! Octree search and the Surface Nets preview mesh.

use crate::search::surface_cells;
use crate::{
    mesh, CancelToken, DistanceKind, DistanceLeaf, Graph, Grid, Limits, MeshError, MeshSpec, Tape,
};
use glam::DVec3;
use std::f64::consts::PI;
use std::sync::Arc;

#[test]
fn a_sphere_meshes_closed_and_on_its_surface() {
    let mut g = Graph::new();
    let s = g.sphere(10.0).unwrap();
    let s = g.translate(s, DVec3::new(0.3, -0.2, 0.1)).unwrap();
    let t = Tape::new(&g, s).unwrap();
    let cell = 0.5;
    let spec = MeshSpec::new(DVec3::splat(-12.0), DVec3::splat(12.0), cell);
    let (m, stats) = mesh(&t, &spec).unwrap();
    assert!(m.is_closed());
    assert_eq!(stats.triangles, m.triangles.len());
    let exact = 4.0 / 3.0 * PI * 1000.0;
    assert!((m.volume() - exact).abs() / exact < 0.01, "{}", m.volume());
    assert!((m.area() - 400.0 * PI).abs() / (400.0 * PI) < 0.02);
    let worst = m
        .positions
        .iter()
        .map(|p| t.eval(*p).abs())
        .fold(0.0, f64::max);
    assert!(worst < 0.5 * cell, "vertex error {worst}");
    // Normals point out.
    for (p, n) in m.positions.iter().zip(&m.normals) {
        let radial = (*p - DVec3::new(0.3, -0.2, 0.1)).normalize();
        assert!(n.dot(radial) > 0.99);
    }
    // The search skipped the empty and full regions.
    let grid = Grid::around(spec.lo, spec.hi, cell).unwrap();
    let all = grid.dims.iter().map(|&d| d as usize).product::<usize>();
    assert!(
        stats.search.cells * 10 < all,
        "{} of {all}",
        stats.search.cells
    );
    // STL: header, count and 50 bytes a triangle.
    assert_eq!(m.to_stl().len(), 84 + 50 * m.triangles.len());
}

#[test]
fn a_gyroid_block_meshes_closed() {
    let mut g = Graph::new();
    let gy = g.gyroid(5.0, 0.8).unwrap();
    let t = Tape::new(&g, gy).unwrap();
    let cell = 0.4;
    // The box cuts the sheet: the mesh is closed by the box's faces.
    let spec = MeshSpec::new(DVec3::splat(-5.2), DVec3::new(5.0, 4.6, 5.3), cell);
    let (m, _) = mesh(&t, &spec).unwrap();
    assert!(m.is_closed());
    assert!(m.volume() > 0.0);
    // Vertex error: the value over the gradient's length estimates the
    // distance (the gyroid is a field, not a distance).
    // Measured on the sheet itself, away from the creases where the box
    // cuts it.
    let (lo, hi) = (spec.lo + DVec3::splat(cell), spec.hi - DVec3::splat(cell));
    let mut worst = 0.0f64;
    for p in m
        .positions
        .iter()
        .filter(|p| p.cmpgt(lo).all() && p.cmplt(hi).all())
    {
        let (v, grad) = t.gradient(*p);
        if grad.length() > 0.1 {
            worst = worst.max(v.abs() / grad.length());
        }
    }
    assert!(worst < 0.5 * cell, "vertex error {worst}");
    // Same input, same mesh.
    let (again, _) = mesh(&t, &spec).unwrap();
    assert_eq!(again, m);
}

#[test]
fn every_crossing_cell_is_found() {
    // The cells the search returns are exactly those whose corners change
    // sign, or a superset of them; compare with a dense scan.
    let mut g = Graph::new();
    let a = g.torus(3.0, 1.0).unwrap();
    let b = g.cuboid(DVec3::new(1.0, 4.0, 2.0)).unwrap();
    let d = g.difference(a, b).unwrap();
    let t = Tape::new(&g, d).unwrap();
    let grid = Grid::around(DVec3::splat(-5.0), DVec3::splat(5.0), 0.5).unwrap();
    let (cells, _) = surface_cells(&t, &grid, &Limits::default()).unwrap();
    let found: std::collections::HashSet<[u32; 3]> = cells.into_iter().collect();
    for i in 0..grid.dims[0] {
        for j in 0..grid.dims[1] {
            for k in 0..grid.dims[2] {
                let mut neg = 0;
                for c in 0..8u32 {
                    let p = grid.corner([i + (c & 1), j + ((c >> 1) & 1), k + ((c >> 2) & 1)]);
                    if t.eval(p) < 0.0 {
                        neg += 1;
                    }
                }
                if neg > 0 && neg < 8 {
                    assert!(found.contains(&[i, j, k]), "missed cell {i} {j} {k}");
                }
            }
        }
    }
}

#[test]
fn limits_stop_the_search_with_a_clear_error() {
    let mut g = Graph::new();
    let gy = g.gyroid(2.0, 0.3).unwrap();
    let t = Tape::new(&g, gy).unwrap();
    let small = Limits {
        max_cells: 1000,
        ..Limits::default()
    };
    let spec = MeshSpec::new(DVec3::splat(-10.0), DVec3::splat(10.0), 0.25).with_limits(small);
    assert_eq!(
        mesh(&t, &spec).unwrap_err(),
        MeshError::TooManyCells { limit: 1000 }
    );
    let cancel = CancelToken::new();
    cancel.cancel();
    let spec = MeshSpec::new(DVec3::splat(-10.0), DVec3::splat(10.0), 0.25).with_limits(Limits {
        max_cells: usize::MAX,
        cancel: Some(cancel),
        ..Limits::default()
    });
    assert_eq!(mesh(&t, &spec).unwrap_err(), MeshError::Cancelled);
    let bad = MeshSpec::new(DVec3::ZERO, DVec3::ONE, 0.0);
    assert!(matches!(mesh(&t, &bad), Err(MeshError::BadValue(_))));
    let flat = MeshSpec::new(DVec3::ZERO, DVec3::new(1.0, 0.0, 1.0), 0.1);
    assert!(matches!(mesh(&t, &flat), Err(MeshError::BadValue(_))));
}

#[test]
fn an_empty_region_gives_an_empty_mesh() {
    let mut g = Graph::new();
    let s = g.sphere(1.0).unwrap();
    let far = g.translate(s, DVec3::splat(100.0)).unwrap();
    let t = Tape::new(&g, far).unwrap();
    let (m, _) = mesh(
        &t,
        &MeshSpec::new(DVec3::splat(-2.0), DVec3::splat(2.0), 0.2),
    )
    .unwrap();
    assert!(m.triangles.is_empty() && m.is_closed());
}

// A grid made by hand with a side past 2^31 is refused: `next_power_of_two`
// would wrap to zero.
#[test]
fn a_grid_too_large_for_the_octree_is_refused_not_looped() {
    let mut g = Graph::new();
    let s = g.sphere(1.0).unwrap();
    let t = Tape::new(&g, s).unwrap();
    for dims in [[u32::MAX, 1, 1], [1, (1 << 31) + 1, 1], [0, 4, 4]] {
        let grid = Grid {
            origin: DVec3::ZERO,
            cell: 1.0,
            dims,
        };
        assert_eq!(
            surface_cells(&t, &grid, &Limits::default()).unwrap_err(),
            MeshError::BadValue("grid dimensions"),
            "{dims:?}"
        );
    }
}

/// A field with no surface whose interval bound holds everything: every
/// octree node splits, so only the node limit stops the search early.
#[derive(Debug)]
struct Loose;

impl DistanceLeaf for Loose {
    fn name(&self) -> &str {
        "loose"
    }
    fn kind(&self) -> DistanceKind {
        DistanceKind::Field
    }
    fn eval(&self, _: DVec3) -> f64 {
        1.0
    }
}

// Inner octree nodes are capped too.
#[test]
fn the_octree_node_limit_stops_a_search_over_a_loose_bound() {
    let mut g = Graph::new();
    let l = g.leaf(Arc::new(Loose));
    let t = Tape::new(&g, l).unwrap();
    let grid = Grid::around(DVec3::splat(-10.0), DVec3::splat(10.0), 0.1).unwrap();
    let limits = Limits {
        max_nodes: 5000,
        ..Limits::default()
    };
    assert_eq!(
        surface_cells(&t, &grid, &limits).unwrap_err(),
        MeshError::TooManyNodes { limit: 5000 }
    );
}

/// A unit ball whose field is infinite on the side `x < -0.25`.
#[derive(Debug)]
struct HalfInfinite;

impl DistanceLeaf for HalfInfinite {
    fn name(&self) -> &str {
        "half_infinite"
    }
    fn kind(&self) -> DistanceKind {
        DistanceKind::Field
    }
    fn eval(&self, p: DVec3) -> f64 {
        if p.x < -0.25 {
            f64::INFINITY
        } else {
            p.length() - 1.0
        }
    }
}

// An infinite field value makes no NaN vertex in Surface Nets.
#[test]
fn values_that_are_not_finite_never_make_a_nan_vertex() {
    let mut g = Graph::new();
    let l = g.leaf(Arc::new(HalfInfinite));
    let t = Tape::new(&g, l).unwrap();
    let spec = MeshSpec::new(DVec3::splat(-1.5), DVec3::splat(1.5), 0.25);
    let (m, stats) = mesh(&t, &spec).unwrap();
    assert!(!m.positions.is_empty());
    assert!(m.positions.iter().all(|p| p.is_finite()));
    assert!(m.normals.iter().all(|n| n.is_finite()));
    assert!(stats.non_finite > 0);
    assert!(m.is_closed());
    // The cut side sits next to x = -0.25 (an edge from an infinite corner
    // at the low end gave inf / inf = NaN before).
    let left = m.positions.iter().map(|p| p.x).fold(f64::MAX, f64::min);
    assert!((-0.5..=0.0).contains(&left), "{left}");
}

/// The search over the cores finds the cells the search on one thread
/// finds, in the same order, with the same counts; `par::map` keeps the
/// order of its items.
#[test]
fn the_parallel_search_finds_what_the_serial_one_finds() {
    let order = crate::par::map(
        1000,
        || 0usize,
        |calls, i| {
            *calls += 1;
            i * i
        },
    );
    assert_eq!(order, (0..1000).map(|i| i * i).collect::<Vec<_>>());
    let mut g = Graph::new();
    let gy = g.gyroid(5.0, 0.8).unwrap();
    let block = g.cuboid(DVec3::new(9.0, 7.0, 6.0)).unwrap();
    let r = g.intersection(gy, block).unwrap();
    let t = Tape::new(&g, r).unwrap();
    let grid = Grid::around(
        DVec3::new(-9.0, -7.0, -6.0),
        DVec3::new(9.0, 7.0, 6.0),
        0.25,
    )
    .unwrap();
    let limits = Limits::default();
    let (serial, a) = surface_cells(&t, &grid, &limits).unwrap();
    let (par, b) = crate::search::surface_cells_par(&t, &grid, &limits).unwrap();
    let par: Vec<[u32; 3]> = par.into_iter().map(|(c, _)| c).collect();
    assert_eq!(par, serial);
    assert_eq!(a.cells, b.cells);
    // Past the limit both stop with the same error.
    let tight = Limits {
        max_cells: serial.len() / 2,
        ..Limits::default()
    };
    assert!(matches!(
        crate::search::surface_cells_par(&t, &grid, &tight),
        Err(MeshError::TooManyCells { .. })
    ));
}

/// The thinnest feature an expression knows of: a TPMS wall, a shell, a
/// primitive's least width, scaled as the nodes above scale it.
#[test]
fn the_thinnest_feature_is_read_from_the_expression() {
    let mut g = Graph::new();
    let gy = g.gyroid(11.0, 1.3).unwrap();
    let ball = g.sphere(40.0).unwrap();
    let r = g.intersection(gy, ball).unwrap();
    assert_eq!(g.thinnest(r), Some(1.3));
    let rod = g.cylinder(0.4, 20.0).unwrap();
    let r2 = g.union(r, rod).unwrap();
    assert_eq!(g.thinnest(r2), Some(0.8));
    let half = g.scale(r2, DVec3::splat(0.5)).unwrap();
    assert_eq!(g.thinnest(half), Some(0.4));
    let plane = g.half_space(DVec3::Z, 0.0).unwrap();
    assert_eq!(g.thinnest(plane), None);
    // A wall ramped along the height by a remap alone: its lesser target.
    let up = g.axis(DVec3::ZERO, DVec3::Y).unwrap();
    let wall = g.remap(up, [0.0, 120.0], [2.6, 1.4]).unwrap();
    assert_eq!(g.least_value(wall), Some(1.4));
}

/// Every level uses the one below twice: 2^60 ways lead to the bottom.
#[test]
fn a_ladder_of_shared_nodes_is_read_once() {
    let mut g = Graph::new();
    let up = g.axis(DVec3::ZERO, DVec3::Z).unwrap();
    let (mut a, mut b) = (g.constant(2.0).unwrap(), g.constant(1.5).unwrap());
    for _ in 0..60 {
        (a, b) = (g.mix(a, b, up).unwrap(), g.mix(b, a, up).unwrap());
    }
    assert_eq!(g.least_value(a), Some(1.5));
    // The same with sizes: a ball, and at every level a copy a little
    // smaller, each by another factor.
    let mut part = g.sphere(8.0).unwrap();
    let mut want = 16.0;
    for i in 0..60 {
        let factor = 1.0 - 1e-3 * f64::from(i + 1);
        let less = g.scale(part, DVec3::splat(factor)).unwrap();
        part = g.union(part, less).unwrap();
        want *= factor;
    }
    let got = g.thinnest(part).unwrap();
    assert!((got - want).abs() < 1e-12 * want, "{got} {want}");
}
