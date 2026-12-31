// SPDX-License-Identifier: AGPL-3.0-or-later
//! A value read at a point of the part, between the nodes of the triangle it
//! lies on.

use super::scene::Moving;
use crate::analysis_fields::{Skin, Step};
use glam::DVec3;

/// A point of the skin a value is read at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Probe {
    nodes: [u32; 3],
    weights: [f64; 3],
}

impl Probe {
    /// The point of the skin nearest to `p`.
    pub(crate) fn nearest(skin: &Skin, p: DVec3) -> Option<Probe> {
        let mut best: Option<(f64, Probe)> = None;
        for t in &skin.triangles {
            let weights = nearest_weights(t.map(|n| skin.nodes[n as usize]), p);
            let probe = Probe { nodes: *t, weights };
            let far = probe.mix(|n| skin.nodes[n]).distance_squared(p);
            if best.is_none_or(|b| far < b.0) {
                best = Some((far, probe));
            }
        }
        best.map(|b| b.1)
    }

    fn mix(&self, at: impl Fn(usize) -> DVec3) -> DVec3 {
        (0..3)
            .map(|i| at(self.nodes[i] as usize) * self.weights[i])
            .sum()
    }

    pub(crate) fn value(&self, on_nodes: &[f64]) -> f64 {
        let of = |i: usize| on_nodes.get(self.nodes[i] as usize).copied().unwrap_or(0.0);
        (0..3).map(|i| of(i) * self.weights[i]).sum()
    }

    /// Where it is on the part as designed, and how it moves in `step`.
    pub(crate) fn place(&self, skin: &Skin, step: &Step) -> Moving {
        let moved = |n: usize| step.displacement.get(n).copied().unwrap_or(DVec3::ZERO);
        Moving {
            at: self.mix(|n| skin.nodes[n]),
            by: self.mix(moved),
        }
    }
}

/// How much of each corner the point of the triangle nearest to `p` is.
fn nearest_weights([a, b, c]: [DVec3; 3], p: DVec3) -> [f64; 3] {
    let (u, v, w) = (b - a, c - a, p - a);
    let (uu, uv, vv, wu, wv) = (u.dot(u), u.dot(v), v.dot(v), w.dot(u), w.dot(v));
    let det = uu * vv - uv * uv;
    if det > 0.0 {
        let s = (wu * vv - wv * uv) / det;
        let t = (wv * uu - wu * uv) / det;
        if s >= 0.0 && t >= 0.0 && s + t <= 1.0 {
            return [1.0 - s - t, s, t];
        }
    }
    // Beside it: the nearest point of its sides.
    let on = |from: DVec3, to: DVec3| {
        let d = to - from;
        let long = d.length_squared();
        let t = if long > 0.0 {
            ((p - from).dot(d) / long).clamp(0.0, 1.0)
        } else {
            0.0
        };
        (t, (from + d * t).distance_squared(p))
    };
    let sides = [(on(a, b), 0, 1), (on(b, c), 1, 2), (on(c, a), 2, 0)];
    let best = sides.into_iter().min_by(|x, y| x.0 .1.total_cmp(&y.0 .1));
    let mut out = [0.0; 3];
    if let Some(((t, _), from, to)) = best {
        (out[from], out[to]) = (1.0 - t, t);
    }
    out
}
