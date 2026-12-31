// SPDX-License-Identifier: AGPL-3.0-or-later
//! Parts of ways: where something holds along them, and a little farther.

use super::chain::{without_idle, Chain};
use glam::DVec3;

/// The stretches of `chains` where `holds`, looked at every `step`, each
/// carried on by `more` at both ends. A closed way that holds all round stays
/// closed.
pub fn of(chains: Vec<Chain>, step: f64, more: f64, holds: &dyn Fn(DVec3) -> bool) -> Vec<Chain> {
    let mut out = Vec::new();
    for c in chains {
        let points = close(&c.points, step);
        let is: Vec<bool> = points.iter().map(|p| holds(*p)).collect();
        if is.iter().all(|h| *h) {
            out.push(c);
            continue;
        }
        let mut far = vec![0.0];
        for p in points.windows(2) {
            far.push(far[far.len() - 1] + p[0].distance(p[1]));
        }
        // How far each point is from one where it holds.
        let mut near = vec![f64::INFINITY; points.len()];
        let mut last = f64::NEG_INFINITY;
        for i in 0..points.len() {
            if is[i] {
                last = far[i];
            }
            near[i] = far[i] - last;
        }
        let mut next = f64::INFINITY;
        for i in (0..points.len()).rev() {
            if is[i] {
                next = far[i];
            }
            near[i] = near[i].min(next - far[i]);
        }
        let mut run: Vec<DVec3> = Vec::new();
        for (p, n) in points.iter().zip(&near) {
            if *n <= more {
                run.push(*p);
            } else {
                put(&mut out, &mut run);
            }
        }
        put(&mut out, &mut run);
    }
    out
}

fn put(out: &mut Vec<Chain>, run: &mut Vec<DVec3>) {
    let points = without_idle(std::mem::take(run));
    if points.len() > 1 {
        out.push(Chain {
            points,
            closed: false,
        });
    }
}

/// The same way with points no farther than `step` apart.
fn close(points: &[DVec3], step: f64) -> Vec<DVec3> {
    let mut out: Vec<DVec3> = points.first().copied().into_iter().collect();
    for p in points.windows(2) {
        let n = (p[0].distance(p[1]) / step).ceil().max(1.0) as usize;
        out.extend((1..=n).map(|k| p[0].lerp(p[1], k as f64 / n as f64)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_way_falls_into_the_stretches_that_hold() {
        let line = Chain {
            points: vec![DVec3::ZERO, DVec3::X * 10.0],
            closed: false,
        };
        let holds = |p: DVec3| p.x < 2.0 || p.x > 7.0;
        let found = of(vec![line.clone()], 0.1, 0.5, &holds);
        assert_eq!(found.len(), 2);
        assert!((found[0].length() - 2.5).abs() < 0.11);
        assert!((found[1].length() - 3.5).abs() < 0.11);
        assert_eq!(of(vec![line.clone()], 0.1, 0.0, &|_| true), [line.clone()]);
        assert!(of(vec![line], 0.1, 0.0, &|_| false).is_empty());
    }
}
