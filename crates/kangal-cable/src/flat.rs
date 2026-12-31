// SPDX-License-Identifier: AGPL-3.0-or-later
//! A bundle without loops laid flat with its true lengths. Every run gets a
//! part of the angle at its node as large as the part of the ends behind it.
//! It and all behind it stay in there, so nothing crosses.

use crate::Net;
use std::f64::consts::{PI, TAU};

/// The most angle a single run takes: from half a turn on parts could meet.
const WIDEST: f64 = 170.0 / 180.0 * PI;

/// Why it cannot be laid flat.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotFlat {
    /// Two ways lead to one node: lengths would not fit.
    Loop,
    /// Not all runs hang together.
    Parted,
    /// A run is shorter than the arc it begins with.
    Short(usize),
    /// With round corners two runs would lie across each other.
    Crossed,
}

/// Where the nodes of `net` lie when `root` stays at the origin. The first run
/// from it goes along x.
pub fn lay(net: &Net, root: usize) -> Result<Vec<[f64; 2]>, NotFlat> {
    let mut before: Vec<Option<usize>> = vec![None; net.nodes];
    let mut order = vec![root];
    let mut known = vec![false; net.nodes];
    known[root] = true;
    let mut used = vec![false; net.runs.len()];
    let mut behind: Vec<Vec<(usize, f64)>> = vec![Vec::new(); net.nodes];
    let mut k = 0;
    while let Some(&here) = order.get(k) {
        k += 1;
        for (r, run) in net.runs.iter().enumerate() {
            let [a, b] = run.ends;
            if used[r] || (a != here && b != here) {
                continue;
            }
            used[r] = true;
            let there = if a == here { b } else { a };
            if known[there] {
                return Err(NotFlat::Loop);
            }
            known[there] = true;
            before[there] = Some(here);
            behind[here].push((there, run.length));
            order.push(there);
        }
    }
    if known.contains(&false) {
        return Err(NotFlat::Parted);
    }
    let mut leaves = vec![0usize; net.nodes];
    for &n in order.iter().rev() {
        leaves[n] = leaves[n].max(1);
        if let Some(b) = before[n] {
            leaves[b] += leaves[n];
        }
    }
    let mut places = vec![[0.0; 2]; net.nodes];
    let mut wedge = vec![[0.0, TAU]; net.nodes];
    for &n in &order {
        let [mut from, to] = wedge[n];
        let whole = to - from;
        let ends: usize = behind[n].iter().map(|(c, _)| leaves[*c]).sum();
        for &(child, length) in &behind[n] {
            let own = whole * leaves[child] as f64 / ends as f64;
            let middle = from + 0.5 * own;
            let half = 0.5 * own.min(WIDEST);
            wedge[child] = [middle - half, middle + half];
            let (sin, cos) = middle.sin_cos();
            places[child] = [places[n][0] + length * cos, places[n][1] + length * sin];
            from += own;
        }
    }
    // The first run along x.
    if let Some(&(child, length)) = behind[root].first().filter(|(_, l)| *l > 0.0) {
        let [c, s] = places[child].map(|v| v / length);
        for p in &mut places {
            *p = [c * p[0] + s * p[1], c * p[1] - s * p[0]];
        }
    }
    Ok(places)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{net::tests::tree, Run};

    fn crosses(p: [[f64; 2]; 4]) -> bool {
        let side = |a: [f64; 2], b: [f64; 2], c: [f64; 2]| {
            (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
        };
        let [a, b, c, d] = p;
        side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0
    }

    /// Trees of a simple row of random numbers: lengths true, no crossing.
    #[test]
    fn trees_lie_flat_with_true_lengths() {
        let mut seed = 4u64;
        let mut random = |below: usize| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 33) as usize % below
        };
        for _ in 0..200 {
            let nodes = 5 + random(36);
            let runs: Vec<Run> = (1..nodes)
                .map(|n| Run {
                    ends: [random(n), n],
                    length: 10.0 + random(290) as f64,
                    not: Vec::new(),
                })
                .collect();
            let net = Net { nodes, runs };
            let at = lay(&net, 0).unwrap();
            let ends = |r: &Run| r.ends.map(|n| at[n]);
            for (i, one) in net.runs.iter().enumerate() {
                let [a, b] = ends(one);
                let length = (a[0] - b[0]).hypot(a[1] - b[1]);
                assert!((length - one.length).abs() < 1e-9 * one.length);
                for other in &net.runs[..i] {
                    if one.ends.iter().any(|n| other.ends.contains(n)) {
                        continue;
                    }
                    let [c, d] = ends(other);
                    assert!(!crosses([a, b, c, d]), "{one:?} {other:?}");
                }
            }
        }
    }

    #[test]
    fn loops_and_loose_runs_are_told() {
        let mut net = tree();
        let at = lay(&net, 0).unwrap();
        assert!((at[4][0] - 300.0).abs() < 1e-9 && at[4][1].abs() < 1e-9);
        net.nodes += 1;
        assert_eq!(lay(&net, 0), Err(NotFlat::Parted));
        net.nodes -= 1;
        net.runs.push(Run {
            ends: [2, 3],
            ..Run::default()
        });
        assert_eq!(lay(&net, 0), Err(NotFlat::Loop));
    }
}
