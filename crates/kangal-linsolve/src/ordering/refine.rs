// SPDX-License-Identifier: AGPL-3.0-or-later
//! Makes the set of vertices between two halves lighter (Fiduccia and
//! Mattheyses 1982, for vertices): one of them goes over to a half and its
//! neighbours in the other half take its place, always the best next one,
//! also when that makes it worse for a while; the best state is kept.
//! Design: `docs/design/simulation-core.md`.

use super::bisect::BETWEEN;
use super::graph::Graph;
use std::collections::BinaryHeap;

/// The heavier half may have this part of the weight of both, in percent.
const HEAVY: u64 = 60;
/// Moves without a better state before a pass ends.
const PATIENCE: usize = 150;
const PASSES: usize = 6;

/// The part of each vertex, and the weights of the parts.
pub(super) struct Split {
    pub side: Vec<u8>,
    pub weight: [u64; 3],
}

impl Split {
    pub fn new(graph: &Graph, side: Vec<u8>) -> Split {
        let mut weight = [0; 3];
        for (s, w) in side.iter().zip(&graph.weight) {
            weight[*s as usize] += u64::from(*w);
        }
        Split { side, weight }
    }

    /// Halves of unlike weight first, then what lies between, then how
    /// unlike they are.
    pub fn cost(&self) -> (u64, u64, u64) {
        let [a, b, between] = self.weight;
        let heavy = a.max(b);
        let over = (100 * heavy).saturating_sub(HEAVY * (a + b));
        (over, between, heavy)
    }

    fn set(&mut self, graph: &Graph, v: usize, to: u8) {
        let w = u64::from(graph.weight[v]);
        self.weight[self.side[v] as usize] -= w;
        self.weight[to as usize] += w;
        self.side[v] = to;
    }

    /// How much lighter the set between becomes when `v` leaves it for `to`.
    fn gain(&self, graph: &Graph, v: usize, to: u8) -> i64 {
        let other = 1 - to;
        let follow = graph.neighbours(v).iter();
        let follow = follow.filter(|e| self.side[e.0 as usize] == other);
        let more: i64 = follow.map(|e| i64::from(graph.weight[e.0 as usize])).sum();
        i64::from(graph.weight[v]) - more
    }
}

/// A move that may be out of date: its gain, the vertex, where it goes.
type Move = (i64, u32, u8);

pub(super) fn refine(graph: &Graph, split: &mut Split) {
    for _ in 0..PASSES {
        if !pass(graph, split) {
            break;
        }
    }
}

/// One run through the moves; `false` when it found nothing better.
fn pass(graph: &Graph, split: &mut Split) -> bool {
    let mut heap: BinaryHeap<Move> = BinaryHeap::new();
    let offer = |heap: &mut BinaryHeap<Move>, split: &Split, v: usize| {
        for to in [0, 1] {
            heap.push((split.gain(graph, v, to), v as u32, to));
        }
    };
    for v in 0..graph.size() {
        if split.side[v] == BETWEEN {
            offer(&mut heap, split, v);
        }
    }
    let mut moved = vec![false; graph.size()];
    // What was changed since the best state: vertex and part before.
    let mut undo: Vec<(u32, u8)> = Vec::new();
    let mut best = split.cost();
    let (mut better, mut waited) = (false, 0);
    while let Some((gain, v, to)) = heap.pop() {
        let at = v as usize;
        if split.side[at] != BETWEEN || moved[at] {
            continue;
        }
        let now = split.gain(graph, at, to);
        if now != gain {
            // Lighter ones were offered anew when they became so.
            if now < gain {
                heap.push((now, v, to));
            }
            continue;
        }
        // A half that is heavy already grows no more.
        let after = split.weight[to as usize] + u64::from(graph.weight[at]);
        let both = split.weight[0] + split.weight[1];
        if 100 * after > HEAVY * both && split.weight[to as usize] > split.weight[1 - to as usize] {
            continue;
        }
        moved[at] = true;
        undo.push((v, BETWEEN));
        split.set(graph, at, to);
        let mut changed = Vec::new();
        for &(u, _) in graph.neighbours(at) {
            if split.side[u as usize] == 1 - to {
                undo.push((u, 1 - to));
                split.set(graph, u as usize, BETWEEN);
                changed.push(u);
            }
        }
        for &u in &changed {
            offer(&mut heap, split, u as usize);
            for &(x, _) in graph.neighbours(u as usize) {
                let x = x as usize;
                if split.side[x] == BETWEEN && !moved[x] {
                    heap.push((split.gain(graph, x, to), x as u32, to));
                }
            }
        }
        let cost = split.cost();
        if cost < best {
            (best, better, waited) = (cost, true, 0);
            undo.clear();
        } else {
            waited += 1;
            if waited > PATIENCE {
                break;
            }
        }
    }
    for (v, before) in undo.into_iter().rev() {
        split.set(graph, v as usize, before);
    }
    better
}
