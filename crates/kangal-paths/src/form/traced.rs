// SPDX-License-Identifier: AGPL-3.0-or-later
//! Along inner corners (docs/design/tool-paths-forms.md, "Inner corners"): the
//! ball stands on both faces there at once, so on its way across the place where
//! it touches jumps from one to the other. This file stands alone.

use super::chain::{without_idle, Chain};
use super::finish::{over, rows};
use super::skin::Over;
use glam::{DVec2, DVec3};

/// A jump of the normal by less than this is a bend, radians.
const JUMP: f64 = 20.0 * std::f64::consts::PI / 180.0;

/// The normal of the part where the cutter touches it.
fn normal(on: &Over, x: DVec2) -> Option<DVec3> {
    let cutter = on.cutter.grown(on.left);
    let rest = on.skin.rest(x, &cutter)?;
    // On the lowest height it stands on nothing.
    if rest.tip + on.left < on.lowest {
        return None;
    }
    let far = rest.at.distance(x);
    let side = ((far - cutter.flat) / cutter.round).clamp(0.0, 1.0);
    let out = (x - rest.at) / far.max(1e-300) * side;
    Some(out.extend((1.0 - side * side).sqrt()))
}

/// Does the place of touch jump between `a` and `b`, however near they are?
fn jump(on: &Over, a: DVec2, b: DVec2) -> Option<DVec2> {
    let turns = |p: DVec3, q: DVec3| p.dot(q).clamp(-1.0, 1.0).acos() > JUMP;
    let (mut a, mut b) = ((a, normal(on, a)?), (b, normal(on, b)?));
    while a.0.distance(b.0) > 1e-7 {
        if !turns(a.1, b.1) {
            return None;
        }
        let m = 0.5 * (a.0 + b.0);
        let own = (m, normal(on, m)?);
        // The half with the larger turn.
        match a.1.dot(own.1) < own.1.dot(b.1) {
            true => b = own,
            false => a = own,
        }
    }
    turns(a.1, b.1).then_some(b.0)
}

/// The places of jumps along rows at `angle`, joined from row to row.
fn across(on: &Over, lo: DVec2, hi: DVec2, angle: f64, apart: f64) -> Vec<Vec<DVec2>> {
    let step = on.cutter.radius() / 6.0;
    let mut open: Vec<Vec<DVec2>> = Vec::new();
    let mut done: Vec<Vec<DVec2>> = Vec::new();
    for [a, b] in rows(lo, hi, angle, apart) {
        let n = (a.distance(b) / step).ceil().max(1.0) as usize;
        let at = |k: usize| a.lerp(b, k as f64 / n as f64);
        let mut found: Vec<DVec2> = (1..=n).filter_map(|k| jump(on, at(k - 1), at(k))).collect();
        let mut still = Vec::new();
        for mut line in open {
            let last = line[line.len() - 1];
            // A corner that leans by 60 degrees to the rows is still followed.
            let near = (0..found.len())
                .map(|k| (found[k].distance(last), k))
                .filter(|f| f.0 <= 2.0 * apart)
                .min_by(|a, b| a.0.total_cmp(&b.0));
            match near {
                Some((_, k)) => {
                    line.push(found.swap_remove(k));
                    still.push(line);
                }
                None => done.push(line),
            }
        }
        still.extend(found.into_iter().map(|p| vec![p]));
        open = still;
    }
    done.extend(open);
    done.retain(|l| l.len() > 1);
    done
}

fn to_line(p: DVec2, line: &[DVec2]) -> f64 {
    let one = |s: &[DVec2]| {
        let d = s[1] - s[0];
        let t = ((p - s[0]).dot(d) / d.length_squared().max(1e-300)).clamp(0.0, 1.0);
        p.distance(s[0] + d * t)
    };
    line.windows(2).map(one).fold(f64::INFINITY, f64::min)
}

/// `line` moved by `by` to its left.
fn beside(line: &[DVec2], by: f64) -> Vec<DVec2> {
    let n = line.len();
    let one = |k: usize| {
        let way = line[(k + 1).min(n - 1)] - line[k.saturating_sub(1)];
        line[k] + way.normalize_or_zero().perp() * by
    };
    (0..n).map(one).collect()
}

/// The ways along the inner corners over the box, looked for on rows `apart`;
/// with `more` ways to each side, `step` from each other, the outer ones first.
/// Needs a cutter with a rounded rim.
pub fn corners(
    on: &Over,
    [lo, hi]: [DVec2; 2],
    apart: f64,
    more: usize,
    step: f64,
    sag: f64,
) -> Vec<Chain> {
    if on.cutter.round <= 0.0 {
        return Vec::new();
    }
    // One that runs along the rows is met by those across them.
    let mut all = across(on, lo, hi, 0.0, apart);
    let up = across(on, lo, hi, std::f64::consts::FRAC_PI_2, apart);
    for line in up {
        let known = |p: &DVec2| all.iter().any(|a| to_line(*p, a) < 0.5 * apart);
        if !line.iter().all(known) {
            all.push(line);
        }
    }
    let mut out = Vec::new();
    for line in &all {
        for k in (0..=more).rev() {
            let sides: &[f64] = if k == 0 { &[0.0] } else { &[1.0, -1.0] };
            for side in sides {
                let own = beside(line, side * k as f64 * step);
                let mut points: Vec<DVec3> = Vec::new();
                for p in own.windows(2) {
                    points.extend(over(on, p[0], p[1], sag));
                }
                out.push(Chain {
                    points: without_idle(points),
                    closed: false,
                });
            }
        }
    }
    out.retain(|c| c.points.len() > 1);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::form::cutter::Cutter;
    use crate::form::skin::Skin;

    /// Slopes of the angle `g` that meet along y: raised or hollow.
    fn roof(g: f64, hollow: bool) -> Skin {
        let up = if hollow { g.tan() } else { -g.tan() };
        let c = |x: f64, y: f64| DVec3::new(x, y, x.abs() * up);
        let half = |s: f64| {
            let [a, b, e, f] = [
                c(0.0, 0.0),
                c(20.0 * s, 0.0),
                c(20.0 * s, 30.0),
                c(0.0, 30.0),
            ];
            [[a, b, e], [a, e, f]]
        };
        Skin::new(half(1.0).into_iter().chain(half(-1.0)))
    }

    #[test]
    fn a_groove_is_followed_and_a_ridge_is_none() {
        let g = 30f64.to_radians();
        let boxed = [DVec2::new(-10.1, 5.0), DVec2::new(12.3, 25.0)];
        let on = |skin| Over {
            skin,
            cutter: Cutter::ball(3.0),
            left: 0.0,
            away: None,
            lowest: -50.0,
        };
        let skin = roof(g, true);
        let found = corners(&on(&skin), boxed, 1.0, 1, 0.5, 0.005);
        assert_eq!(found.len(), 3);
        let middle = &found[2];
        // The ball touches both slopes: its middle r / cos g over the groove.
        let tip = 3.0 / g.cos() - 3.0;
        for p in &middle.points {
            assert!(p.x.abs() < 1e-6 && (p.z - tip).abs() < 1e-6, "{p}");
        }
        assert!((middle.length() - 20.0).abs() < 1e-6);
        for c in &found[..2] {
            assert!(c.points.iter().all(|p| (p.x.abs() - 0.5).abs() < 1e-6));
        }
        assert!(corners(&on(&roof(g, false)), boxed, 1.0, 1, 0.5, 0.005).is_empty());
    }
}
