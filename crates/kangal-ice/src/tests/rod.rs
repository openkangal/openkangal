// SPDX-License-Identifier: AGPL-3.0-or-later
//! Drops against a rod across a stream without friction, by the net and against flights in one
//! plane (lengths in radii of the rod, speeds in that of the stream).

use crate::*;
use glam::{DVec2, DVec3};
use std::collections::HashMap;

/// So far before the rod they set out.
const FROM: f64 = -30.0;
/// The rod is this long to both sides.
const HALF: f64 = 1.0;

fn stream(p: DVec2) -> DVec2 {
    let r = p.length_squared().powi(2);
    DVec2::new(1.0 + (p.y * p.y - p.x * p.x) / r, -2.0 * p.x * p.y / r)
}

/// Below an inertia of 1/8 the drop on the axis comes nearer to the rod for ever and never
/// strikes: after so many steps it has not. All others need far fewer.
const STEPS: usize = 50_000;

/// Where a drop from `y` strikes; `k`: its inertia, `re`: its number of Reynolds, 0 for slow
/// drops.
fn strikes(k: f64, re: f64, y: f64) -> Option<DVec2> {
    let pull = |p: DVec2, v: DVec2| {
        let slip = stream(p) - v;
        slip * ((1.0 + 0.15 * (slip.length() * re).powf(0.687)) / k)
    };
    let mut p = DVec2::new(FROM, y);
    let mut v = stream(p);
    for _ in 0..STEPS {
        if p.x >= 2.0 {
            break;
        }
        let r = p.length();
        let mut h = (0.02 * r).min(0.25 * k / (1.0 + 0.15 * re.powf(0.687)));
        if r < 1.15 {
            h = h.min(0.002 + 0.05 * (r - 1.0).abs());
        }
        let (a1, v1) = (pull(p, v), v);
        let (a2, v2) = (
            pull(p + v1 * (0.5 * h), v + a1 * (0.5 * h)),
            v + a1 * (0.5 * h),
        );
        let (a3, v3) = (
            pull(p + v2 * (0.5 * h), v + a2 * (0.5 * h)),
            v + a2 * (0.5 * h),
        );
        let (a4, v4) = (pull(p + v3 * h, v + a3 * h), v + a3 * h);
        let to = p + (v1 + v2 * 2.0 + v3 * 2.0 + v4) * (h / 6.0);
        v += (a1 + a2 * 2.0 + a3 * 2.0 + a4) * (h / 6.0);
        if to.length() < 1.0 {
            return Some(p.lerp(to, (r - 1.0) / (r - to.length())));
        }
        p = to;
    }
    None
}

/// Shares at the nose, of the whole front, and how far round it goes, degrees: the last is told
/// some degrees short, for drops graze the end.
fn caught(k: f64, re: f64) -> [f64; 3] {
    let net = Net {
        middle: DVec3::new(FROM, 0.0, 0.0),
        ways: [DVec3::Y, DVec3::Z],
        step: 0.05,
        low: [-21, -22],
        high: [21, 22],
        cuts: 5,
    };
    let mut known: HashMap<u64, (Option<DVec2>, f64)> = HashMap::new();
    let mut fly = |all: &[DVec3]| -> Vec<Drop> {
        let one = |p: &DVec3| {
            let own = known.entry((p.y + 0.0).to_bits());
            let (hit, square) = *own.or_insert_with(|| {
                let start = DVec2::new(FROM, p.y);
                (strikes(k, re, p.y), stream(start).x)
            });
            let hit = hit.filter(|_| p.z.abs() <= HALF);
            Drop {
                mark: hit.map(|h| Mark {
                    at: h.extend(p.z),
                    skin: 7,
                }),
                square,
            }
        };
        all.iter().map(one).collect()
    };
    let out = tubes(net, &mut fly);
    assert!(!out.cut_off);
    let angle = |p: DVec3| p.y.atan2(-p.x).to_degrees();
    let (mut whole, mut nose, mut end) = (0.0, [0.0; 2], 0.0f64);
    // Whole tubes about the front line, what they bring over the wall they strike: each is up to
    // eight degrees wide, too wide to be cut at an angle.
    const NEAR: f64 = 8.0;
    for patch in &out.patches {
        assert_eq!(patch.skin, 7);
        let [a, b, c] = patch.corners;
        let wall = 0.5 * (b - a).cross(c - a).length();
        if wall > 0.0 && patch.corners.iter().all(|p| angle(*p).abs() < NEAR) {
            nose[0] += patch.area;
            nose[1] += wall;
        }
        patch.spread(0.01, &mut |p, area| {
            whole += area;
            end = end.max(angle(p).abs());
        });
    }
    [nose[0] / nose[1], whole / (2.0 * 2.0 * HALF), end]
}

#[test]
fn slow_drops_strike_as_the_flights_tell() {
    assert_eq!(caught(0.12, 0.0)[1], 0.0);
    for (k, nose, whole, end) in [
        (0.5, 0.3771, 0.1858, 39.83),
        (1.0, 0.5667, 0.3826, 56.90),
        (4.0, 0.8295, 0.7338, 78.16),
    ] {
        let is = caught(k, 0.0);
        println!("{k}: {is:?}");
        assert!((is[0] / nose - 1.0).abs() < 0.015, "{k}: {is:?}");
        assert!((is[1] / whole - 1.0).abs() < 0.01, "{k}: {is:?}");
        assert!((is[2] - end).abs() < 3.5, "{k}: {is:?}");
    }
}

#[test]
fn drops_with_their_real_drag_strike_less() {
    for (k, re, nose, whole, end) in [
        (4.09, 132.1, 0.6928, 0.5069, 61.89),
        (1.0, 50.0, 0.4329, 0.2204, 41.33),
    ] {
        let is = caught(k, re);
        println!("{k}: {is:?}");
        assert!((is[0] / nose - 1.0).abs() < 0.015, "{k}: {is:?}");
        assert!((is[1] / whole - 1.0).abs() < 0.01, "{k}: {is:?}");
        assert!((is[2] - end).abs() < 3.5, "{k}: {is:?}");
    }
}

/// The water of a tube is all put somewhere.
#[test]
fn a_tube_is_spread_whole() {
    let patch = Patch {
        corners: [DVec3::ZERO, DVec3::X, DVec3::Y],
        skin: 0,
        area: 0.3,
    };
    for size in [2.0, 0.4, 0.01] {
        let (mut sum, mut middle) = (0.0, DVec3::ZERO);
        patch.spread(size, &mut |p, part| {
            assert!(p.x > 0.0 && p.y > 0.0 && p.x + p.y < 1.0);
            sum += part;
            middle += p * part;
        });
        assert!((sum - 0.3).abs() < 1e-12);
        assert!((middle / sum - DVec3::new(1.0, 1.0, 0.0) / 3.0).length() < 1e-12);
    }
}
