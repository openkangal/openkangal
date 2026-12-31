// SPDX-License-Identifier: AGPL-3.0-or-later
//! Booleans whose faces meet in general (marched) intersection curves
//! (docs/design/booleans.md §14).

use super::tests::{at, bx, cyl, cyl_x, cyl_y, exp, folded_area, run, valid};
use super::*;
use crate::curve::Curve;
use crate::geom::Frame;
use crate::primitive::{make_cone, make_cylinder, make_sphere, make_torus};
use glam::DVec3;
use std::f64::consts::PI;

use Operation::{Intersect as I, Subtract as S, Unite as U};

/// `∫ 2√(a² − y²) dy` over `[y0, y1] ∩ [−a, a]` (the width of a disc of
/// radius `a` integrated across the chords `y`).
fn chords(a: f64, y0: f64, y1: f64) -> f64 {
    if a <= 0.0 {
        return 0.0;
    }
    let (lo, hi) = (y0.max(-a), y1.min(a));
    if hi <= lo {
        return 0.0;
    }
    let f = |y: f64| y * (a * a - y * y).max(0.0).sqrt() + a * a * (y / a).clamp(-1.0, 1.0).asin();
    f(hi) - f(lo)
}

/// Midpoint rule.
fn quad(f: impl Fn(f64) -> f64, lo: f64, hi: f64, n: usize) -> f64 {
    let h = (hi - lo) / n as f64;
    (0..n).map(|k| f(lo + h * (k as f64 + 0.5))).sum::<f64>() * h
}

/// Volume common to the infinite cylinders `y² + z² ≤ R²` (along X) and
/// `x² + (z − d)² ≤ r²` (along Y): `∫ 2√(r² − (z−d)²) · 2√(R² − z²) dz`.
fn crossing_cylinders(big: f64, r: f64, d: f64) -> f64 {
    let lo = (d - r).max(-big);
    let hi = (d + r).min(big);
    quad(
        |z| 4.0 * (r * r - (z - d) * (z - d)).max(0.0).sqrt() * (big * big - z * z).max(0.0).sqrt(),
        lo,
        hi,
        400_000,
    )
}

/// The inclusion–exclusion identities on A and B (volumes `va`, `vb`):
/// every result valid, `∪ + ∩ = A + B`, `A − B = A − ∩`, both orders.
/// Returns the volume of `A ∩ B`.
pub(crate) fn identities(name: &str, a: &Solid, va: f64, b: &Solid, vb: f64) -> f64 {
    // At 128 segments, as the random identities (fuzz.rs): these catch wrong
    // topology; exact volumes are checked at 512 by `run`.
    let vol = |r: &BooleanResult| {
        r.solid()
            .map_or(0.0, |s| crate::tess::tessellate_with(s, 128).volume())
    };
    let get = |op, x: &Solid, y: &Solid| {
        let r = boolean(op, x, y).unwrap_or_else(|e| panic!("{name} {op:?}: {e} ({e:?})"));
        valid(&r, x, y);
        r
    };
    let (u, i, s) = (get(U, a, b), get(I, a, b), get(S, a, b));
    let (vu, vi, vs) = (vol(&u), vol(&i), vol(&s));
    let tol = 2e-3 * (va + vb);
    assert!(
        (vu + vi - va - vb).abs() <= tol,
        "{name}: ∪ {vu} + ∩ {vi} vs {}",
        va + vb
    );
    assert!(
        (vs - (va - vi)).abs() <= tol,
        "{name}: − {vs} vs {}",
        va - vi
    );
    let (u2, i2) = (get(U, b, a), get(I, b, a));
    assert!((vol(&u2) - vu).abs() <= tol, "{name}: ∪ not commutative");
    assert!((vol(&i2) - vi).abs() <= tol, "{name}: ∩ not commutative");
    let s2 = get(S, b, a);
    assert!(
        (vol(&s2) - (vb - vi)).abs() <= tol,
        "{name}: B − A {} vs {}",
        vol(&s2),
        vb - vi
    );
    vi
}

/// Whether some edge of the result is a marched intersection curve.
fn has_marched(r: &Solid) -> bool {
    r.edges
        .iter()
        .any(|e| matches!(e.curve, Curve::Intersection(_)))
}

#[test]
fn crossing_cylinders_of_unequal_radii() {
    // A along X (R = 1), B along Y (r = 0.6), axes meeting at a right angle:
    // B passes through A in two closed curves.
    let a = cyl_x([-3.0, 0.0, 0.0], 1.0, 6.0);
    let b = cyl_y([0.0, -3.0, 0.0], 0.6, 6.0);
    let (va, vb) = (PI * 6.0, PI * 0.36 * 6.0);
    let vi = crossing_cylinders(1.0, 0.6, 0.0);
    let i = run("∩", I, &a, &b, Some(exp(vi, 1).curved())).unwrap();
    assert!(has_marched(&i));
    run("∪", U, &a, &b, Some(exp(va + vb - vi, 1).curved()));
    // A keeps one lump with a hole through it; B falls into two pieces.
    run("A − B", S, &a, &b, Some(exp(va - vi, 1).curved()));
    run("B − A", S, &b, &a, Some(exp(vb - vi, 2).curved()));
    assert!((identities("unequal", &a, va, &b, vb) - vi).abs() <= 2e-3 * (va + vb));
}

#[test]
fn crossing_cylinders_metres_wide() {
    // The cells of the overlap of two face boxes are not counted in an i64
    // product, which overflows beyond about 2 m (1 mm cells). Crossing
    // cylinders 4 m and 3.6 m across.
    let k = 2000.0;
    let a = cyl_x([-3.0 * k, 0.0, 0.0], k, 6.0 * k);
    let b = cyl_y([0.0, -3.0 * k, 0.0], 0.9 * k, 6.0 * k);
    let vi = crossing_cylinders(1.0, 0.9, 0.0) * k.powi(3);
    let i = run("∩", I, &a, &b, Some(exp(vi, 1).curved())).unwrap();
    assert!(has_marched(&i));
}

#[test]
fn skew_crossing_cylinders() {
    for (d, r) in [(0.3, 0.6), (0.6, 0.6), (0.2, 1.3)] {
        // B's axis is `d` above A's: through (two curves), partly (one
        // loop), or B larger than A (A passes through B).
        let a = cyl_x([-3.0, 0.0, 0.0], 1.0, 6.0);
        let b = cyl_y([0.0, -3.0, d], r, 6.0);
        let (va, vb) = (PI * 6.0, PI * r * r * 6.0);
        let vi = crossing_cylinders(1.0, r, d);
        let name = format!("skew d={d} r={r}");
        run(&name, I, &a, &b, Some(exp(vi, 1).curved()));
        run(
            &name,
            S,
            &a,
            &b,
            Some(exp(va - vi, if r > 1.0 { 2 } else { 1 }).curved()),
        );
        assert!((identities(&name, &a, va, &b, vb) - vi).abs() <= 2e-3 * (va + vb));
    }
    // Axes not perpendicular: identities only.
    let f = Frame::new(
        DVec3::new(-2.5, -1.5, 0.2),
        DVec3::new(1.0, 0.6, 0.1),
        DVec3::Z,
    )
    .unwrap();
    let b = make_cylinder(&f, 0.7, 5.0).unwrap();
    let a = cyl_x([-3.0, 0.0, 0.0], 1.0, 6.0);
    identities("oblique axes", &a, PI * 6.0, &b, PI * 0.49 * 5.0);
}

#[test]
fn cylinder_and_sphere_off_axis() {
    // Sphere of radius 1 at the origin, cylinder of radius 0.5 along Z at
    // x = c: through the sphere's side (c = 0.6) or within it (c = 0.3).
    for c in [0.6, 0.3] {
        let sp = make_sphere(&at(0.0, 0.0, 0.0), 1.0).unwrap();
        let k = cyl([c, 0.0, -2.0], 0.5, 4.0);
        let vs = 4.0 / 3.0 * PI;
        let vk = PI * 0.25 * 4.0;
        // ∩: over x, the chords of the sphere's disc (radius √(1 − x²) in y,
        // height 2√(...)) restricted to the cylinder's disc.
        let vi = quad(
            |x| {
                let w = (0.25 - (x - c) * (x - c)).max(0.0).sqrt();
                chords((1.0 - x * x).max(0.0).sqrt(), -w, w)
            },
            c - 0.5,
            (c + 0.5).min(1.0),
            200_000,
        );
        let name = format!("sphere / cylinder c={c}");
        let i = run(&name, I, &sp, &k, Some(exp(vi, 1).curved())).unwrap();
        assert!(has_marched(&i), "{name}");
        assert!((identities(&name, &sp, vs, &k, vk) - vi).abs() <= 2e-3 * (vs + vk));
    }
}

#[test]
fn cylinder_and_cone() {
    // Cone along Z (r 1.5 at z = 0 to 0.3 at z = 3), cylinder along X at
    // height 1.2 with radius 0.5, off the axis by 0.2 in y.
    let k = make_cone(&at(0.0, 0.0, 0.0), 1.5, 0.3, 3.0).unwrap();
    let vk = PI * 3.0 * (1.5 * 1.5 + 1.5 * 0.3 + 0.3 * 0.3) / 3.0;
    let c = cyl_x([-3.0, 0.2, 1.2], 0.5, 6.0);
    let vc = PI * 0.25 * 6.0;
    let radius = |z: f64| 1.5 - 0.4 * z;
    let vi = quad(
        |z| {
            let w = (0.25 - (z - 1.2) * (z - 1.2)).max(0.0).sqrt();
            chords(radius(z), 0.2 - w, 0.2 + w)
        },
        0.7,
        1.7,
        200_000,
    );
    let i = run("cone ∩ cylinder", I, &k, &c, Some(exp(vi, 1).curved())).unwrap();
    assert!(has_marched(&i));
    assert!((identities("cone / cylinder", &k, vk, &c, vc) - vi).abs() <= 2e-3 * (vk + vc));
}

#[test]
fn plane_sections_of_a_cone() {
    // Cone with its apex at z = 3 (radius 1.5 at z = 0).
    let k = make_cone(&at(0.0, 0.0, 0.0), 1.5, 0.0, 3.0).unwrap();
    let vk = PI * 1.5 * 1.5;
    let radius = |z: f64| 1.5 * (1.0 - z / 3.0);
    // Hyperbola: the plane x = 0.4, parallel to the axis.
    let half = bx([0.4, -5.0, -1.0], [5.0, 10.0, 5.0]);
    let seg = |r: f64, c: f64| {
        if r <= c {
            0.0
        } else {
            r * r * (c / r).acos() - c * (r * r - c * c).sqrt()
        }
    };
    let vi = quad(|z| seg(radius(z), 0.4), 0.0, 3.0, 200_000);
    let i = run("cone ∩ x>0.4", I, &k, &half, Some(exp(vi, 1).curved())).unwrap();
    assert!(has_marched(&i), "hyperbola");
    let s = run("cone − x>0.4", S, &k, &half, Some(exp(vk - vi, 1).curved())).unwrap();
    // The lateral face keeps the apex and has a notch across its seam (at
    // +X): the developed-cone chart must not fold it (trim.rs).
    for n in [64, 128] {
        assert!(folded_area(&s, n) < 1e-6, "folded at {n}");
    }
    identities("hyperbola", &k, vk, &half, 250.0);
    // Parabola: a plane parallel to the generator from (1.5, 0, 0) to the
    // apex, through (0.3, 0, 0).
    let s = (3.0f64).atan2(1.5);
    let f = Frame::new(
        DVec3::new(0.3, 0.0, 0.0),
        DVec3::new(s.sin(), 0.0, s.cos()),
        DVec3::Y,
    )
    .unwrap();
    // A box whose bottom face lies in that plane, reaching beyond the cone.
    let g = Frame {
        origin: f.origin - f.x * 5.0 - f.y * 5.0,
        ..f
    };
    let above = crate::primitive::make_box(&g, 10.0, 10.0, 6.0).unwrap();
    let i = intersect(&k, &above).unwrap();
    assert!(has_marched(&valid(&i, &k, &above).unwrap()), "parabola");
    identities("parabola", &k, vk, &above, 600.0);
}

#[test]
#[cfg_attr(not(feature = "slow-tests"), ignore = "slow: --features slow-tests")]
fn torus_cases() {
    let (big, small) = (3.0, 1.0);
    let t = make_torus(&at(0.0, 0.0, 0.0), big, small).unwrap();
    let vt = 2.0 * PI * PI * big * small * small;
    // An oblique plane through the tube (not a bitangent plane).
    let f = Frame::new(
        DVec3::new(0.0, 0.0, 0.3),
        DVec3::new(0.0, (0.25f64).sin(), (0.25f64).cos()),
        DVec3::X,
    )
    .unwrap();
    let g = Frame {
        origin: f.origin - f.x * 6.0 - f.y * 6.0,
        ..f
    };
    let upper = crate::primitive::make_box(&g, 12.0, 12.0, 6.0).unwrap();
    let i = intersect(&t, &upper).unwrap();
    assert!(
        has_marched(&valid(&i, &t, &upper).unwrap()),
        "oblique plane"
    );
    identities("torus / oblique plane", &t, vt, &upper, 864.0);
    // A sphere on the tube circle: sphere / torus.
    let sp = make_sphere(&at(big, 0.0, 0.4), 0.9).unwrap();
    identities("torus / sphere", &t, vt, &sp, 4.0 / 3.0 * PI * 0.729);
    // A cylinder through the tube, across the axis plane.
    let c = cyl_y([2.6, -5.0, 0.2], 0.5, 10.0);
    identities("torus / cylinder", &t, vt, &c, PI * 0.25 * 10.0);
    // Two linked-like tori: torus / torus.
    let f = Frame::new(DVec3::new(2.5, 0.0, 0.0), DVec3::Y, DVec3::X).unwrap();
    let t2 = make_torus(&f, 2.0, 0.6).unwrap();
    identities("torus / torus", &t, vt, &t2, 2.0 * PI * PI * 2.0 * 0.36);
}

#[test]
fn cone_and_cone() {
    let a = make_cone(&at(0.0, 0.0, -2.0), 1.2, 0.0, 4.0).unwrap();
    let f = Frame::new(DVec3::new(-2.0, 0.3, 0.0), DVec3::X, DVec3::Y).unwrap();
    let b = make_cone(&f, 1.0, 0.2, 4.0).unwrap();
    let va = PI * 1.44 * 4.0 / 3.0;
    let vb = PI * 4.0 * (1.0 + 0.2 + 0.04) / 3.0;
    identities("cone / cone", &a, va, &b, vb);
}

#[test]
fn chains_with_marched_edges() {
    // A − B with unequal crossing cylinders, then cut again across the
    // marched edges by a sphere, then the pieces put back together.
    let a = cyl_x([-3.0, 0.0, 0.0], 1.0, 6.0);
    let b = cyl_y([0.0, -3.0, 0.0], 0.6, 6.0);
    let vi = crossing_cylinders(1.0, 0.6, 0.0);
    let va = PI * 6.0;
    let ab = run("a − b", S, &a, &b, Some(exp(va - vi, 1).curved())).unwrap();
    let sp = make_sphere(&at(0.3, 0.7, 0.5), 0.6).unwrap();
    let vsp = 4.0 / 3.0 * PI * 0.216;
    let v_ab = va - vi;
    let cut = identities("(a − b) / sphere", &ab, v_ab, &sp, vsp);
    // The marched edges of a − b are cut by the sphere: pieces of one
    // intersection curve.
    let abs = subtract(&ab, &sp).unwrap();
    let abs = valid(&abs, &ab, &sp).unwrap();
    assert!(has_marched(&abs));
    // (a − b) ∪ (a ∩ b) is a again, along the marched edges.
    let i = intersect(&a, &b).unwrap();
    let i = valid(&i, &a, &b).unwrap();
    let back = run("(a − b) ∪ (a ∩ b)", U, &ab, &i, Some(exp(va, 1).curved())).unwrap();
    let _ = (back, cut);
    // And a second cylinder through the result.
    let c = cyl([0.4, 0.0, -2.0], 0.3, 4.0);
    identities("(a − b) / cylinder", &ab, v_ab, &c, PI * 0.09 * 4.0);
}

/// The smallest sine between the faces along the marched edges of `s`.
fn min_marched_sine(s: &Solid) -> f64 {
    s.edges
        .iter()
        .filter_map(|e| match &e.curve {
            Curve::Intersection(m) => Some(m.tangency(e.t0, e.t1).sine.0),
            _ => None,
        })
        .fold(f64::INFINITY, f64::min)
}

/// Nearly tangent cut edges whose surfaces stay clear of each other beside the
/// curve are exact (booleans.md §14).
#[test]
#[cfg_attr(not(feature = "slow-tests"), ignore = "slow: --features slow-tests")]
fn nearly_equal_crossing_cylinders() {
    for (k, gap) in [(1.0, 3e-5), (100.0, 3e-3), (1000.0, 1e-3)] {
        // A along X (R = k), B along Y with a radius `gap` smaller, axes
        // meeting: the two curves come within 2·√(2·k·gap) of each other on
        // A's top and bottom, where the surfaces are `gap` apart.
        let r = k - gap;
        let a = cyl_x([-3.0 * k, 0.0, 0.0], k, 6.0 * k);
        let b = cyl_y([0.0, -3.0 * k, 0.0], r, 6.0 * k);
        let (va, vb) = (PI * k * k * 6.0 * k, PI * r * r * 6.0 * k);
        let vi = crossing_cylinders(k, r, 0.0);
        let name = format!("R = {k}, r = R − {gap}");
        let i = run(&name, I, &a, &b, Some(exp(vi, 1).curved())).unwrap();
        let sine = min_marched_sine(&i);
        assert!(sine < 1e-2, "{name}: sine {sine}");
        run(&name, U, &a, &b, Some(exp(va + vb - vi, 1).curved()));
        run(&name, S, &a, &b, Some(exp(va - vi, 1).curved()));
        run(&name, S, &b, &a, Some(exp(vb - vi, 2).curved()));
        assert!((identities(&name, &a, va, &b, vb) - vi).abs() <= 2e-3 * (va + vb));
    }
}

#[test]
#[cfg_attr(not(feature = "slow-tests"), ignore = "slow: --features slow-tests")]
fn sphere_just_larger_than_a_cylinder() {
    // A sphere 3e-5 wider than a cylinder it nearly fills, off the axis:
    // the cut curves on both sides of the equator are nearly tangent.
    let c = cyl([0.0, 0.0, -2.0], 1.0, 4.0);
    let r = 1.01 + 3e-5;
    let s = make_sphere(&at(0.01, 0.0, 0.0), r).unwrap();
    let vi = identities(
        "sphere / cylinder",
        &c,
        PI * 4.0,
        &s,
        4.0 / 3.0 * PI * r.powi(3),
    );
    let i = intersect(&c, &s).unwrap();
    let i = valid(&i, &c, &s).unwrap();
    assert!(has_marched(&i));
    let sine = min_marched_sine(&i);
    assert!(sine < 1e-2, "sine {sine}");
    // Most of the sphere is inside the cylinder: the part outside is two
    // thin crescents, less than the sphere's shell outside radius 1.
    let vs = 4.0 / 3.0 * PI * r.powi(3);
    assert!(vi < vs && vi > 4.0 / 3.0 * PI * 0.99f64.powi(3), "{vi}");
}

/// A torus and a cylinder of its tube's radius that share a ball are tangent
/// at the two points where the ball's outlines cross, and their intersection
/// is a figure eight through both: two fillets that meet at a corner.
#[test]
fn a_cylinder_as_thick_as_the_tube_it_runs_into() {
    let (big, small) = (6.0, 1.0);
    let t = make_torus(&at(0.0, 0.0, 0.0), big, small).unwrap();
    let vt = 2.0 * PI * PI * big * small * small;
    // Along the torus' axis, its own axis through the tube's middle line.
    let c = cyl([big * 0.6, big * 0.8, -4.0], small, 9.0);
    identities("torus / cylinder on its ball", &t, vt, &c, PI * 9.0);
}

/// Nearly tangent configurations: a valid solid or a clean error, never a
/// broken solid (and `Uncertain` intersections fail the boolean).
#[test]
fn near_tangent_cases_fail_cleanly() {
    let uncertain = |r: &Result<BooleanResult, BooleanError>| {
        matches!(
            r,
            Err(BooleanError::FaceFace {
                error: crate::intersect::IsectError::Uncertain { .. },
                ..
            })
        )
    };
    let cases: Vec<(Solid, Solid)> = vec![
        // A sphere almost inscribed in a cylinder, slightly off its axis.
        (
            cyl([0.0, 0.0, -3.0], 2.0, 6.0),
            make_sphere(&at(3e-6, 0.0, 0.0), 2.0).unwrap(),
        ),
        (
            cyl([0.0, 0.0, -3.0], 2.0, 6.0),
            make_sphere(&at(3e-6, 0.0, 0.0), 2.0 - 1e-5).unwrap(),
        ),
    ];
    for (a, b) in &cases {
        for op in [U, I, S] {
            let r = boolean(op, a, b);
            if let Ok(r) = &r {
                valid(r, a, b);
            }
        }
    }
    // Refused in every operation: the surfaces come within a few
    // tolerances of touching beside the cut curves, so the tolerance
    // decides the topology.
    let refused: Vec<(&str, Solid, Solid)> = vec![
        // Equal cylinders whose axes miss each other by a hair (a saddle
        // 3e-6 wide between the two curves).
        (
            "axes 3e-6 apart",
            cyl_x([-4.0, 0.0, 0.0], 2.0, 8.0),
            cyl_y([0.0, -4.0, 3e-6], 2.0, 8.0),
        ),
        // Crossing cylinders whose radii differ by 3e-6.
        (
            "radii 3e-6 apart",
            cyl_x([-3.0, 0.0, 0.0], 1.0, 6.0),
            cyl_y([0.0, -3.0, 0.0], 1.0 - 3e-6, 6.0),
        ),
        // A sphere 3e-6 wider than the cylinder it nearly fills.
        (
            "sphere 3e-6 wider",
            cyl([0.0, 0.0, -2.0], 1.0, 4.0),
            make_sphere(&at(0.01, 0.0, 0.0), 1.01 + 3e-6).unwrap(),
        ),
    ];
    for (name, a, b) in &refused {
        for (op, x, y) in [(U, a, b), (I, a, b), (S, a, b), (S, b, a)] {
            let r = boolean(op, x, y);
            assert!(uncertain(&r), "{name} {op:?}: {:?}", r.map(|_| ()));
        }
    }
}

/// A blade standing on a conical hub (frustum from radius 40 at z = 6 to 14 at
/// the top). The blade's small end face (x = 16) meets the cone in a short
/// hyperbola arc, which the general method's coarse cells cross only outside
/// the overlap of the face boxes. Several hub heights and blade positions,
/// against the volume by quadrature.
#[test]
fn a_blade_on_a_cone_hub() {
    for h in [23.0, 24.0, 25.0, 26.0] {
        let cone = make_cone(&at(0.0, 0.0, 6.0), 40.0, 14.0, h).unwrap();
        let vc = PI * h / 3.0 * (40.0 * 40.0 + 40.0 * 14.0 + 14.0 * 14.0);
        for (x0, y0) in [(16.0, 2.5), (15.5, -1.25), (17.0, 6.0)] {
            let (lx, ly, lz) = (22.0, 2.5, 24.0);
            let blade = bx([x0, y0, 5.0], [lx, ly, lz]);
            // The blade's part inside the hub: above z = 6, below the
            // cone and the blade's top (z = 29).
            let n = 400;
            let (dx, dy) = (lx / n as f64, ly / n as f64);
            let mut vi = 0.0;
            for i in 0..n {
                for j in 0..n {
                    let x = x0 + (i as f64 + 0.5) * dx;
                    let y = y0 + (j as f64 + 0.5) * dy;
                    let zc = 6.0 + (40.0 - x.hypot(y)) * h / 26.0;
                    vi += (zc.min(29.0).min(6.0 + h) - 6.0).clamp(0.0, 30.0) * dx * dy;
                }
            }
            let name = format!("hub {h}, blade at ({x0}, {y0})");
            let vb = lx * ly * lz;
            run(&name, U, &cone, &blade, Some(exp(vc + vb - vi, 1).curved()));
            run(&name, S, &cone, &blade, Some(exp(vc - vi, 1).curved()));
        }
    }
}
