// SPDX-License-Identifier: AGPL-3.0-or-later
//! Notches against closed forms: a round hole in a wide plate (G. Kirsch,
//! 1898) and a wall whose stress is straight.

use super::*;
use crate::curve::SnCurve;
use glam::DVec3;
use kangal_matdata::builtin::find;

fn near(got: f64, want: f64, part: f64) {
    assert!((got / want - 1.0).abs() < part, "{got} for {want}");
}

/// The low carbon steel of the paper: 8.5 MPa·√m and 338 MPa, both ranges.
#[test]
fn the_length_of_a_low_carbon_steel() {
    near(critical_length(8.5 * 1000f64.sqrt(), 338.0), 0.201305, 1e-5);
}

#[test]
fn steels_without_a_threshold_go_by_their_strength() {
    let of = of_steel;
    near(of(604.0).mm, 0.31444 * 0.137, 1e-3);
    // Half way between 535 and 604 MPa over the root.
    let root = 0.5 * (0.175f64.sqrt() + 0.137f64.sqrt());
    near(of(569.5).mm, 0.31444 * root * root, 1e-3);
    assert_eq!(of(604.0).from, Source::Strength);
    assert_eq!(
        (of(1129.0).from, of(413.0).from),
        (Source::Strength, Source::Strength)
    );
    assert_eq!(
        (of(1500.0).from, of(300.0).from),
        (Source::OutsideTests, Source::OutsideTests)
    );
    near(of(1500.0).mm, 0.31444 * 0.021, 1e-3);
}

/// Goodman from nothing: `a / (1 - a / Rm)` is the reversed limit.
#[test]
fn the_limit_from_nothing_follows_the_mean_stress() {
    let curve = SnCurve::slope(200.0, 1e6, 5.0, Some(-1.0)).unwrap();
    let life = StressLife::new(curve, Some(600.0), None);
    near(life.limit_range().unwrap(), 2.0 * 150.0, 1e-6);
    let mut steel = find("Steel S355").unwrap();
    steel.crack_growth = Default::default();
    let by_strength = Length::of(&steel, &life, 293.15).unwrap();
    assert_eq!(by_strength.from, Source::Strength);
    near(by_strength.mm, of_steel(600.0).mm, 1e-12);
}

/// A piece of a plate beside a hole of the radius `a`, nodes in rings that are
/// `step` apart at the hole. The skin is the wall of the hole alone.
struct Plate {
    nodes: Vec<DVec3>,
    triangles: Vec<[u32; 3]>,
    stress: Vec<[f64; 6]>,
}

const AROUND: usize = 41;
const LAYERS: usize = 5;

fn plate(a: f64, step: f64) -> Plate {
    let mut depths = vec![0.0];
    while depths[depths.len() - 1] < 0.6 {
        let last = depths[depths.len() - 1];
        depths.push(last + step.max(0.25 * last));
    }
    let mut out = Plate {
        nodes: Vec::new(),
        triangles: Vec::new(),
        stress: Vec::new(),
    };
    for (ring, depth) in depths.iter().enumerate() {
        for i in 0..AROUND {
            let angle = 0.02 / a * (i as f64 - (AROUND / 2) as f64);
            for k in 0..LAYERS {
                let r = a + depth;
                let z = 0.02 * (k as f64 - 2.0);
                out.nodes
                    .push(DVec3::new(r * angle.cos(), r * angle.sin(), z));
                let q = a / r;
                // Pulled by 1 MPa along Y, along the ring beside the hole.
                out.stress.push([
                    0.0,
                    1.0 + 0.5 * q.powi(2) + 1.5 * q.powi(4),
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                ]);
                if ring == 0 && i > 0 && k > 0 {
                    let at = |i: usize, k: usize| (i * LAYERS + k) as u32;
                    let (p, q) = (at(i - 1, k - 1), at(i, k - 1));
                    let (r, s) = (at(i, k), at(i - 1, k));
                    // Out of the material is towards the axis.
                    out.triangles.extend([[p, r, q], [p, s, r]]);
                }
            }
        }
    }
    out
}

/// The stress that counts in the middle of the wall of the hole.
fn at_hole(a: f64, step: f64, reading: Reading) -> (f64, Support) {
    let p = plate(a, step);
    let body = Body {
        nodes: &p.nodes,
        triangles: &p.triangles,
    };
    let support = Support::of(body, &[&p.stress], reading, 0.201305).unwrap();
    let node = AROUND / 2 * LAYERS + LAYERS / 2;
    let counts = support.applied(&p.stress)[node][1];
    (counts, support)
}

/// At half of the length and over twice of it: 2.066710 and 1.792371 times
/// the pull for a hole of 1 mm, 2.467306 over it for one of 4 mm.
#[test]
fn a_small_hole_counts_less_than_its_peak() {
    for (a, reading, want) in [
        (0.5, Reading::Point, 2.066710),
        (0.5, Reading::Line, 1.792371),
        (2.0, Reading::Line, 2.467306),
    ] {
        let (counts, support) = at_hole(a, 0.02, reading);
        assert!(!support.is_nothing() && support.coarse == 0 && support.thin == 0);
        near(counts, want, 0.015);
    }
}

/// A mesh that cannot show the fall keeps the peak, and says how fine it has
/// to be.
#[test]
fn a_coarse_mesh_gives_no_support() {
    let (counts, support) = at_hole(0.5, 0.2, Reading::Line);
    assert_eq!(counts, 3.0);
    assert!(support.is_nothing() && support.coarse > 0 && support.decides);
    near(support.wanted, 0.5 * 0.201305, 1e-9);
}

/// 300 MPa at the top of a wall of 4 mm and -100 at its bottom: 289.9347 at
/// half of the length and 279.8695 over twice of it; and a wall thinner than
/// that counts to its middle, where a straight stress has its mean.
#[test]
fn a_bent_wall_counts_a_little_below_its_skin() {
    let of = |thickness: f64, reading: Reading| {
        let (mut nodes, mut stress) = (Vec::new(), Vec::new());
        let layers = 40;
        for k in 0..=layers {
            let part = f64::from(k) / f64::from(layers);
            for (x, y) in (0..5).flat_map(|x| (0..5).map(move |y| (x, y))) {
                let across = 0.05 * thickness;
                let at = [f64::from(x) * across, f64::from(y) * across];
                nodes.push(DVec3::new(at[0], at[1], -part * thickness));
                stress.push([300.0 - 400.0 * part, 0.0, 0.0, 0.0, 0.0, 0.0]);
            }
        }
        let mut triangles = Vec::new();
        for (x, y) in (0..4u32).flat_map(|x| (0..4u32).map(move |y| (x, y))) {
            let at = |x: u32, y: u32| 5 * x + y;
            let (p, q, r, s) = (at(x, y), at(x + 1, y), at(x + 1, y + 1), at(x, y + 1));
            triangles.extend([[p, q, r], [p, r, s]]);
            let low = |t: [u32; 3]| t.map(|n| n + 25 * layers as u32);
            triangles.extend([low([p, r, q]), low([p, s, r])]);
        }
        let body = Body {
            nodes: &nodes,
            triangles: &triangles,
        };
        let support = Support::of(body, &[&stress], reading, 0.201305).unwrap();
        (support.applied(&stress)[12][0], support.thin)
    };
    near(of(4.0, Reading::Line).0, 279.8695, 1e-6);
    let (thin, cut) = of(0.4, Reading::Line);
    near(thin, 200.0, 1e-6);
    assert!(cut > 0);
}
