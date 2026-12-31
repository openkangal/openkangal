// SPDX-License-Identifier: AGPL-3.0-or-later
//! Splits a graph into two halves of like weight and the few vertices
//! between them, multilevel (Karypis and Kumar 1998): vertices are drawn
//! together in pairs until few are left, these are split, and the split is
//! carried back and improved on each finer graph. Design:
//! `docs/design/simulation-core.md`.

use super::graph::Graph;
use super::refine::{refine, Split};

/// The parts a vertex can be in.
pub(super) const FIRST: u8 = 0;
pub(super) const SECOND: u8 = 1;
pub(super) const BETWEEN: u8 = 2;

/// Vertices of the coarsest graph.
const COARSEST: usize = 100;
/// Starting points tried on it.
const STARTS: usize = 12;

/// The part of each vertex; `None` when there are not two halves.
pub(super) fn bisect(graph: &Graph) -> Option<Vec<u8>> {
    // The graphs from the finest on, and how each goes over into the next.
    let mut coarser: Vec<(Graph, Vec<u32>)> = Vec::new();
    loop {
        let last = coarser.last().map_or(graph, |c| &c.0);
        if last.size() <= COARSEST {
            break;
        }
        let (pairs, count) = matched(last);
        // Stars cannot be paired: no use in going on.
        if count * 20 > last.size() * 19 {
            break;
        }
        let next = last.drawn_together(&pairs, count);
        coarser.push((next, pairs));
    }
    let mut split = halves(coarser.last().map_or(graph, |c| &c.0));
    while let Some((_, pairs)) = coarser.pop() {
        let finer = coarser.last().map_or(graph, |c| &c.0);
        let side = pairs.iter().map(|&c| split.side[c as usize]).collect();
        split = Split::new(finer, side);
        refine(finer, &mut split);
    }
    (split.weight[0] > 0 && split.weight[1] > 0).then_some(split.side)
}

/// Pairs each vertex with the one it is joined to most strongly.
fn matched(graph: &Graph) -> (Vec<u32>, usize) {
    const FREE: u32 = u32::MAX;
    let n = graph.size();
    let heaviest = (2 * graph.total() / COARSEST as u64).max(1);
    let mut out = vec![FREE; n];
    let mut count = 0;
    // An order without a pattern, or pairs would line up along the mesh.
    let mut order: Vec<(u32, u32)> = (0..n as u32)
        .map(|v| {
            (
                v.wrapping_mul(0x9e37_79b1)
                    .rotate_left(15)
                    .wrapping_mul(0x85eb_ca77),
                v,
            )
        })
        .collect();
    order.sort_unstable();
    for (_, v) in order {
        if out[v as usize] != FREE {
            continue;
        }
        let own = u64::from(graph.weight[v as usize]);
        let mut best: Option<(u32, u32)> = None;
        for &(u, w) in graph.neighbours(v as usize) {
            let fits = own + u64::from(graph.weight[u as usize]) <= heaviest;
            if fits && out[u as usize] == FREE && best.is_none_or(|b| w > b.1) {
                best = Some((u, w));
            }
        }
        out[v as usize] = count;
        if let Some((u, _)) = best {
            out[u as usize] = count;
        }
        count += 1;
    }
    (out, count as usize)
}

/// The best split of a small graph from several starts.
fn halves(graph: &Graph) -> Split {
    let n = graph.size();
    let starts = (0..STARTS.min(n)).map(|i| i * n / STARTS.min(n));
    let grown = starts.map(|start| {
        let mut split = Split::new(graph, grown(graph, start));
        refine(graph, &mut split);
        split
    });
    grown
        .min_by_key(|s| s.cost())
        .expect("a graph has vertices")
}

/// Half of the weight around `start`, and the vertices beside it.
fn grown(graph: &Graph, start: usize) -> Vec<u8> {
    let half = graph.total() / 2;
    let mut side = vec![SECOND; graph.size()];
    let (mut queue, mut at, mut weight) = (vec![start as u32], 0, 0u64);
    side[start] = BETWEEN;
    while at < queue.len() && weight < half {
        let v = queue[at] as usize;
        at += 1;
        side[v] = FIRST;
        weight += u64::from(graph.weight[v]);
        for &(u, _) in graph.neighbours(v) {
            if side[u as usize] == SECOND {
                side[u as usize] = BETWEEN;
                queue.push(u);
            }
        }
    }
    side
}
