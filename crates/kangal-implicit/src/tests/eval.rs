// SPDX-License-Identifier: AGPL-3.0-or-later
//! The evaluators agree: intervals enclose points, pruned tapes give the
//! same bits inside their box, gradients match finite differences, batches
//! match single points bit for bit.

use super::Rng;
use crate::{
    BatchEval, CellGrading, Graph, IntervalEval, LatticeKind, NodeId, PointEval, Tape, TpmsKind,
};
use glam::DVec3;

/// Expressions exercising every op, with names.
pub(crate) fn zoo(g: &mut Graph) -> Vec<(&'static str, NodeId)> {
    let s = g.sphere(3.0).unwrap();
    let b = g.cuboid(DVec3::new(4.0, 2.0, 1.5)).unwrap();
    let rb = g.rounded_box(DVec3::new(2.0, 3.0, 1.0), 0.5).unwrap();
    let c = g.cylinder(1.5, 8.0).unwrap();
    let k = g.cone(2.0, 0.5, 5.0).unwrap();
    let t = g.torus(3.0, 0.8).unwrap();
    let hs = g.half_space(DVec3::new(0.3, -1.0, 0.2), 0.5).unwrap();
    let gy = g.tpms(TpmsKind::Gyroid, 4.0, 0.6).unwrap();
    let sp = g.tpms(TpmsKind::SchwarzP, 5.0, 0.8).unwrap();
    let di = g.tpms(TpmsKind::Diamond, 3.0, 0.5).unwrap();
    let moved = g.translate(c, DVec3::new(1.0, 0.5, 0.0)).unwrap();
    let turned = g.rotate(moved, DVec3::new(1.0, 2.0, 0.5), 0.7).unwrap();
    let stretched = g.scale(t, DVec3::new(1.0, 1.5, 0.8)).unwrap();
    let u = g.union(s, turned).unwrap();
    let i = g.intersection(b, k).unwrap();
    let d = g.difference(rb, turned).unwrap();
    let su = g.smooth_union(s, b, 1.2).unwrap();
    let sd = g.smooth_difference(b, s, 0.7).unwrap();
    let o = g.offset(u, -0.4).unwrap();
    let sh = g.shell(d, 0.5).unwrap();
    let rm = g.remap(i, [-1.0, 1.0], [0.0, 3.0]).unwrap();
    let cl = g.clamp(su, -0.5, 0.5).unwrap();
    let core = g.offset(b, -0.5).unwrap();
    let infill = g.intersection(core, gy).unwrap();
    let skin = g.shell(b, 0.5).unwrap();
    let part = g.union(skin, infill).unwrap();
    let cut = g.intersection(hs, part).unwrap();
    // Field nodes.
    let ax = g
        .axis(DVec3::new(1.0, -2.0, 0.5), DVec3::new(0.2, 1.0, -0.3))
        .unwrap();
    let wall = g.ramp(ax, [-6.0, 6.0], [0.3, 1.1]).unwrap();
    let graded = g
        .tpms_graded(
            TpmsKind::Gyroid,
            CellGrading {
                cells: [2.5, 5.0],
                origin: DVec3::new(0.0, -6.0, 0.0),
                dir: DVec3::new(0.1, 1.0, 0.2),
                length: 12.0,
            },
            wall,
        )
        .unwrap();
    let flat = g.constant(0.7).unwrap();
    let diamond_flat = g
        .tpms_graded(TpmsKind::Diamond, CellGrading::constant(3.5), flat)
        .unwrap();
    let near = g.distance_to(c).unwrap();
    let thick = g.ramp(near, [0.0, 4.0], [1.2, 0.4]).unwrap();
    let schwarz_near = g
        .tpms_graded(
            TpmsKind::SchwarzP,
            CellGrading {
                cells: [4.0, 2.0],
                origin: DVec3::new(-6.0, 0.0, 0.0),
                dir: DVec3::X,
                length: 12.0,
            },
            thick,
        )
        .unwrap();
    let strut = g.constant(0.45).unwrap();
    let octet = g.lattice(LatticeKind::Octet, 4.0, strut, 0.0).unwrap();
    let radius = g.ramp(ax, [-6.0, 6.0], [0.2, 0.6]).unwrap();
    let kelvin = g.lattice(LatticeKind::Kelvin, 5.0, radius, 0.4).unwrap();
    let cubic = g.lattice(LatticeKind::Cubic, 3.0, strut, 0.3).unwrap();
    let bcc = g.lattice(LatticeKind::Bcc, 3.5, radius, 0.0).unwrap();
    let fcc = g.lattice(LatticeKind::Fcc, 4.5, strut, 0.0).unwrap();
    let lattice_part = g.intersection(octet, b).unwrap();
    let sf = g.shell_field(s, thick).unwrap();
    let sum = g.add_nodes(ax, near).unwrap();
    let prod = g.mul_nodes(ax, s).unwrap();
    let mixed = g.mix(s, b, wall).unwrap();
    vec![
        ("sphere", s),
        ("box", b),
        ("rounded box", rb),
        ("cone", k),
        ("schwarz p", sp),
        ("diamond", di),
        ("stretched torus", stretched),
        ("union", u),
        ("intersection", i),
        ("difference", d),
        ("smooth union", su),
        ("smooth difference", sd),
        ("offset", o),
        ("shell", sh),
        ("remap", rm),
        ("clamp", cl),
        ("skin and gyroid infill, cut", cut),
        ("graded gyroid, wall along an axis", graded),
        ("diamond with a constant wall node", diamond_flat),
        ("graded schwarz p, wall by distance", schwarz_near),
        ("octet lattice", octet),
        ("kelvin lattice, graded and blended", kelvin),
        ("cubic lattice, blended", cubic),
        ("bcc lattice, graded", bcc),
        ("fcc lattice", fcc),
        ("octet lattice in a box", lattice_part),
        ("shell field", sf),
        ("add", sum),
        ("mul", prod),
        ("mix", mixed),
    ]
}

#[test]
fn intervals_enclose_point_samples() {
    let mut g = Graph::new();
    let mut r = Rng::new(21);
    let mut ie = IntervalEval::new();
    let mut pe = PointEval::new();
    for (name, n) in zoo(&mut g) {
        let t = Tape::new(&g, n).unwrap();
        for _ in 0..300 {
            let lo = r.point(DVec3::splat(-8.0), DVec3::splat(8.0));
            let size = r.range(1e-3, 1.0) * if r.f() < 0.2 { 10.0 } else { 1.0 };
            let hi = lo + DVec3::new(size, size * r.range(0.2, 1.0), size * r.range(0.2, 1.0));
            let iv = ie.eval(&t, lo, hi);
            for k in 0..20 {
                // Corners and random points.
                let p = if k < 8 {
                    DVec3::new(
                        if k & 1 == 0 { lo.x } else { hi.x },
                        if k & 2 == 0 { lo.y } else { hi.y },
                        if k & 4 == 0 { lo.z } else { hi.z },
                    )
                } else {
                    r.point(lo, hi)
                };
                let v = pe.eval(&t, p);
                assert!(
                    iv.contains(v),
                    "{name}: {v} not in {iv:?} over [{lo}, {hi}]"
                );
            }
        }
    }
}

#[test]
fn pruned_tapes_give_the_same_bits_inside_their_box() {
    let mut g = Graph::new();
    let mut r = Rng::new(22);
    let mut ie = IntervalEval::new();
    let mut pe = PointEval::new();
    let mut shortened = 0;
    for (name, n) in zoo(&mut g) {
        let t = Tape::new(&g, n).unwrap();
        for _ in 0..200 {
            let lo = r.point(DVec3::splat(-8.0), DVec3::splat(8.0));
            let hi = lo + DVec3::splat(r.range(0.05, 1.5));
            ie.eval(&t, lo, hi);
            let Some(short) = ie.simplify(&t) else {
                continue;
            };
            assert!(short.len() <= t.len(), "{name}");
            if short.len() < t.len() {
                shortened += 1;
            }
            for _ in 0..20 {
                let p = r.point(lo, hi);
                let (full, cut) = (pe.eval(&t, p), pe.eval(&short, p));
                assert_eq!(full.to_bits(), cut.to_bits(), "{name} at {p}");
            }
        }
    }
    assert!(shortened > 500, "only {shortened} boxes shortened a tape");
}

#[test]
fn gradients_match_finite_differences() {
    let mut g = Graph::new();
    let mut r = Rng::new(23);
    for (name, n) in zoo(&mut g) {
        let t = Tape::new(&g, n).unwrap();
        let mut checked = 0;
        for _ in 0..400 {
            let p = r.point(DVec3::splat(-6.0), DVec3::splat(6.0));
            let (v, grad) = t.gradient(p);
            assert_eq!(v.to_bits(), t.eval(p).to_bits(), "{name}");
            let h = 1e-6;
            let fd = DVec3::new(
                t.eval(p + DVec3::X * h) - t.eval(p - DVec3::X * h),
                t.eval(p + DVec3::Y * h) - t.eval(p - DVec3::Y * h),
                t.eval(p + DVec3::Z * h) - t.eval(p - DVec3::Z * h),
            ) / (2.0 * h);
            // Skip points next to a kink (where one-sided slopes differ).
            let fd2 = DVec3::new(
                t.eval(p + DVec3::X * 4.0 * h) - t.eval(p - DVec3::X * 4.0 * h),
                t.eval(p + DVec3::Y * 4.0 * h) - t.eval(p - DVec3::Y * 4.0 * h),
                t.eval(p + DVec3::Z * 4.0 * h) - t.eval(p - DVec3::Z * 4.0 * h),
            ) / (8.0 * h);
            if (fd - fd2).length() > 1e-5 {
                continue;
            }
            checked += 1;
            assert!((grad - fd).length() < 1e-5, "{name} at {p}: {grad} vs {fd}");
        }
        assert!(checked > 300, "{name}: only {checked} smooth points");
    }
}

#[test]
fn batches_match_single_points_bit_for_bit() {
    let mut g = Graph::new();
    let mut r = Rng::new(24);
    let mut be = BatchEval::new();
    let mut pe = PointEval::new();
    let mut out = Vec::new();
    for (name, n) in zoo(&mut g) {
        let t = Tape::new(&g, n).unwrap();
        let pts: Vec<DVec3> = (0..300)
            .map(|_| r.point(DVec3::splat(-8.0), DVec3::splat(8.0)))
            .collect();
        be.eval(&t, &pts, &mut out);
        assert_eq!(out.len(), pts.len());
        for (p, v) in pts.iter().zip(&out) {
            assert_eq!(v.to_bits(), pe.eval(&t, *p).to_bits(), "{name}");
        }
    }
}

#[test]
fn compiling_twice_gives_the_same_tape_and_shares_subtrees() {
    let mut g = Graph::new();
    let a = g.sphere(2.0).unwrap();
    let b = g.sphere(2.0).unwrap();
    assert_eq!(a, b, "equal nodes are one node");
    let m = g.translate(a, DVec3::X).unwrap();
    let u1 = g.union(m, a).unwrap();
    let u2 = g.union(m, a).unwrap();
    assert_eq!(u1, u2);
    let t1 = Tape::new(&g, u1).unwrap();
    let t2 = Tape::new(&g, u1).unwrap();
    assert_eq!(t1.instrs(), t2.instrs());
    // The same sphere twice under the same coordinates is emitted once.
    let twice = g.union(a, a).unwrap();
    let one = Tape::new(&g, a).unwrap();
    let both = Tape::new(&g, twice).unwrap();
    assert_eq!(both.len(), one.len() + 1, "only the min is new");
}

#[test]
fn values_are_pinned_bit_for_bit() {
    // Guards determinism across platforms and builds: these bits must not
    // change (they come from IEEE operations and our own trigonometry).
    let mut g = Graph::new();
    let gy = g.gyroid(6.0, 0.8).unwrap();
    let b = g.rounded_box(DVec3::new(30.0, 20.0, 10.0), 2.0).unwrap();
    let turned = g.rotate(b, DVec3::new(1.0, 1.0, 1.0), 0.4).unwrap();
    let part = g.intersection(turned, gy).unwrap();
    let t = Tape::new(&g, part).unwrap();
    let v = t.eval(DVec3::new(1.25, -3.5, 2.75));
    let w = crate::det::sin(123.456) + crate::det::cos(-0.789);
    assert_eq!(
        (v.to_bits(), w.to_bits()),
        (PINNED_VALUE, PINNED_TRIG),
        "{v:e} {w:e} = {:#x} {:#x}",
        v.to_bits(),
        w.to_bits()
    );
}

const PINNED_VALUE: u64 = 0x3fe2_11d5_8410_6907;
const PINNED_TRIG: u64 = 0xbfb9_711a_25d0_8038;

// A node reached along many paths is lowered once: 30 levels of two translated
// copies would else make 2^30 instructions.
#[test]
fn shared_subgraphs_under_composed_transforms_lower_once() {
    let mut g = Graph::new();
    let mut c = g.sphere(1.0).unwrap();
    for _ in 0..30 {
        let a = g.translate(c, DVec3::X).unwrap();
        let b = g.translate(c, DVec3::Y).unwrap();
        c = g.union(a, b).unwrap();
    }
    let t = Tape::new(&g, c).unwrap();
    // One frame per distinct offset (i, 30 - i): about 31 · 30 / 2 frames.
    assert!(t.len() < 20_000, "{}", t.len());
    // The nearest copy is the one at (15, 15, 0) ... (30, 0, 0) closest to
    // the point: compare with the direct distance.
    let p = DVec3::new(14.2, 15.6, 0.3);
    let best = (0..=30)
        .map(|i| (p - DVec3::new(i as f64, (30 - i) as f64, 0.0)).length() - 1.0)
        .fold(f64::INFINITY, f64::min);
    assert!((t.eval(p) - best).abs() < 1e-12, "{} {best}", t.eval(p));
}

#[test]
fn a_tape_past_the_instruction_limit_is_a_clear_error() {
    // Rotations by different angles make truly different frames: the
    // expansion is real, and the cap turns it into an error.
    let mut g = Graph::new();
    let mut c = g.sphere(1.0).unwrap();
    for k in 0..30 {
        let a = g.rotate(c, DVec3::X, 0.1 + 0.01 * k as f64).unwrap();
        let b = g.rotate(c, DVec3::Y, 0.2 + 0.013 * k as f64).unwrap();
        c = g.union(a, b).unwrap();
    }
    let e = Tape::new(&g, c).unwrap_err();
    assert!(matches!(e, crate::BuildError::TooLarge { .. }), "{e}");
    assert!(e.to_string().contains("tape instructions"), "{e}");
}
