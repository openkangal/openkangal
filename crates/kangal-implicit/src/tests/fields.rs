// SPDX-License-Identifier: AGPL-3.0-or-later
//! Field nodes, graded TPMS and beam lattices (design note §12).

use super::Rng;
use crate::lattice::{beams, find_lattice, struts_in, Cap};
use crate::{
    mesh, BrepDistance, CellGrading, DistanceKind, DistanceLeaf, FaceDistance, Graph, LatticeKind,
    MeshError, MeshSpec, Tape, TpmsKind,
};
use glam::DVec3;
use std::f64::consts::PI;

fn seg(p: DVec3, a: DVec3, b: DVec3) -> f64 {
    let d = b - a;
    let t = ((p - a).dot(d) / d.length_squared()).clamp(0.0, 1.0);
    (p - a - d * t).length()
}

#[test]
fn field_nodes_have_their_values() {
    let mut g = Graph::new();
    let o = DVec3::new(1.0, 2.0, 3.0);
    let ax = g.axis(o, DVec3::new(0.0, 0.0, 2.0)).unwrap();
    let ramp = g.ramp(ax, [0.0, 10.0], [2.0, 0.5]).unwrap();
    let five = g.constant(5.0).unwrap();
    let s = g.sphere(4.0).unwrap();
    let near = g.distance_to(s).unwrap();
    let sum = g.add_nodes(ax, five).unwrap();
    let prod = g.mul_nodes(ax, five).unwrap();
    let mix = g.mix(five, s, ramp).unwrap();
    let t = |n| Tape::new(&g, n).unwrap();
    let mut r = Rng::new(51);
    for _ in 0..200 {
        let p = r.point(DVec3::splat(-12.0), DVec3::splat(12.0));
        let z = p.z - 3.0;
        assert!((t(ax).eval(p) - z).abs() < 1e-12);
        let want = 2.0 + (0.5 - 2.0) * (z / 10.0).clamp(0.0, 1.0);
        assert!((t(ramp).eval(p) - want).abs() < 1e-12, "{p}");
        assert!((t(near).eval(p) - (p.length() - 4.0).abs()).abs() < 1e-12);
        assert!((t(sum).eval(p) - (z + 5.0)).abs() < 1e-12);
        assert!((t(prod).eval(p) - 5.0 * z).abs() < 1e-12);
        let m = 5.0 + (p.length() - 4.0 - 5.0) * want.clamp(0.0, 1.0);
        assert!((t(mix).eval(p) - m).abs() < 1e-12);
    }
    // Kinds: a coordinate is exact, |d| a bound, arithmetic a field.
    let k = |n| g.kind(n).unwrap();
    assert_eq!(
        [ax, near, sum, prod, mix, five].map(k),
        [
            DistanceKind::Exact,
            DistanceKind::Bound,
            DistanceKind::Field,
            DistanceKind::Field,
            DistanceKind::Field,
            DistanceKind::Field
        ]
    );
    // A ramp to equal values is the constant.
    let flat = g.ramp(ax, [0.0, 1.0], [3.0, 3.0]).unwrap();
    assert!(matches!(g.node(flat).unwrap().op, crate::Op::Constant(v) if v == 3.0));
}

#[test]
fn constant_fields_give_the_same_bits_as_the_constant_ops() {
    let mut g = Graph::new();
    let b = g.cuboid(DVec3::new(10.0, 8.0, 6.0)).unwrap();
    let t = g.constant(1.5).unwrap();
    let a = g.shell(b, 1.5).unwrap();
    let a2 = g.shell_field(b, t).unwrap();
    let w = g.constant(0.8).unwrap();
    let gy = g.gyroid(6.0, 0.8).unwrap();
    let gy2 = g
        .tpms_graded(TpmsKind::Gyroid, CellGrading::constant(6.0), w)
        .unwrap();
    let mut r = Rng::new(52);
    for (x, y) in [(a, a2), (gy, gy2)] {
        let (tx, ty) = (Tape::new(&g, x).unwrap(), Tape::new(&g, y).unwrap());
        for _ in 0..200 {
            let p = r.point(DVec3::splat(-12.0), DVec3::splat(12.0));
            assert_eq!(tx.eval(p).to_bits(), ty.eval(p).to_bits(), "{p}");
        }
    }
}

#[test]
fn refused_field_values_name_what_is_wrong() {
    let mut g = Graph::new();
    let r = g.constant(0.5).unwrap();
    let big = g.constant(3.0).unwrap();
    let neg = g.constant(-1.0).unwrap();
    assert!(g.axis(DVec3::ZERO, DVec3::ZERO).is_err());
    assert!(g.lattice(LatticeKind::Cubic, 0.0, r, 0.0).is_err());
    assert!(g.lattice(LatticeKind::Cubic, 10.0, r, -1.0).is_err());
    assert!(g.lattice(LatticeKind::Cubic, 10.0, neg, 0.0).is_err());
    assert!(g.lattice(LatticeKind::Cubic, 10.0, big, 0.0).is_err());
    let graded = CellGrading {
        cells: [4.0, 8.0],
        origin: DVec3::ZERO,
        dir: DVec3::X,
        length: 0.0,
    };
    let e = g.tpms_graded(TpmsKind::Gyroid, graded, r).unwrap_err();
    assert!(e.to_string().contains("grading length"), "{e}");
    let thick = CellGrading::constant(2.0);
    assert!(g.tpms_graded(TpmsKind::Gyroid, thick, big).is_err());
}

/// Along the grading line the sheet's phase grows as the integral of the
/// frequency: the local cell goes from the first value to the second, and
/// the preview mesh of a graded gyroid in a box is closed (no tears).
#[test]
fn a_graded_gyroid_is_continuous_and_meshes_watertight() {
    let mut g = Graph::new();
    let dir = DVec3::new(1.0, 0.0, 0.0);
    let grading = CellGrading {
        cells: [4.0, 10.0],
        origin: DVec3::ZERO,
        dir,
        length: 40.0,
    };
    let ax = g.axis(DVec3::ZERO, dir).unwrap();
    let wall = g.ramp(ax, [0.0, 40.0], [0.6, 1.2]).unwrap();
    let gy = g.tpms_graded(TpmsKind::Gyroid, grading, wall).unwrap();
    let t = Tape::new(&g, gy).unwrap();
    // Count the sheets crossed along a line near each end: about one per
    // half cell.
    let crossings = |x0: f64, x1: f64| {
        let n = 4000;
        let mut c = 0;
        let mut prev = t.eval(DVec3::new(x0, 0.3, 0.7));
        for i in 1..=n {
            let x = x0 + (x1 - x0) * i as f64 / n as f64;
            let v = t.eval(DVec3::new(x, 0.3, 0.7));
            if (v < 0.0) != (prev < 0.0) {
                c += 1;
            }
            prev = v;
        }
        c
    };
    let (fine, coarse) = (crossings(0.0, 8.0), crossings(32.0, 40.0));
    assert!(
        fine > coarse + 2,
        "{fine} sheets near 4 mm, {coarse} near 10 mm"
    );
    // Closed when meshed in a box (the box's faces close it).
    let spec = MeshSpec::new(
        DVec3::new(-2.0, -6.0, -6.0),
        DVec3::new(42.0, 6.0, 6.0),
        0.3,
    );
    let (m, _) = mesh(&t, &spec).unwrap();
    assert!(m.is_closed(), "the graded sheet tears");
    assert!(m.volume() > 0.0);
    // The phase is smooth: the gradient never vanishes on the sheet's
    // mid-surface far from the clipping box (a fold would make it zero).
    let mut r = Rng::new(53);
    let mut seen = 0;
    for _ in 0..4000 {
        let p = r.point(DVec3::new(0.0, -5.0, -5.0), DVec3::new(40.0, 5.0, 5.0));
        let (v, grad) = t.gradient(p);
        if v < -0.2 {
            seen += 1;
            assert!(grad.length() > 0.2, "{p}: {grad}");
        }
    }
    assert!(seen > 100);
}

/// The folded lattice is the distance to every strut of the periodic
/// lattice, for every cell kind.
#[test]
fn folded_lattices_match_the_distance_to_all_struts() {
    let mut r = Rng::new(54);
    for kind in LatticeKind::ALL {
        let mut g = Graph::new();
        let cell = 6.0;
        let radius = g.constant(0.7).unwrap();
        let l = g.lattice(kind, cell, radius, 0.0).unwrap();
        let t = Tape::new(&g, l).unwrap();
        for _ in 0..300 {
            let p = r.point(DVec3::splat(-20.0), DVec3::splat(20.0));
            let near =
                struts_in(kind, cell, p - DVec3::splat(cell), p + DVec3::splat(cell)).unwrap();
            let want = near
                .iter()
                .map(|&(a, b)| seg(p, a, b))
                .fold(f64::INFINITY, f64::min)
                - 0.7;
            let got = t.eval(p);
            assert!(
                (got - want).abs() < 1e-9,
                "{kind:?} at {p}: {got} vs {want}"
            );
        }
    }
}

/// A cubic lattice in a box cut through the middle of its struts: the
/// volume of each tile is three cylinders through a node less their
/// overlaps (bicylinders and the tricylinder, Steinmetz solids).
#[test]
fn a_cubic_lattice_has_the_volume_of_its_struts() {
    let (cell, r, n) = (10.0, 1.5, 2.0);
    let mut g = Graph::new();
    let radius = g.constant(r).unwrap();
    let l = g.lattice(LatticeKind::Cubic, cell, radius, 0.0).unwrap();
    let h = 0.5 * cell;
    let lo = DVec3::splat(-h);
    let hi = DVec3::splat(n * cell - h);
    let bx = g.cuboid_between(lo, hi).unwrap();
    let part = g.intersection(l, bx).unwrap();
    let t = Tape::new(&g, part).unwrap();
    let spec = MeshSpec::new(lo - DVec3::splat(1.0), hi + DVec3::splat(1.0), 0.2);
    let (m, _) = mesh(&t, &spec).unwrap();
    assert!(m.is_closed());
    let r3 = r * r * r;
    let tile = 3.0 * PI * r * r * cell - 3.0 * (16.0 / 3.0) * r3 + 8.0 * (2.0 - 2f64.sqrt()) * r3;
    let want = tile * n * n * n;
    let got = m.volume();
    assert!((got - want).abs() / want < 0.01, "{got} vs {want}");
    // The beams of the same box: three per tile, each a strut half on each
    // side of a node, so every beam is half a cell long or shorter.
    let rt = Tape::new(&g, radius).unwrap();
    let bt = Tape::new(&g, bx).unwrap();
    let lat = beams(
        LatticeKind::Cubic,
        cell,
        lo,
        hi,
        Some(&bt),
        0.0,
        &rt,
        1e-3,
        Default::default(),
    )
    .unwrap();
    // Struts on the tile boundary planes are cut to the box: every node
    // of the 2 × 2 × 2 grid has 6 half struts inside the box.
    assert_eq!(lat.beams.len(), 6 * 8, "{}", lat.beams.len());
    let sum: f64 = (0..lat.beams.len()).map(|i| lat.length(i)).sum();
    assert!((sum - 48.0 * h).abs() < 1e-6, "{sum}");
    let mut cut = 0;
    for b in &lat.beams {
        assert_eq!(b.r, [r, r]);
        // One end at a node (a ball); the other between two nodes (a
        // ball, shared) or on the box (cut).
        assert_eq!(b.cap[0], Cap::Sphere);
        cut += usize::from(b.cap[1] == Cap::Butt);
    }
    // Four struts end on each of the box's six sides.
    assert_eq!(cut, 24);
}

#[test]
fn beams_are_clipped_to_the_body_with_radii_from_the_field() {
    let mut g = Graph::new();
    let ax = g.axis(DVec3::ZERO, DVec3::X).unwrap();
    let radius = g.ramp(ax, [0.0, 30.0], [1.0, 0.5]).unwrap();
    let l = g.lattice(LatticeKind::Octet, 8.0, radius, 0.0).unwrap();
    let ball = g.sphere(15.0).unwrap();
    let ball = g.translate(ball, DVec3::new(15.0, 0.0, 0.0)).unwrap();
    let part = g.intersection(l, ball).unwrap();
    let found = find_lattice(&g, part).unwrap();
    assert_eq!(found.kind, LatticeKind::Octet);
    assert_eq!(found.clip, Some(ball));
    let ct = Tape::new(&g, ball).unwrap();
    let rt = Tape::new(&g, found.radius).unwrap();
    let (lo, hi) = (DVec3::new(0.0, -15.0, -15.0), DVec3::new(30.0, 15.0, 15.0));
    let lat = beams(
        found.kind,
        found.cell,
        lo,
        hi,
        Some(&ct),
        0.0,
        &rt,
        0.01,
        found.place,
    )
    .unwrap();
    assert!(lat.beams.len() > 100, "{}", lat.beams.len());
    let centre = DVec3::new(15.0, 0.0, 0.0);
    for b in &lat.beams {
        for k in 0..2 {
            let p = lat.vertices[b.v[k] as usize];
            assert!(p.distance(centre) <= 15.0 + 1e-6, "{p} outside");
            let want = (1.0 + (0.5 - 1.0) * (p.x / 30.0)).clamp(0.5, 1.0);
            assert!((b.r[k] - want).abs() < 1e-9);
            if b.cap[k] == Cap::Butt {
                assert!(
                    (p.distance(centre) - 15.0).abs() < 1e-6,
                    "a cut end on the ball"
                );
            }
        }
        assert_ne!(b.v[0], b.v[1]);
    }
    // Vertices are shared: an octet node joins up to 12 beams.
    let mut uses = vec![0; lat.vertices.len()];
    for b in &lat.beams {
        uses[b.v[0] as usize] += 1;
        uses[b.v[1] as usize] += 1;
    }
    assert_eq!(uses.iter().max(), Some(&12));
}

/// A turned and moved lattice writes the beams where its material is.
#[test]
fn beams_of_a_placed_lattice_lie_in_the_field() {
    let mut g = Graph::new();
    let r = g.constant(0.7).unwrap();
    let l = g.lattice(LatticeKind::Bcc, 8.0, r, 0.0).unwrap();
    let turned = g.rotate(l, DVec3::new(1.0, 2.0, 0.5), 0.6).unwrap();
    let placed = g.translate(turned, DVec3::new(1.0, -2.0, 3.0)).unwrap();
    let ball = g.sphere(20.0).unwrap();
    let part = g.intersection(placed, ball).unwrap();
    let found = find_lattice(&g, part).unwrap();
    assert_eq!(found.clip, Some(ball));
    let (ct, rt) = (
        Tape::new(&g, ball).unwrap(),
        Tape::new(&g, found.radius).unwrap(),
    );
    let (lo, hi) = (DVec3::splat(-20.0), DVec3::splat(20.0));
    let lat = beams(
        found.kind,
        found.cell,
        lo,
        hi,
        Some(&ct),
        0.0,
        &rt,
        0.01,
        found.place,
    )
    .unwrap();
    assert!(lat.beams.len() > 50, "{}", lat.beams.len());
    let field = Tape::new(&g, placed).unwrap();
    for b in &lat.beams {
        let [p, q] = b.v.map(|v| lat.vertices[v as usize]);
        let v = field.eval(p.midpoint(q));
        assert!((v + 0.7).abs() < 1e-9, "the middle of a beam: {v}");
    }
}

/// "Thicker near the bores": the distance from two hole faces of a block
/// drives a gyroid wall.
#[test]
fn a_wall_grows_near_selected_faces() {
    let solid = super::brep::housing();
    let body = BrepDistance::new("in0", &solid).unwrap();
    // The hole's faces are the cylindrical ones.
    let holes: Vec<bool> = solid
        .faces
        .iter()
        .map(|f| matches!(f.surface, kangal_geom::surface::Surface::Cylinder(_)))
        .collect();
    assert!(holes.iter().any(|&h| h));
    let faces = FaceDistance::new("faces0", body.shared(), holes);
    assert!(!faces.is_empty());
    assert_eq!(faces.kind(), DistanceKind::Bound);
    // Outside the hole of radius 6 at (25, 20), in the floor.
    let p = DVec3::new(25.0 + 9.0, 20.0, 2.5);
    assert!((faces.eval(p) - 3.0).abs() < 1e-6, "{}", faces.eval(p));
    let g0 = faces.gradient(p);
    assert!((g0 - DVec3::X).length() < 1e-6, "{g0}");
    let none = FaceDistance::new("none", body.shared(), vec![false; solid.faces.len()]);
    assert!(none.is_empty());
    let mut g = Graph::new();
    let leaf = g.leaf(std::sync::Arc::new(faces));
    let d = g.distance_to(leaf).unwrap();
    let wall = g.ramp(d, [0.0, 10.0], [1.6, 0.6]).unwrap();
    let t = Tape::new(&g, wall).unwrap();
    assert!((t.eval(DVec3::new(25.0 + 6.5, 20.0, 2.5)) - 1.55).abs() < 1e-6);
    assert!((t.eval(DVec3::new(45.0, 35.0, 2.5)) - 0.6).abs() < 1e-9);
}

/// Cells of no size, or so many that the list would fill the memory, are
/// refused at once.
#[test]
fn a_lattice_of_too_many_cells_is_refused() {
    let list = |cell: f64, half: f64| {
        struts_in(
            LatticeKind::Cubic,
            cell,
            DVec3::splat(-half),
            DVec3::splat(half),
        )
    };
    for cell in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert_eq!(list(cell, 10.0), Err(MeshError::BadValue("cell size")));
    }
    assert_eq!(list(1.0, f64::NAN), Err(MeshError::BadValue("box")));
    for (cell, half) in [(1e-3, 100.0), (1e-300, 1e10), (1.0, 1e300)] {
        assert!(matches!(
            list(cell, half),
            Err(MeshError::TooManyCells { .. })
        ));
    }
    assert!(!list(1.0, 10.0).unwrap().is_empty());
}
