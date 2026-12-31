// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the mesh bodies, the meshers, the repair and the booleans.

use super::*;
use glam::DVec3;
use kangal_implicit::{Graph, Limits, Tape};

fn tape(g: &Graph, root: kangal_implicit::NodeId) -> Tape {
    Tape::new(g, root).expect("tape")
}

/// An axis-aligned box mesh of 12 triangles, outward.
fn cube(lo: DVec3, hi: DVec3) -> MeshBody {
    let p = |i: usize| {
        DVec3::new(
            if i & 1 == 0 { lo.x } else { hi.x },
            if i & 2 == 0 { lo.y } else { hi.y },
            if i & 4 == 0 { lo.z } else { hi.z },
        )
    };
    let quads = [
        [0, 2, 3, 1], // z low
        [4, 5, 7, 6], // z high
        [0, 1, 5, 4], // y low
        [2, 6, 7, 3], // y high
        [0, 4, 6, 2], // x low
        [1, 3, 7, 5], // x high
    ];
    let mut triangles = Vec::new();
    for q in quads {
        triangles.push([q[0], q[1], q[2]]);
        triangles.push([q[0], q[2], q[3]]);
    }
    MeshBody {
        positions: (0..8).map(p).collect(),
        triangles,
    }
}

#[test]
fn a_cube_is_a_closed_manifold_and_measures_right() {
    let m = cube(DVec3::ZERO, DVec3::new(2.0, 3.0, 4.0));
    let t = m.topology();
    assert!(t.is_watertight() && t.is_manifold(), "{t:?}");
    assert!((m.volume() - 24.0).abs() < 1e-12);
    assert!((m.area() - 2.0 * (6.0 + 8.0 + 12.0)).abs() < 1e-12);
    assert_eq!(m.bounds(), Some((DVec3::ZERO, DVec3::new(2.0, 3.0, 4.0))));
}

#[test]
fn topology_names_holes_and_flips() {
    let mut m = cube(DVec3::ZERO, DVec3::ONE);
    m.triangles.pop();
    let t = m.topology();
    assert!(!t.is_watertight());
    assert_eq!(t.boundary_edges, 3, "{t:?}");
    let mut m = cube(DVec3::ZERO, DVec3::ONE);
    m.triangles[0].swap(1, 2);
    let t = m.topology();
    assert!(!t.is_watertight());
    assert!(t.misoriented_edges > 0, "{t:?}");
}

#[test]
fn two_cubes_sharing_an_edge_are_parted_by_the_repair() {
    // Two unit cubes touching along the edge x = 1, y = 1, welded into one
    // mesh: the edge carries four triangles, its ends two fans each.
    let a = cube(DVec3::ZERO, DVec3::ONE);
    let b = cube(DVec3::new(1.0, 1.0, 0.0), DVec3::new(2.0, 2.0, 1.0));
    let soup: Vec<[DVec3; 3]> = [&a, &b]
        .iter()
        .flat_map(|m| m.triangles.iter().map(|t| m.corners(t).unwrap()))
        .collect();
    let mut m = weld(&soup, 1e-9);
    let before = m.topology();
    assert!(before.is_watertight(), "{before:?}");
    assert_eq!(before.non_manifold_edges, 1, "{before:?}");
    assert!(!before.is_manifold());
    let r = make_manifold(&mut m);
    assert_eq!(r.edges_split, 1);
    assert_eq!(r.vertices_split, 2, "both ends of the edge are copied");
    let after = m.topology();
    assert!(after.is_manifold(), "{after:?}");
    assert!((m.volume() - 2.0).abs() < 1e-12, "no vertex moved");
}

#[test]
fn a_sphere_meshes_watertight_in_both_qualities() {
    let mut g = Graph::new();
    let s = g.sphere(10.0).unwrap();
    let t = tape(&g, s);
    for q in [Quality::Preview, Quality::Export] {
        let c = convert(
            &t,
            DVec3::splat(-10.0),
            DVec3::splat(10.0),
            0.75,
            q,
            Limits::default(),
        )
        .unwrap();
        assert!(c.topology.is_manifold(), "{q:?}: {:?}", c.topology);
        let v = 4.0 / 3.0 * std::f64::consts::PI * 1000.0;
        assert!(
            (c.mesh.volume() - v).abs() / v < 0.01,
            "{q:?}: {}",
            c.mesh.volume()
        );
        assert!(c.deviation < 0.05, "{q:?}: deviation {}", c.deviation);
    }
}

#[test]
fn dual_contouring_keeps_the_corners_of_a_box() {
    // Two boxes: one whose sides fall inside cells (Surface Nets rounds the
    // corner by about a cell, dual contouring puts a vertex on it), and one
    // whose sides lie on grid planes, so every crossing sits on a grid corner
    // where the exact box distance is not smooth (its gradient vanishes there).
    let lo = DVec3::new(0.13, 0.27, 0.41);
    for size in [DVec3::new(10.07, 6.19, 4.33), DVec3::new(10.0, 6.0, 4.0)] {
        let hi = lo + size;
        let mut g = Graph::new();
        let b = g.cuboid_between(lo, hi).unwrap();
        let t = tape(&g, b);
        let corner_gap = |m: &MeshBody| {
            m.positions
                .iter()
                .map(|p| p.distance(hi))
                .fold(f64::INFINITY, f64::min)
        };
        let preview = convert(&t, lo, hi, 0.5, Quality::Preview, Limits::default()).unwrap();
        let export = convert(&t, lo, hi, 0.5, Quality::Export, Limits::default()).unwrap();
        assert!(
            export.topology.is_manifold(),
            "{size}: {:?}",
            export.topology
        );
        assert_eq!(export.stats.qef_fallbacks, 0, "{size}");
        assert_eq!(export.stats.non_finite, 0, "{size}");
        assert!(
            corner_gap(&export.mesh) < 1e-6,
            "{size}: corner kept: {}",
            corner_gap(&export.mesh)
        );
        assert!(
            corner_gap(&preview.mesh) > 0.05,
            "{size}: the preview rounds it"
        );
        let v = size.x * size.y * size.z;
        assert!(
            (export.mesh.volume() - v).abs() < 1e-6 * v,
            "{size}: {} vs {v}",
            export.mesh.volume()
        );
        assert!(export.deviation < 1e-6, "{size}: {}", export.deviation);
        assert!((preview.mesh.volume() - v).abs() > (export.mesh.volume() - v).abs());
    }
}

#[test]
fn a_gyroid_block_meshes_to_a_manifold() {
    let mut g = Graph::new();
    let gy = g.gyroid(6.0, 0.8).unwrap();
    let block = g.cuboid(DVec3::new(15.0, 10.0, 6.0)).unwrap();
    let r = g.intersection(gy, block).unwrap();
    let t = tape(&g, r);
    let c = convert(
        &t,
        DVec3::new(-15.0, -10.0, -6.0),
        DVec3::new(15.0, 10.0, 6.0),
        0.3,
        Quality::Export,
        Limits::default(),
    )
    .unwrap();
    assert!(c.topology.is_watertight(), "{:?}", c.topology);
    assert!(c.topology.is_manifold(), "{:?}", c.topology);
    assert!(c.mesh.volume() > 0.0);
    // A gyroid has about 3.09 L² of surface per cell L³, so a wall of
    // thickness t fills about 3.09 t / L of the block: 0.41 here.
    let fill = c.mesh.volume() / (30.0 * 20.0 * 12.0);
    let expected = 3.09 * 0.8 / 6.0;
    assert!(
        (fill - expected).abs() < 0.05 * expected,
        "fill {fill}, about {expected}"
    );
    // Every vertex on the surface (dual contouring at cut walls once put
    // vertices where the tangent planes of a wall and the block's sides
    // met, a third of a cell off), every triangle within half a cell.
    assert!(c.stats.max_vertex_error < 0.05 * 0.3, "{:?}", c.stats);
    assert!(c.deviation < 0.5 * 0.3, "deviation {}", c.deviation);
    assert_eq!(c.repair, Repair::default(), "manifold as meshed");
}

#[test]
fn limits_stop_a_mesh_that_is_too_fine() {
    let mut g = Graph::new();
    let s = g.sphere(10.0).unwrap();
    let t = tape(&g, s);
    let limits = Limits {
        max_cells: 1000,
        ..Limits::default()
    };
    let e = convert(
        &t,
        DVec3::splat(-10.0),
        DVec3::splat(10.0),
        0.1,
        Quality::Export,
        limits,
    )
    .unwrap_err();
    assert_eq!(e, kangal_implicit::MeshError::TooManyCells { limit: 1000 });
    assert!(convert(
        &t,
        DVec3::ONE,
        DVec3::ZERO,
        0.1,
        Quality::Preview,
        Limits::default()
    )
    .is_err());
    assert!(convert(
        &t,
        DVec3::ZERO,
        DVec3::ONE,
        0.0,
        Quality::Preview,
        Limits::default()
    )
    .is_err());
}

#[test]
fn mesh_booleans_of_two_boxes() {
    let a = cube(DVec3::ZERO, DVec3::splat(2.0));
    let b = cube(DVec3::ONE, DVec3::splat(3.0));
    let u = boolean(&a, &b, MeshOp::Union).unwrap();
    let d = boolean(&a, &b, MeshOp::Difference).unwrap();
    let i = boolean(&a, &b, MeshOp::Intersection).unwrap();
    for (m, v) in [(&u, 15.0), (&d, 7.0), (&i, 1.0)] {
        assert!(m.topology().is_manifold(), "{:?}", m.topology());
        assert!((m.volume() - v).abs() < 1e-9, "{} vs {v}", m.volume());
    }
    let mut open = a.clone();
    open.triangles.pop();
    assert_eq!(
        boolean(&open, &b, MeshOp::Union),
        Err(MeshBooleanError::NotManifold(0))
    );
}

#[test]
fn a_mesh_boolean_of_two_meshed_spheres_is_closed() {
    let mut g = Graph::new();
    let s = g.sphere(5.0).unwrap();
    let t = tape(&g, s);
    let c = convert(
        &t,
        DVec3::splat(-5.0),
        DVec3::splat(5.0),
        0.5,
        Quality::Export,
        Limits::default(),
    )
    .unwrap();
    let shifted = |dx: f64| {
        let mut m = c.mesh.clone();
        for p in &mut m.positions {
            p.x += dx;
        }
        m
    };
    let one = c.mesh.volume();
    // Apart (centres 12 apart): the union is both, exactly.
    let u = boolean(&c.mesh, &shifted(12.0), MeshOp::Union).unwrap();
    assert!(u.topology().is_watertight() && u.topology().is_manifold());
    assert!(
        (u.volume() - 2.0 * one).abs() < 1e-6 * u.volume(),
        "{}",
        u.volume()
    );
    // Overlapping (centres 6 apart): both less the lens they share,
    // π (4r + d)(2r − d)² / 12, to the mesh's accuracy.
    let (r, d) = (5.0f64, 6.0f64);
    let lens = std::f64::consts::PI * (4.0 * r + d) * (2.0 * r - d).powi(2) / 12.0;
    let u = boolean(&c.mesh, &shifted(d), MeshOp::Union).unwrap();
    assert!(u.topology().is_watertight() && u.topology().is_manifold());
    let want = 2.0 * one - lens;
    assert!(
        (u.volume() - want).abs() < 0.01 * want,
        "{} vs {want}",
        u.volume()
    );
    let i = boolean(&c.mesh, &shifted(d), MeshOp::Intersection).unwrap();
    assert!(
        (i.volume() - lens).abs() < 0.03 * lens,
        "{} vs {lens}",
        i.volume()
    );
}

#[test]
fn stl_has_one_record_per_triangle() {
    let m = cube(DVec3::ZERO, DVec3::ONE);
    let stl = m.to_stl("box");
    assert_eq!(stl.len(), 84 + 50 * 12);
    assert_eq!(&stl[80..84], &12u32.to_le_bytes());
}

#[test]
fn eigen_of_a_symmetric_matrix() {
    let a = [[4.0, 1.0, 0.5], [1.0, 3.0, 0.2], [0.5, 0.2, 1.0]];
    let (vals, vecs) = qef::eigen(a);
    let m = glam::DMat3::from_cols_array_2d(&a);
    for k in 0..3 {
        let r = m * vecs[k] - vecs[k] * vals[k];
        assert!(r.length() < 1e-9, "{k}: {r}");
        assert!((vecs[k].length() - 1.0).abs() < 1e-12);
    }
}

#[test]
fn two_sheets_in_one_cell_get_a_vertex_each() {
    // Two small balls round opposite corners of one cell (grid corners
    // (0, 0, 0) and (0.5, 0.5, 0.5) for this box and cell): the cell holds a
    // piece of each. One vertex per cell joined them there (a vertex of two
    // fans, parted afterwards into copies at one point, which an STL welds
    // back). One vertex per patch keeps them apart: a 2-manifold as meshed,
    // every vertex its own point, eight round each ball.
    let mut g = Graph::new();
    let a = g.sphere(0.3).unwrap();
    let b = g.sphere(0.3).unwrap();
    let b = g.translate(b, DVec3::splat(0.5)).unwrap();
    let u = g.union(a, b).unwrap();
    let t = tape(&g, u);
    for q in [Quality::Preview, Quality::Export] {
        let c = convert(
            &t,
            DVec3::splat(-1.0),
            DVec3::splat(1.0),
            0.5,
            q,
            Limits::default(),
        )
        .unwrap();
        assert!(c.topology.is_watertight(), "{q:?}: {:?}", c.topology);
        assert!(c.topology.is_manifold(), "{q:?}: {:?}", c.topology);
        assert_eq!(c.repair, Repair::default(), "{q:?}");
        assert_eq!(c.mesh.positions.len(), 16, "{q:?}");
        assert_eq!(c.mesh.triangles.len(), 24, "{q:?}");
        let soup: Vec<[DVec3; 3]> = c
            .mesh
            .triangles
            .iter()
            .map(|t| c.mesh.corners(t).unwrap())
            .collect();
        let welded = weld(&soup, 1e-9);
        assert_eq!(welded.positions.len(), 16, "{q:?}");
        assert!(welded.topology().is_manifold(), "{q:?}");
        assert!(c.mesh.volume() > 0.0, "{q:?}");
    }
}

/// An STL as a reader welds it: corners with the same bytes are one vertex.
fn stl_welded(stl: &[u8]) -> MeshBody {
    let n = u32::from_le_bytes(stl[80..84].try_into().unwrap()) as usize;
    let mut soup = Vec::with_capacity(n);
    for i in 0..n {
        let at = 84 + 50 * i + 12;
        let corner = |k: usize| {
            let f = |j: usize| {
                let o = at + 12 * k + 4 * j;
                f32::from_le_bytes(stl[o..o + 4].try_into().unwrap()) as f64
            };
            DVec3::new(f(0), f(1), f(2))
        };
        soup.push([corner(0), corner(1), corner(2)]);
    }
    // Welding at a tolerance below any f32 step: equal bytes only.
    let mut mesh = MeshBody::default();
    let mut index: std::collections::HashMap<[u64; 3], u32> = Default::default();
    for t in soup {
        let tri = t.map(|p| {
            *index
                .entry([p.x.to_bits(), p.y.to_bits(), p.z.to_bits()])
                .or_insert_with(|| {
                    mesh.positions.push(p);
                    mesh.positions.len() as u32 - 1
                })
        });
        mesh.triangles.push(tri);
    }
    mesh
}

#[test]
fn a_skin_plane_on_the_grid_stays_watertight_when_written() {
    // A bracket in small: a gyroid fill with a skin whose inner planes (1.5 in
    // from the sides) lie on grid planes of the 0.5 cell. Two cells put their
    // vertices on the same corner where a wall meets the skin, a
    // hundred-millionth apart: in f32 one point, and an STL welded by its bytes
    // would have slivers and edges used twice.
    let (lo, hi) = (DVec3::ZERO, DVec3::new(24.0, 16.0, 16.0));
    let mut g = Graph::new();
    let gy = g.gyroid(8.0, 1.0).unwrap();
    let block = g.cuboid_between(lo, hi).unwrap();
    let fill = g.intersection(gy, block).unwrap();
    let skin = g.shell(block, 1.5).unwrap();
    let r = g.union(fill, skin).unwrap();
    let t = tape(&g, r);
    for q in [Quality::Export, Quality::Preview] {
        let c = convert(&t, lo, hi, 0.5, q, Limits::default()).unwrap();
        assert!(c.topology.is_manifold(), "{q:?}: {:?}", c.topology);
        let read = stl_welded(&c.mesh.to_stl("t"));
        let top = read.topology();
        assert!(
            top.is_watertight() && top.is_manifold(),
            "{q:?}: {top:?} {:?}",
            c.cleanup
        );
        assert_eq!(read.positions.len(), c.mesh.positions.len(), "{q:?}");
        // No sliver left: every triangle has some height.
        let eps = separation(&c.mesh, 0.5);
        for tri in &c.mesh.triangles {
            let [a, b, d] = c.mesh.corners(tri).unwrap();
            let long = [a.distance(b), b.distance(d), d.distance(a)]
                .into_iter()
                .fold(0.0, f64::max);
            let h = (b - a).cross(d - a).length() / long;
            assert!(
                h >= eps * 0.999,
                "{q:?}: height {h} < {eps}: {a} {b} {d} {:?}",
                c.cleanup
            );
        }
    }
    // Without the cleanup the written mesh is not what was held: the case
    // is really there.
    let pad = DVec3::splat(1.0);
    let (mut raw, _) = contour(&t, &ContourSpec::export(lo - pad, hi + pad, 0.5)).unwrap();
    make_manifold(&mut raw);
    assert!(raw.topology().is_manifold());
    assert!(
        !raw.written().topology().is_manifold(),
        "{:?}",
        raw.written().topology()
    );
}

#[test]
fn finish_collapses_a_needle_and_parts_copies_at_one_point() {
    // A cube with one corner doubled a micron-tenth apart by a needle
    // triangle pair: collapsed back into one vertex.
    let mut m = cube(DVec3::ZERO, DVec3::ONE);
    let v = m.positions.len() as u32;
    m.positions.push(DVec3::new(1.0, 1.0, 1.0 - 1e-8));
    // Split the edge (3, 7) at the new vertex: both its triangles.
    let mut tris = Vec::new();
    for t in &m.triangles {
        let k = (0..3).find(|&k| {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            (a, b) == (3, 7) || (a, b) == (7, 3)
        });
        match k {
            Some(k) => {
                let (a, b, c) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
                tris.push([a, v, c]);
                tris.push([v, b, c]);
            }
            None => tris.push(*t),
        }
    }
    m.triangles = tris;
    assert!(m.topology().is_manifold());
    assert!(!m.written().topology().is_watertight(), "slivers in f32");
    let eps = separation(&m, 0.1);
    let c = finish(&mut m, eps);
    assert_eq!(c.edges_collapsed, 1, "{c:?}");
    assert_eq!(m.triangles.len(), 12);
    assert!(m.written().topology().is_manifold());
    assert!((m.volume() - 1.0).abs() < 1e-6);
    // Two cubes touching along an edge, parted by the repair into copies
    // at one point: an STL welded them back. Finished, the copies stand
    // apart and the written mesh is a 2-manifold.
    let a = cube(DVec3::ZERO, DVec3::ONE);
    let b = cube(DVec3::new(1.0, 1.0, 0.0), DVec3::new(2.0, 2.0, 1.0));
    let soup: Vec<[DVec3; 3]> = [&a, &b]
        .iter()
        .flat_map(|m| m.triangles.iter().map(|t| m.corners(t).unwrap()))
        .collect();
    let mut m = weld(&soup, 1e-9);
    make_manifold(&mut m);
    assert!(m.topology().is_manifold());
    assert!(
        !m.written().topology().is_manifold(),
        "the copies weld back"
    );
    let eps = separation(&m, 0.1);
    let c = finish(&mut m, eps);
    assert_eq!(c.vertices_moved, 2, "{c:?}");
    assert!(m.written().topology().is_manifold());
    assert!((m.volume() - 2.0).abs() < 1e-4);
}

#[test]
fn finish_flips_a_cap() {
    // The top of a box (z = 1: [4, 5, 7] and [4, 7, 6]) with a vertex a
    // nanometre beside the diagonal 4-7, on the side of 6: the triangle
    // [4, 7, v] stands on the diagonal with no height (a cap).
    let mut m = cube(DVec3::ZERO, DVec3::ONE);
    let v = m.positions.len() as u32;
    m.positions.push(DVec3::new(0.5, 0.5 + 1e-9, 1.0));
    let top = m.triangles.iter().position(|t| *t == [4, 7, 6]).unwrap();
    m.triangles[top] = [4, 7, v];
    m.triangles.push([4, v, 6]);
    m.triangles.push([v, 7, 6]);
    assert!(m.topology().is_manifold(), "{:?}", m.topology());
    let c = finish(&mut m, 1e-6);
    assert_eq!(c.caps_flipped, 1, "{c:?}");
    for tri in &m.triangles {
        let [a, b, d] = m.corners(tri).unwrap();
        assert!((b - a).cross(d - a).length() > 1e-3, "{tri:?}");
    }
    assert!(m.topology().is_manifold());
    assert!((m.volume() - 1.0).abs() < 1e-9);
}

#[test]
fn the_separation_is_a_number_at_any_size() {
    for size in [1.0, 1e6, f64::from(f32::MAX), 1e300] {
        let mut m = MeshBody::default();
        m.positions.push(DVec3::new(-size, 0.0, 0.0));
        let eps = separation(&m, 0.5);
        assert!(eps.is_finite() && eps > 0.0, "{size}: {eps}");
    }
}
