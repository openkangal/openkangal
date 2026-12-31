// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a gate asks the least pressure (docs/design/moulding.md, "The best
//! gate"): the way to the farthest place, counted by what the walls resist,
//! for many places; the best of them are then filled.

use crate::cavity::Cavity;
use crate::fill::{fill, Process};
use crate::melt::{Melt, Shear};
use crate::walls::each;
use crate::MouldError;
use std::cmp::Ordering;
use std::collections::BinaryHeap;

/// So many places are looked at.
const LOOKED_AT: usize = 80;

/// A place that was filled from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ranked {
    pub node: u32,
    /// The highest at the gate, MPa.
    pub pressure: f64,
    /// N.
    pub force: f64,
    /// 0 to 1.
    pub full: f64,
}

/// What a search came to.
#[derive(Clone, Debug)]
pub struct GatePlaces {
    /// How hard the farthest place is to reach from each node, over the best
    /// one: 1 and more.
    pub reach: Vec<f64>,
    /// Those that were filled from, the best first.
    pub ranked: Vec<Ranked>,
}

#[derive(PartialEq)]
struct Next(f64, u32);

impl Eq for Next {}

impl PartialOrd for Next {
    fn partial_cmp(&self, other: &Next) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Next {
    /// The nearest first.
    fn cmp(&self, other: &Next) -> Ordering {
        other.0.total_cmp(&self.0).then(other.1.cmp(&self.1))
    }
}

/// How hard each node is to reach from `from`; `by` is the power of the
/// thickness that counts.
fn ways(cavity: &Cavity, from: u32, by: f64) -> Vec<f64> {
    let mut out = vec![f64::INFINITY; cavity.nodes()];
    out[from as usize] = 0.0;
    let mut open = BinaryHeap::from([Next(0.0, from)]);
    while let Some(Next(d, n)) = open.pop() {
        let n = n as usize;
        if d > out[n] {
            continue;
        }
        for m in cavity.beside(n) {
            let there = *m as usize;
            let thick = 0.5 * (cavity.node_walls[n].thick + cavity.node_walls[there].thick);
            let own = d + cavity.at[n].distance(cavity.at[there]) / thick.powf(by);
            if own < out[there] {
                out[there] = own;
                open.push(Next(own, *m));
            }
        }
    }
    out
}

/// Looks for the place among `allowed` (nodes; empty: the whole skin) from
/// which the part fills with the least pressure. The best `tried` are
/// filled, with a gate of `reach` mm round the place.
#[allow(clippy::too_many_arguments)]
pub fn gate_places(
    cavity: &Cavity,
    melt: &Melt,
    process: &Process,
    allowed: &[u32],
    reach: f64,
    tried: usize,
    told: &mut dyn FnMut(f64),
    stopped: &dyn Fn() -> bool,
) -> Result<GatePlaces, MouldError> {
    let mut allowed: Vec<u32> = match allowed.is_empty() {
        true => cavity.skin.iter().flatten().copied().collect(),
        false => allowed.to_vec(),
    };
    allowed.sort_unstable();
    allowed.dedup();
    allowed.retain(|n| cavity.room.get(*n as usize).is_some_and(|r| *r > 0.0));
    let first = *allowed.first().ok_or(MouldError::NoGate)?;
    // Between two walls the slope goes with the speed to the exponent over
    // the thickness to one more.
    let by = match melt.shear {
        Shear::Power { exponent, .. } | Shear::Cross { exponent, .. } => 1.0 + exponent,
    };
    // Each next place is the one farthest from all before.
    let mut looked = vec![first];
    let mut found = vec![ways(cavity, first, by)];
    let mut near = found[0].clone();
    while looked.len() < LOOKED_AT.min(allowed.len()) {
        if stopped() {
            return Err(MouldError::Stopped);
        }
        let far = |n: &u32| match near[*n as usize] {
            d if d.is_finite() => d,
            // Another body, that no way leads to.
            _ => 0.0,
        };
        let next = allowed.iter().max_by(|a, b| far(a).total_cmp(&far(b)));
        let next = *next.ok_or(MouldError::NoGate)?;
        if far(&next) == 0.0 {
            break;
        }
        let own = ways(cavity, next, by);
        near.iter_mut().zip(&own).for_each(|(a, b)| *a = a.min(*b));
        looked.push(next);
        found.push(own);
        told(0.3 * looked.len() as f64 / LOOKED_AT as f64);
    }
    let most = |w: &Vec<f64>| kangal_field::largest(w.iter().copied().filter(|d| d.is_finite()));
    let farthest: Vec<f64> = found.iter().map(most).collect();
    // From any other node it is no farther than by way of a place looked at,
    // and no nearer than the difference.
    let between = |n: usize| {
        let own = farthest.iter().zip(&found).map(|(f, w)| (f, w[n]));
        let own = own.filter(|(_, d)| d.is_finite());
        let (lo, hi) = own.fold((0.0f64, f64::INFINITY), |(lo, hi), (f, d)| {
            (lo.max(f - d).max(d), hi.min(f + d))
        });
        if hi.is_finite() {
            0.5 * (lo + hi)
        } else {
            f64::INFINITY
        }
    };
    let mut reached = each(cavity.nodes(), between);
    let best = farthest.iter().copied().fold(f64::INFINITY, f64::min);
    reached.iter_mut().for_each(|r| *r = (*r / best).max(1.0));
    // The best ones that do not lie beside each other.
    let mut order: Vec<usize> = (0..looked.len()).collect();
    order.sort_by(|a, b| farthest[*a].total_cmp(&farthest[*b]).then(a.cmp(b)));
    let mut taken: Vec<usize> = Vec::new();
    for i in order {
        let apart = |j: &usize| found[*j][looked[i] as usize] > 0.1 * farthest[i];
        if taken.len() < tried.max(1) && taken.iter().all(apart) {
            taken.push(i);
        }
    }
    let mut ranked = Vec::new();
    for (k, i) in taken.iter().enumerate() {
        let node = looked[*i];
        let gate = cavity.nodes_near(cavity.at[node as usize], reach);
        let count = taken.len() as f64;
        let mut own = |done: f64| told(0.3 + 0.7 * (k as f64 + done) / count);
        let f = fill(cavity, melt, process, &gate, &mut own, stopped)?;
        ranked.push(Ranked {
            node,
            pressure: f.most_pressure(),
            force: f.most_force(),
            full: f.full,
        });
    }
    ranked.sort_by(|a, b| {
        let full = |r: &Ranked| (r.full * 1000.0).round();
        full(b)
            .total_cmp(&full(a))
            .then(a.pressure.total_cmp(&b.pressure))
    });
    Ok(GatePlaces {
        reach: reached,
        ranked,
    })
}
