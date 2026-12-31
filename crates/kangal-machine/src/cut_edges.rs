// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sheets lose more near the edges they were cut at
//! (docs/design/machines.md, "Losses"): the part of the loss that goes with
//! the frequency grows by `1 + c exp(-x / depth)`, `x` the way to the nearest
//! edge.

use crate::field::Field;
use crate::plane::P;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CutEdges {
    /// `c`: how much more is lost at the edge itself, as a part of the usual
    /// loss.
    pub more: f64,
    /// mm.
    pub depth: f64,
}

/// The three middles of the sides stand for a triangle.
const SIDES: [[usize; 2]; 3] = [[0, 1], [1, 2], [2, 0]];

/// The way from `p` to the line between two places, mm.
fn away(p: P, [a, b]: [P; 2]) -> f64 {
    let (along, to) = ([b[0] - a[0], b[1] - a[1]], [p[0] - a[0], p[1] - a[1]]);
    let square = along[0] * along[0] + along[1] * along[1];
    let part = match square > 0.0 {
        true => ((along[0] * to[0] + along[1] * to[1]) / square).clamp(0.0, 1.0),
        false => 0.0,
    };
    (to[0] - part * along[0]).hypot(to[1] - part * along[1])
}

/// The mean of `exp(-x / depth)` over the triangle `corners`.
fn near(corners: [P; 3], edges: &[[P; 2]], depth: f64) -> f64 {
    let at = |[i, j]: [usize; 2]| {
        let p = [0, 1].map(|k| 0.5 * (corners[i][k] + corners[j][k]));
        let nearest = edges.iter().map(|e| away(p, *e)).reduce(f64::min);
        nearest.map_or(0.0, |x| (-x / depth).exp())
    };
    SIDES.map(at).iter().sum::<f64>() / 3.0
}

/// The mean of `exp(-x / depth)` over each triangle of iron, 0 elsewhere. The
/// edges are the outlines of the bodies of iron; where the drawing goes on in
/// the next pole nothing is cut.
pub(crate) fn nearness(field: &Field, is_iron: impl Fn(usize) -> bool, depth: f64) -> Vec<f64> {
    let mut out = Vec::new();
    for half in &field.halves {
        let first = out.len();
        let mesh = &half.mesh.mesh;
        let place = |v: u32| mesh.nodes[v as usize];
        let mut next_pole = vec![false; mesh.nodes.len()];
        for n in half.mesh.pairs.iter().flatten().chain(&half.mesh.tip) {
            next_pole[*n as usize] = true;
        }
        // The sides that belong to one triangle of a body only, by body.
        let mut sides: BTreeMap<(u32, u32, u32), u32> = BTreeMap::new();
        for (t, nodes) in mesh.triangles.iter().enumerate() {
            let Some(region) = field.region_of(first + t).filter(|_| is_iron(first + t)) else {
                continue;
            };
            for [i, j] in SIDES {
                let (a, b) = (nodes[i].min(nodes[j]), nodes[i].max(nodes[j]));
                *sides.entry((region, a, b)).or_default() += 1;
            }
        }
        let is_cut = |((_, a, b), count): &(&(u32, u32, u32), &u32)| {
            **count == 1 && !(next_pole[*a as usize] && next_pole[*b as usize])
        };
        let mut edges: BTreeMap<u32, Vec<[P; 2]>> = BTreeMap::new();
        for ((region, a, b), _) in sides.iter().filter(is_cut) {
            edges
                .entry(*region)
                .or_default()
                .push([place(*a), place(*b)]);
        }
        for (t, nodes) in mesh.triangles.iter().enumerate() {
            let own = field.region_of(first + t).filter(|_| is_iron(first + t));
            let own = own.and_then(|r| edges.get(&r));
            let corners = [0, 1, 2].map(|k| place(nodes[k]));
            out.push(own.map_or(0.0, |e| near(corners, e, depth)));
        }
    }
    out
}

/// The mean over a strip cut on both sides, `wide` mm: `2 d / b (1 - exp(-b /
/// 2 d))`. What strips of several widths tell gives `c` and the depth.
pub fn over_strip(wide: f64, depth: f64) -> f64 {
    let half = 0.5 * wide / depth;
    match half > 0.0 {
        true => -(-half).exp_m1() / half,
        false => 1.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// mm, of strips cut by laser.
    const DEPTH: f64 = 1.0 / 0.267;

    #[test]
    fn narrow_strips_lose_more() {
        let known = [
            (30.0, 0.245_138, 1.196),
            (15.0, 0.431_961, 1.346),
            (10.0, 0.551_941, 1.442),
            (5.0, 0.729_604, 1.584),
            (3.0, 0.824_008, 1.659),
        ];
        for (wide, mean, times) in known {
            let own = over_strip(wide, DEPTH);
            assert!((own - mean).abs() < 1e-6, "{wide}: {own}");
            assert!((1.0 + 0.8 * own - times).abs() < 1e-3);
        }
        assert_eq!(over_strip(0.0, DEPTH), 1.0);
    }

    /// Triangles over the width of a strip have the same mean.
    #[test]
    fn triangles_have_the_mean_of_the_strip() {
        let (wide, cells) = (5.0, 10);
        let step = wide / f64::from(cells);
        let edges = [[[-50.0, 0.0], [50.0, 0.0]], [[-50.0, wide], [50.0, wide]]];
        let mut sum = 0.0;
        for i in 0..cells {
            let (low, high) = (step * f64::from(i), step * f64::from(i + 1));
            sum += near([[0.0, low], [step, low], [step, high]], &edges, DEPTH);
            sum += near([[0.0, low], [step, high], [0.0, high]], &edges, DEPTH);
        }
        let mean = sum / f64::from(2 * cells);
        assert!(
            (mean / over_strip(wide, DEPTH) - 1.0).abs() < 1e-3,
            "{mean}"
        );
    }
}
