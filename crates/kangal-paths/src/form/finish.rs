// SPDX-License-Identifier: AGPL-3.0-or-later
//! The last cut over a free form (docs/design/tool-paths-forms.md, "By lines",
//! "By height"): lines beside each other, or ways at even heights.

use super::chain::{without_idle, Chain};
use super::contour::Tips;
use super::skin::Over;
use crate::mill::depths;
use glam::{DVec2, DVec3, Vec3Swizzles};

/// Straight ways over a box seen from above, at `angle` (radians) to X, no
/// farther than `apart` from each other. The outer ones lie on its rim.
pub fn rows(lo: DVec2, hi: DVec2, angle: f64, apart: f64) -> Vec<[DVec2; 2]> {
    let along = DVec2::from_angle(angle);
    let across = along.perp();
    let corners = [lo, DVec2::new(hi.x, lo.y), hi, DVec2::new(lo.x, hi.y)];
    let reach = corners.map(|c| c.dot(across));
    let from = reach.into_iter().fold(f64::INFINITY, f64::min);
    let to = reach.into_iter().fold(f64::NEG_INFINITY, f64::max);
    let good = apart > 0.0 && to > from;
    if !good {
        return Vec::new();
    }
    let n = ((to - from) / apart - 1e-9).ceil().max(1.0) as usize;
    let one = |k: usize| {
        let base = across * (from + (to - from) * k as f64 / n as f64);
        let (mut a, mut b) = (f64::NEG_INFINITY, f64::INFINITY);
        for i in 0..2 {
            let (p, d) = (base[i], along[i]);
            if d.abs() < 1e-12 {
                if p < lo[i] - 1e-9 || p > hi[i] + 1e-9 {
                    return None;
                }
                continue;
            }
            let (s, t) = ((lo[i] - p) / d, (hi[i] - p) / d);
            (a, b) = (a.max(s.min(t)), b.min(s.max(t)));
        }
        (b - a > 1e-6).then(|| [base + along * a, base + along * b])
    };
    (0..=n).filter_map(one).collect()
}

/// The way of the tip straight over the part from `a` to `b`, seen from above, no
/// farther than `sag` above or below the lines between its points.
pub fn over(on: &Over, a: DVec2, b: DVec2, sag: f64) -> Vec<DVec3> {
    fn halve(on: &Over, a: DVec3, b: DVec3, sag: f64, out: &mut Vec<DVec3>) {
        let m = 0.5 * (a + b);
        let there = m.xy().extend(on.tip(m.xy()));
        if (there.z - m.z).abs() <= sag || a.xy().distance(b.xy()) <= 0.5 * sag {
            return;
        }
        halve(on, a, there, sag, out);
        out.push(there);
        halve(on, there, b, sag, out);
    }
    let at = |p: DVec2| p.extend(on.tip(p));
    let base = (on.cutter.radius() / 6.0).max(4.0 * sag);
    let n = (a.distance(b) / base).ceil().max(1.0) as usize;
    let mut out = vec![at(a)];
    for k in 1..=n {
        let from = out[out.len() - 1];
        let to = at(a.lerp(b, k as f64 / n as f64));
        halve(on, from, to, sag, &mut out);
        out.push(to);
    }
    without_idle(out)
}

/// Lines beside each other over the box.
pub fn by_lines(on: &Over, lo: DVec2, hi: DVec2, angle: f64, apart: f64, sag: f64) -> Vec<Chain> {
    let all = rows(lo, hi, angle, apart).into_iter();
    all.map(|[a, b]| Chain {
        points: over(on, a, b, sag),
        closed: false,
    })
    .collect()
}

/// Ways at heights no farther than `down` apart, from the highest place of the
/// part to `lowest`; those of one height together.
pub fn by_height(tips: &Tips, lowest: f64, down: f64, sag: f64) -> Vec<Vec<Chain>> {
    let zs = depths(tips.highest(), lowest, down);
    let at = |z: f64| {
        let all = tips.borders(z, sag).into_iter();
        all.map(|b| Chain {
            points: without_idle(b.points.iter().map(|p| p.extend(z)).collect()),
            closed: b.closed,
        })
        .filter(|c| c.points.len() > 1)
        .collect()
    };
    zs.into_iter().map(at).collect()
}
