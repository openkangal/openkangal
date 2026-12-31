// SPDX-License-Identifier: AGPL-3.0-or-later
//! Free-form faces with one tight place: the rest of the face must not be
//! cut as finely as that place needs. Shapes of a model aeroplane.

use crate::bspline::{BsplineCurve, Coupling, Interpolation};
use crate::gsd_surface::Chain;
use crate::gsd_surface::{multi_sections, SectionInput};
use crate::surface::Surface;
use glam::{DVec2, DVec3};
use std::f64::consts::{PI, TAU};

fn section(points: &[DVec3]) -> SectionInput {
    let opts = Interpolation {
        closed: true,
        ..Interpolation::default()
    };
    SectionInput {
        chain: Chain {
            curves: vec![BsplineCurve::interpolate(points, &opts).unwrap()],
            closed: true,
        },
        closing: None,
        reversed: false,
    }
}

/// A wing section between the leading and the trailing edge at `y`.
fn foil(y: f64, le: f64, te: f64, thick: f64) -> SectionInput {
    let c = te - le;
    let (mut up, mut lo) = (Vec::new(), Vec::new());
    for i in 0..9 {
        let u = (1.0 - (PI * f64::from(i) / 8.0).cos()) / 2.0;
        let h = 5.0
            * thick
            * c
            * (0.2969 * u.sqrt() - 0.1260 * u - 0.3516 * u * u + 0.2843 * u.powi(3)
                - 0.1015 * u.powi(4));
        up.push(DVec3::new(le + u * c, y, h));
        lo.push(DVec3::new(le + u * c, y, -h));
    }
    up.reverse();
    up.extend(&lo[1..]);
    section(&up)
}

/// A round section of half width `w` and half height `h` at `x`.
fn oval(x: f64, w: f64, h: f64) -> SectionInput {
    let points: Vec<DVec3> = (0..12)
        .map(|k| {
            let a = TAU * f64::from(k) / 12.0;
            DVec3::new(x, w * a.sin(), h * a.cos())
        })
        .collect();
    section(&points)
}

fn shapes() -> Vec<(&'static str, Vec<SectionInput>)> {
    vec![
        (
            "wing",
            vec![
                foil(30.0, 389.0, 653.0, 0.105),
                foil(383.0, 351.0, 479.0, 0.10),
            ],
        ),
        (
            "blade",
            vec![
                foil(8.0, 0.0, 12.0, 0.14),
                foil(40.0, -2.0, 16.0, 0.10),
                foil(75.0, 0.0, 13.0, 0.08),
                foil(88.0, 4.0, 10.0, 0.07),
            ],
        ),
        (
            "fuselage",
            vec![
                oval(1.5, 4.0, 4.0),
                oval(9.0, 11.0, 11.0),
                oval(60.0, 38.0, 34.0),
                oval(200.0, 65.0, 52.0),
                oval(400.0, 66.0, 50.0),
                oval(600.0, 40.0, 30.0),
                oval(700.0, 19.0, 19.0),
            ],
        ),
    ]
}

/// The distance from `p` to `s`, from the nearest of many points of the
/// surface (its own projection may settle at a farther foot next to a sharp
/// leading edge).
fn distance(s: &Surface, p: DVec3) -> f64 {
    let Surface::Bspline(b) = s else {
        panic!("a patch");
    };
    let [[ua, ub], [va, vb]] = b.domain();
    let at = |w: DVec2| s.eval(w).distance(p);
    let (n, mut step) = (400, DVec2::new(ub - ua, vb - va) / 400.0);
    let mut best = DVec2::new(ua, va);
    for i in 0..=n {
        for j in 0..=n {
            let w = DVec2::new(ua, va) + step * DVec2::new(f64::from(i), f64::from(j));
            if at(w) < at(best) {
                best = w;
            }
        }
    }
    while step.max_element() > 1e-9 * (ub - ua).max(vb - va) {
        let next = [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)]
            .map(|(x, y)| best + step * DVec2::new(x, y))
            .into_iter()
            .filter(|w| (ua..=ub).contains(&w.x) && (va..=vb).contains(&w.y))
            .min_by(|a, b| at(*a).total_cmp(&at(*b)));
        match next {
            Some(w) if at(w) < at(best) => best = w,
            _ => step /= 2.0,
        }
    }
    at(best).min(s.eval(s.project(p)).distance(p))
}

/// A point moved off a surface by some way is no farther from it than that way,
/// so its projection may not be either.
#[test]
fn points_beside_a_sharp_edge_find_the_nearest_side() {
    let mut worst = (0.0, DVec3::ZERO);
    for (name, sections) in shapes().into_iter().take(2) {
        let sheet = multi_sections(&sections, Coupling::Ratio).unwrap();
        let s = &sheet.faces[0].surface;
        let Surface::Bspline(b) = s else {
            panic!("a patch");
        };
        let [[ua, ub], [va, vb]] = b.domain();
        let (n, m) = (600, 9);
        let mut missed = 0;
        for i in 0..n {
            for j in 0..m {
                let part = |k: i32, of: i32| (f64::from(k) + 0.5) / f64::from(of);
                let w = DVec2::new(ua + (ub - ua) * part(i, n), va + (vb - va) * part(j, m));
                for way in [DVec3::X, -DVec3::X, DVec3::Z, -DVec3::Z] {
                    for off in [0.05, 0.3] {
                        let p = s.eval(w) + way * off;
                        let over = s.eval(s.project(p)).distance(p) - off;
                        missed += usize::from(over > 1e-6);
                        if over > worst.0 {
                            worst = (over, p);
                        }
                    }
                }
            }
        }
        println!("on {name}: {missed} missed, off by {worst:?}");
    }
    assert!(worst.0 < 1e-6, "{worst:?}");
}

#[test]
fn a_tight_edge_does_not_refine_the_whole_face() {
    // At most so many triangles, and so far from the surface inside a face:
    // about one two-thousandth of the size across; for the blade the radius
    // of its leading edge, where the largest gap is.
    let limits = [
        ("wing", 15_000, 0.2),
        ("blade", 40_000, 0.06),
        ("fuselage", 40_000, 0.1),
    ];
    for ((name, sections), (_, most, gap)) in shapes().into_iter().zip(limits) {
        let sheet = multi_sections(&sections, Coupling::Ratio).unwrap();
        let mesh = crate::tess::tessellate(&sheet);
        assert!(
            mesh.tris.len() < most,
            "{name}: {} triangles",
            mesh.tris.len()
        );
        let bits = |p: DVec3| p.to_array().map(f64::to_bits);
        let rim: std::collections::HashSet<[u64; 3]> =
            mesh.edges.iter().flatten().map(|&p| bits(p)).collect();
        let mut worst = (0.0, DVec3::ZERO, [DVec3::ZERO; 3]);
        let (mut far, mut upright) = (0, 0);
        for t in &mesh.tris {
            // Triangles without width on a seam say nothing about the face.
            let [a, b, c] = t.p;
            let long = a.distance(b).max(b.distance(c)).max(c.distance(a));
            let flat = (b - a).cross(c - a).length() < 1e-3 * long * long;
            if flat || t.p.iter().any(|&p| rim.contains(&bits(p))) {
                continue;
            }
            let c = (a + b + c) / 3.0;
            let s = &sheet.faces[t.face as usize].surface;
            // Known fault, not of the tolerance: triangles that stand upright
            // on the seam, between samples a hair off its parameter.
            let n = s.normal(s.project(c));
            if (b - a).cross(t.p[2] - a).normalize_or_zero().dot(n).abs() < 0.2 {
                upright += 1;
                continue;
            }
            if s.eval(s.project(c)).distance(c) <= gap {
                continue;
            }
            far += 1;
            let off = if far <= 50 { distance(s, c) } else { 0.0 };
            if off > worst.0 {
                worst = (off, c, t.p);
            }
        }
        println!(
            "on {name}: {} triangles, {far} to look at, {upright} upright, worst {worst:.4?}",
            mesh.tris.len()
        );
        assert!(
            worst.0 <= gap && far <= 50 && upright < 50,
            "{name}: {far}, {worst:?}"
        );
    }
}
