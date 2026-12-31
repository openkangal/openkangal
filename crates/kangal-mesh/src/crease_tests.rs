// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sharp creases from booleans of two fields come out straight: the
//! dual-contouring vertices of the cells a crease crosses lie on it, so the
//! mesh does not saw-tooth along it (docs/design/implicit-core.md §11.2).

use super::*;
use glam::DVec3;
use kangal_implicit::{GradEval, Graph, Limits, NodeId, Tape};

fn tape(g: &Graph, root: NodeId) -> Tape {
    Tape::new(g, root).expect("tape")
}

/// `|f| / |∇f|` of `t` at `p`: the first-order distance from its zero set.
fn off(ge: &mut GradEval, t: &Tape, p: DVec3) -> f64 {
    let (v, g) = ge.eval(t, p);
    let len = g.length();
    // Where an exact distance is not smooth its gradient may vanish: the
    // value is the distance there.
    if len > 1e-12 {
        v.abs() / len
    } else {
        v.abs()
    }
}

/// What a crease measures on a mesh of `max(a, b)`.
#[derive(Debug)]
struct Crease {
    /// Points of the exact crease (both zero) found near the mesh.
    points: usize,
    /// The largest distance of those from the mesh: a crease cut across
    /// by the triangles (vertices beside it, not on it) shows here.
    worst_gap: f64,
    /// The largest distance from the shape of points spread over the
    /// triangles (ten per triangle, edge midpoints included).
    worst_point: f64,
    /// Crease points farther than a tenth and a quarter of a cell.
    gaps: [usize; 2],
}

/// The distance from `p` to the triangle `[a, b, c]`.
fn to_triangle(p: DVec3, [a, b, c]: [DVec3; 3]) -> f64 {
    let n = (b - a).cross(c - a);
    let inside = [(a, b), (b, c), (c, a)]
        .iter()
        .all(|&(u, v)| (v - u).cross(p - u).dot(n) >= 0.0);
    if inside && n.length_squared() > 0.0 {
        return (p - a).dot(n).abs() / n.length();
    }
    [(a, b), (b, c), (c, a)]
        .iter()
        .map(|&(u, v)| {
            let d = v - u;
            let t = ((p - u).dot(d) / d.length_squared().max(1e-300)).clamp(0.0, 1.0);
            p.distance(u + d * t)
        })
        .fold(f64::INFINITY, f64::min)
}

/// The point where `a` and `b` are both zero near `p` (Gauss-Newton on
/// the two equations, least-norm steps), if it converges close by.
fn on_crease(ge: &mut GradEval, a: &Tape, b: &Tape, p: DVec3, cell: f64) -> Option<DVec3> {
    let mut x = p;
    // The normals of the last step (an exact distance may have no
    // gradient on its zero set).
    let mut normals = (DVec3::ZERO, DVec3::ZERO);
    for _ in 0..30 {
        let (va, ga) = ge.eval(a, x);
        let (vb, gb) = ge.eval(b, x);
        if va.abs() < 1e-10 && vb.abs() < 1e-10 {
            // A crease, not a touch: the surfaces meet at 30° or more (a
            // sheet grazing a plane makes a loop smaller than a cell,
            // which no mesh of that cell can follow).
            let sin = normals.0.cross(normals.1).length();
            return (x.distance(p) < cell && sin >= 0.5).then_some(x);
        }
        normals = (ga.normalize_or_zero(), gb.normalize_or_zero());
        // dx = Jᵀ (J Jᵀ)⁻¹ (−f) with J the two gradients as rows.
        let (aa, ab, bb) = (ga.dot(ga), ga.dot(gb), gb.dot(gb));
        let det = aa * bb - ab * ab;
        if !(det > 1e-12 * aa * bb) {
            return None;
        }
        let la = (-va * bb + vb * ab) / det;
        let lb = (-vb * aa + va * ab) / det;
        x += ga * la + gb * lb;
    }
    None
}

/// Measures the crease of the zero sets of `a` and `b` on `mesh`, and how
/// far the mesh lies from `shape` (the boolean as meshed).
/// Only crease points inside `[lo, hi]` count.
fn crease(
    mesh: &MeshBody,
    shape: &Tape,
    (a, b): (&Tape, &Tape),
    (lo, hi): (DVec3, DVec3),
    cell: f64,
) -> Crease {
    let mut ge = GradEval::new();
    // Triangles by the cells their boxes touch.
    let key = |p: DVec3| (p / cell).floor().as_ivec3();
    let mut bins: std::collections::HashMap<glam::IVec3, Vec<usize>> = Default::default();
    for (i, t) in mesh.triangles.iter().enumerate() {
        let c = mesh.corners(t).unwrap();
        let (lo, hi) = (key(c[0].min(c[1]).min(c[2])), key(c[0].max(c[1]).max(c[2])));
        for x in lo.x..=hi.x {
            for y in lo.y..=hi.y {
                for z in lo.z..=hi.z {
                    bins.entry(glam::IVec3::new(x, y, z)).or_default().push(i);
                }
            }
        }
    }
    let to_mesh = |p: DVec3| {
        let k = key(p);
        let mut best = f64::INFINITY;
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let Some(list) = bins.get(&(k + glam::IVec3::new(dx, dy, dz))) else {
                        continue;
                    };
                    for &i in list {
                        let c = mesh.corners(&mesh.triangles[i]).unwrap();
                        best = best.min(to_triangle(p, c));
                    }
                }
            }
        }
        best
    };
    // Crease points: from every vertex within a cell of both surfaces, and
    // from the midpoints of the edges round it.
    let mut points = 0;
    let mut worst_gap = 0.0f64;
    let mut gaps = [0; 2];
    let mut seeds: Vec<DVec3> = mesh.positions.clone();
    for t in &mesh.triangles {
        let [p, q, r] = mesh.corners(t).unwrap();
        seeds.extend([(p + q) * 0.5, (q + r) * 0.5, (r + p) * 0.5]);
    }
    for p in seeds {
        if off(&mut ge, a, p) > cell || off(&mut ge, b, p) > cell {
            continue;
        }
        let found = on_crease(&mut ge, a, b, p, cell);
        if let Some(x) = found.filter(|x| x.cmpge(lo).all() && x.cmple(hi).all()) {
            points += 1;
            let g = to_mesh(x);
            worst_gap = worst_gap.max(g);
            gaps[0] += usize::from(g > 0.1 * cell);
            gaps[1] += usize::from(g > 0.25 * cell);
        }
    }
    let mut worst_point = 0.0f64;
    let weights = [
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
        [0.5, 0.5, 0.0],
        [0.0, 0.5, 0.5],
        [0.5, 0.0, 0.5],
        [1.0 / 3.0, 1.0 / 3.0, 1.0 / 3.0],
        [0.25, 0.25, 0.5],
        [0.25, 0.5, 0.25],
        [0.5, 0.25, 0.25],
    ];
    for t in &mesh.triangles {
        let [p, q, r] = mesh.corners(t).unwrap();
        for w in weights {
            let x = p * w[0] + q * w[1] + r * w[2];
            worst_point = worst_point.max(off(&mut ge, shape, x));
        }
    }
    Crease {
        points,
        worst_gap,
        worst_point,
        gaps,
    }
}

/// What a crease must keep, in cells and shares of the crease points.
struct Bounds {
    /// The largest distance of a crease point from the mesh, if bounded.
    gap: Option<f64>,
    /// The share of crease points farther than a tenth of a cell.
    tenth: f64,
    /// The share farther than a quarter of a cell.
    quarter: f64,
    /// The largest distance of a triangle's point from the shape, if
    /// bounded.
    point: Option<f64>,
}

/// Meshes `a ∩ b` for export and checks its crease against `bounds`; the
/// deviation stays under the tolerance (half a cell) in every case.
fn check(
    name: &str,
    g: &Graph,
    (a, b): (NodeId, NodeId),
    (lo, hi): (DVec3, DVec3),
    cell: f64,
    bounds: Bounds,
) {
    let mut g = g.clone();
    let shape = g.intersection(a, b).unwrap();
    let (ts, ta, tb) = (tape(&g, shape), tape(&g, a), tape(&g, b));
    let c = convert(&ts, lo, hi, cell, Quality::Export, Limits::default()).unwrap();
    assert!(c.topology.is_watertight(), "{name}: {:?}", c.topology);
    assert!(c.topology.is_manifold(), "{name}: {:?}", c.topology);
    // The shape as it was meshed: cut off at the box grown by two cells.
    let pad = DVec3::splat(2.0 * cell);
    let clipped = ts.clipped(lo - pad, hi + pad);
    let m = crease(&c.mesh, &clipped, (&ta, &tb), (lo, hi), cell);
    let shares = m.gaps.map(|n| n as f64 / m.points.max(1) as f64);
    let report = format!(
        "{name}: {m:?}, shares {shares:?}, fallbacks {}, deviation {}",
        c.stats.qef_fallbacks, c.deviation
    );
    eprintln!("{report}");
    assert!(m.points > 50, "the crease was found: {report}");
    if let Some(gap) = bounds.gap {
        assert!(
            m.worst_gap <= gap * cell,
            "the mesh cuts the crease: {report}"
        );
    }
    assert!(shares[0] <= bounds.tenth, "crease off by a tenth: {report}");
    assert!(
        shares[1] <= bounds.quarter,
        "crease off by a quarter: {report}"
    );
    if let Some(point) = bounds.point {
        assert!(
            m.worst_point <= point * cell,
            "the mesh leaves the shape: {report}"
        );
    }
    assert!(
        c.deviation <= 0.5 * cell,
        "deviation over the tolerance: {report}"
    );
}

#[test]
fn a_box_cut_by_a_slanted_plane_has_straight_creases() {
    let mut g = Graph::new();
    let a = g
        .cuboid_between(
            DVec3::new(-5.03, -4.11, -3.07),
            DVec3::new(5.21, 4.37, 3.13),
        )
        .unwrap();
    let b = g.half_space(DVec3::new(0.31, 0.83, 0.47), 1.13).unwrap();
    let (lo, hi) = (DVec3::splat(-6.0), DVec3::splat(6.0));
    // Flat sides: the crease is exact up to the cell's corners.
    let bounds = Bounds {
        gap: Some(0.1),
        tenth: 0.0,
        quarter: 0.0,
        point: Some(0.05),
    };
    check("box ∩ plane", &g, (a, b), (lo, hi), 0.5, bounds);
}

#[test]
fn a_cylinder_cut_by_a_slanted_plane_has_a_straight_crease() {
    let mut g = Graph::new();
    let a = g.cylinder(4.3, 12.0).unwrap();
    let b = g.half_space(DVec3::new(0.21, -0.37, 0.9), 0.77).unwrap();
    let (lo, hi) = (DVec3::splat(-7.0), DVec3::splat(7.0));
    // A curved side: a crease that passes a cell between its corners
    // (none of them inside) leaves a short chord.
    let bounds = Bounds {
        gap: Some(0.25),
        tenth: 0.02,
        quarter: 0.0,
        point: Some(0.15),
    };
    check("cylinder ∩ plane", &g, (a, b), (lo, hi), 0.5, bounds);
}

#[test]
fn a_gyroid_sheet_cut_by_a_slab_has_straight_creases() {
    // The lamp's lattice: cell 18, strut 2.2, meshed at 0.6.
    let mut g = Graph::new();
    let a = g.gyroid(18.0, 2.2).unwrap();
    let top = g.half_space(DVec3::new(0.12, 0.05, 1.0), 3.37).unwrap();
    let bottom = g.half_space(DVec3::new(-0.08, 0.1, -1.0), 3.61).unwrap();
    let slab = g.intersection(top, bottom).unwrap();
    let (lo, hi) = (DVec3::new(-18.0, -18.0, -6.0), DVec3::new(18.0, 18.0, 6.0));
    // A sheet that grazes the plane has loops and fins smaller than a cell,
    // which no mesh of that cell follows: shares, not a maximum.
    let bounds = Bounds {
        gap: None,
        tenth: 0.05,
        quarter: 0.006,
        point: None,
    };
    check("gyroid ∩ slab", &g, (a, slab), (lo, hi), 0.6, bounds);
}

#[test]
fn a_lattice_wall_has_straight_creases_on_both_skins() {
    // The lamp's wall: a shell 4 thick of a round body, cut by the gyroid
    // sheet (cell 18, strut 2.2), meshed at 0.6; a piece of it.
    let mut g = Graph::new();
    let body = g.cylinder(40.0, 200.0).unwrap();
    let wall = g.shell(body, 4.0).unwrap();
    let a = g.gyroid(18.0, 2.2).unwrap();
    let (lo, hi) = (DVec3::new(25.0, 0.0, -12.0), DVec3::new(41.0, 25.0, 12.0));
    let bounds = Bounds {
        gap: None,
        tenth: 0.06,
        quarter: 0.006,
        point: None,
    };
    check("wall ∩ gyroid", &g, (wall, a), (lo, hi), 0.6, bounds);
}

#[test]
fn the_minimiser_kept_in_the_cell_stays_on_a_crease_near_its_corner() {
    // The crease y = 0.98, x + z = 1.9 crosses the unit cell near its
    // corner (1, 1, 1); the crossings' mass point lies far from it, so the
    // crease's point nearest the mass point is outside the cell (x = 1.4).
    let mut q = qef::Qef::default();
    let slant = DVec3::new(1.0, 0.0, 1.0).normalize();
    q.add(DVec3::new(0.95, 0.2, 0.95), slant);
    q.add(DVec3::new(0.9, 0.6, 1.0), slant);
    q.add(DVec3::new(1.0, 0.98, 0.0), DVec3::Y);
    q.add(DVec3::new(0.95, 0.98, 0.0), DVec3::Y);
    let free = q.solve().unwrap();
    assert!(free.x > 1.0, "the free minimiser leaves the cell: {free}");
    let (lo, hi) = (DVec3::ZERO, DVec3::ONE);
    let x = q.solve_in_box(lo, hi).unwrap();
    assert!(x.cmpge(lo).all() && x.cmple(hi).all(), "{x}");
    assert!((x.y - 0.98).abs() < 1e-3, "{x}");
    assert!((x.x + x.z - 1.9).abs() < 1e-3, "{x}");
    // Every candidate the mesher tries lies in the cell; the first that
    // keeps features is that point.
    assert!(q
        .candidates(lo, hi)
        .all(|(c, _)| c.cmpge(lo).all() && c.cmple(hi).all()));
    let first = q.candidates(lo, hi).next().unwrap().0;
    assert!(first.distance(x) < 1e-9, "{first} vs {x}");
}
