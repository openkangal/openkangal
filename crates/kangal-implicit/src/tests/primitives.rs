// SPDX-License-Identifier: AGPL-3.0-or-later
//! Every primitive against an independent analytic distance; booleans,
//! smooth booleans, offsets and transforms.

use super::Rng;
use crate::{Graph, NodeId, Tape};
use glam::{DVec2, DVec3};
use std::f64::consts::PI;

/// Distance from `p` to the segment `a b` (2D).
fn seg2(p: DVec2, a: DVec2, b: DVec2) -> f64 {
    let d = b - a;
    let t = if d.length_squared() == 0.0 {
        0.0
    } else {
        ((p - a).dot(d) / d.length_squared()).clamp(0.0, 1.0)
    };
    p.distance(a + d * t)
}

/// Signed distance to a convex polygon given counter-clockwise.
fn convex2(p: DVec2, poly: &[DVec2]) -> f64 {
    let n = poly.len();
    let mut inside = true;
    let mut m = f64::INFINITY;
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        m = m.min(seg2(p, a, b));
        let e = b - a;
        if e.perp_dot(p - a) < 0.0 {
            inside = false;
        }
    }
    if inside {
        -m
    } else {
        m
    }
}

/// Box `[-h, h]` by nearest points: outside the distance to the clamped
/// point, inside the distance to the nearest face.
fn box_ref(p: DVec3, h: DVec3) -> f64 {
    let c = p.clamp(-h, h);
    if c != p {
        return p.distance(c);
    }
    -(h - p.abs()).min_element()
}

fn check(name: &str, tape: &Tape, reference: impl Fn(DVec3) -> f64, span: f64) {
    let mut r = Rng::new(name.len() as u64);
    for _ in 0..2000 {
        let p = r.point(DVec3::splat(-span), DVec3::splat(span));
        let (got, want) = (tape.eval(p), reference(p));
        assert!((got - want).abs() < 1e-9, "{name} at {p}: {got} vs {want}");
    }
}

fn tape(g: &Graph, n: NodeId) -> Tape {
    Tape::new(g, n).unwrap()
}

#[test]
fn primitives_match_their_analytic_distance() {
    let mut g = Graph::new();
    let s = g.sphere(3.0).unwrap();
    check("sphere", &tape(&g, s), |p| p.length() - 3.0, 6.0);

    let h = DVec3::new(4.0, 2.0, 1.0);
    let b = g.cuboid(h).unwrap();
    check("box", &tape(&g, b), |p| box_ref(p, h), 6.0);

    let rb = g.rounded_box(h, 0.5).unwrap();
    let inner = h - DVec3::splat(0.5);
    check(
        "rounded box",
        &tape(&g, rb),
        |p| box_ref(p, inner) - 0.5,
        6.0,
    );

    let c = g.cylinder(2.0, 6.0).unwrap();
    let cyl = |p: DVec3| {
        let q = DVec2::new(DVec2::new(p.x, p.y).length(), p.z);
        let rect = [
            DVec2::new(-2.0, -3.0),
            DVec2::new(2.0, -3.0),
            DVec2::new(2.0, 3.0),
            DVec2::new(-2.0, 3.0),
        ];
        convex2(q, &rect)
    };
    check("cylinder", &tape(&g, c), cyl, 6.0);

    for (r0, r1) in [(3.0, 1.0), (1.0, 2.5), (2.0, 0.0), (0.0, 2.0)] {
        let k = g.cone(r0, r1, 4.0).unwrap();
        let cone = |p: DVec3| {
            let q = DVec2::new(DVec2::new(p.x, p.y).length(), p.z);
            let quad = [
                DVec2::new(-r0, -2.0),
                DVec2::new(r0, -2.0),
                DVec2::new(r1, 2.0),
                DVec2::new(-r1, 2.0),
            ];
            // Degenerate apex: drop the repeated vertex.
            let poly: Vec<DVec2> = quad
                .iter()
                .enumerate()
                .filter(|(i, v)| quad[(i + 1) % 4] != **v)
                .map(|(_, v)| *v)
                .collect();
            convex2(q, &poly)
        };
        check("cone", &tape(&g, k), cone, 6.0);
    }

    let t = g.torus(3.0, 1.0).unwrap();
    let torus = |p: DVec3| DVec2::new(DVec2::new(p.x, p.y).length() - 3.0, p.z).length() - 1.0;
    check("torus", &tape(&g, t), torus, 6.0);

    let n = DVec3::new(1.0, 2.0, -2.0);
    let hs = g.half_space(n, 1.5).unwrap();
    check("half space", &tape(&g, hs), |p| p.dot(n / 3.0) - 1.5, 6.0);
}

#[test]
fn transforms_keep_exact_distances() {
    let mut g = Graph::new();
    let b = g.cuboid(DVec3::new(2.0, 1.0, 0.5)).unwrap();
    let moved = g.translate(b, DVec3::new(1.0, -2.0, 3.0)).unwrap();
    let axis = DVec3::new(1.0, 1.0, 0.0).normalize();
    let turned = g.rotate(moved, axis, PI / 3.0).unwrap();
    let grown = g.scale(turned, DVec3::splat(2.0)).unwrap();
    let q = glam::DQuat::from_axis_angle(axis, PI / 3.0);
    let reference = |p: DVec3| {
        let p = p / 2.0;
        let p = q.inverse() * p - DVec3::new(1.0, -2.0, 3.0);
        2.0 * box_ref(p, DVec3::new(2.0, 1.0, 0.5))
    };
    let mut r = Rng::new(5);
    let t = tape(&g, grown);
    for _ in 0..2000 {
        let p = r.point(DVec3::splat(-12.0), DVec3::splat(12.0));
        assert!((t.eval(p) - reference(p)).abs() < 1e-9, "{p}");
    }
    assert_eq!(g.kind(grown), Some(crate::DistanceKind::Exact));
}

#[test]
fn booleans_and_smooth_booleans() {
    let mut g = Graph::new();
    let a = g.sphere(2.0).unwrap();
    let b0 = g.cuboid(DVec3::splat(1.5)).unwrap();
    let b = g.translate(b0, DVec3::new(2.0, 0.0, 0.0)).unwrap();
    let u = g.union(a, b).unwrap();
    let i = g.intersection(a, b).unwrap();
    let d = g.difference(a, b).unwrap();
    let su = g.smooth_union(a, b, 1.0).unwrap();
    let sd = g.smooth_difference(a, b, 1.0).unwrap();
    let (ta, tb) = (tape(&g, a), tape(&g, b));
    let [tu, ti, td, tsu, tsd] = [u, i, d, su, sd].map(|n| tape(&g, n));
    let mut r = Rng::new(9);
    for _ in 0..2000 {
        let p = r.point(DVec3::splat(-5.0), DVec3::splat(5.0));
        let (fa, fb) = (ta.eval(p), tb.eval(p));
        assert_eq!(tu.eval(p), fa.min(fb));
        assert_eq!(ti.eval(p), fa.max(fb));
        assert_eq!(td.eval(p), fa.max(-fb));
        // The smooth union lies below the union by at most r/4, and equals
        // it where the sides differ by more than the radius.
        let s = tsu.eval(p);
        assert!(s <= fa.min(fb) + 1e-12 && s >= fa.min(fb) - 0.25 - 1e-12);
        if (fa - fb).abs() >= 1.0 {
            assert!((s - fa.min(fb)).abs() < 1e-12);
        }
        let s = tsd.eval(p);
        let hard = fa.max(-fb);
        assert!(s >= hard - 1e-12 && s <= hard + 0.25 + 1e-12);
    }
}

#[test]
fn offset_shell_remap_and_clamp() {
    let mut g = Graph::new();
    let s = g.sphere(5.0).unwrap();
    let o = g.offset(s, 1.0).unwrap();
    let sh = g.shell(s, 1.0).unwrap();
    let rm = g.remap(s, [0.0, 1.0], [0.0, 0.5]).unwrap();
    let cl = g.clamp(s, -1.0, 2.0).unwrap();
    let [to, tsh, trm, tcl] = [o, sh, rm, cl].map(|n| tape(&g, n));
    let mut r = Rng::new(11);
    for _ in 0..1000 {
        let p = r.point(DVec3::splat(-9.0), DVec3::splat(9.0));
        let d = p.length() - 5.0;
        assert!((to.eval(p) - (d - 1.0)).abs() < 1e-12);
        // The skin between radius 4 and 5.
        let skin = (d + 0.5).abs() - 0.5;
        assert!((tsh.eval(p) - skin).abs() < 1e-12);
        assert!((trm.eval(p) - 0.5 * d).abs() < 1e-12);
        assert!((tcl.eval(p) - d.clamp(-1.0, 2.0)).abs() < 1e-12);
    }
}

#[test]
fn tpms_sheets_are_thin_walls_of_the_cell_period() {
    let mut g = Graph::new();
    for kind in [
        crate::TpmsKind::Gyroid,
        crate::TpmsKind::SchwarzP,
        crate::TpmsKind::Diamond,
    ] {
        let n = g.tpms(kind, 6.0, 0.8).unwrap();
        let t = tape(&g, n);
        let mut r = Rng::new(kind as u64 + 1);
        let mut inside = 0;
        let mut near = 0;
        for _ in 0..4000 {
            let p = r.point(DVec3::splat(-20.0), DVec3::splat(20.0));
            let v = t.eval(p);
            // Periodic with the cell.
            assert!((t.eval(p + DVec3::new(6.0, -12.0, 18.0)) - v).abs() < 1e-9);
            if v < 0.0 {
                inside += 1;
            }
            // The value is a length, so the wall is as thick as asked.
            if (v + 0.4).abs() < 0.05 {
                near += 1;
                let g = t.gradient(p).1.length();
                assert!(g > 0.9 && g < 1.1, "{kind:?}: |grad| {g} at {p}");
            }
        }
        // A sheet: a share of the volume near wall · area density.
        assert!(inside > 400 && inside < 2600, "{kind:?}: {inside} of 4000");
        assert!(near > 10, "{kind:?}");
    }
}

#[test]
fn the_other_minimal_surfaces_are_walls_of_the_cell_period() {
    // The value at a corner of the cell (every cosine 1, no slope) is the
    // height of the function there over what its turning places have; near the
    // surface the value grows by one a unit of length.
    let cell = 8.0;
    for (kind, corner, scale) in [
        (crate::TpmsKind::Iwp, 3.0_f64, 2.56),
        (crate::TpmsKind::Neovius, 13.0, 1.46),
        (crate::TpmsKind::Frd, 1.0, 2.37),
    ] {
        let mut g = Graph::new();
        let n = g.tpms(kind, cell, 0.5).unwrap();
        let t = tape(&g, n);
        let k = std::f64::consts::TAU / cell;
        let at = |p: DVec3| t.eval(p);
        assert!(
            (at(DVec3::ZERO) - (corner / (k * scale) - 0.25)).abs() < 1e-9,
            "{kind:?}: {}",
            at(DVec3::ZERO)
        );
        let mut r = Rng::new(7);
        let (mut slopes, mut count) = (0.0, 0);
        for _ in 0..6000 {
            let p = r.point(DVec3::splat(-20.0), DVec3::splat(20.0));
            let v = at(p);
            assert!((at(p + DVec3::new(8.0, -16.0, 24.0)) - v).abs() < 1e-9);
            // Inside the wall, off its middle (where the value has a kink).
            if v < 0.0 && v > -0.2 {
                slopes += t.gradient(p).1.length();
                count += 1;
            }
        }
        let mean = slopes / count as f64;
        assert!(count > 50 && mean > 0.95 && mean < 1.05, "{kind:?}: {mean}");
    }
}
