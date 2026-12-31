// SPDX-License-Identifier: AGPL-3.0-or-later
//! The elimination tree of an order (Liu 1990): the parent of a vertex is the
//! first one after it that its elimination changes. Design:
//! `docs/design/simulation-core.md`.

use super::graph::Graph;

const NONE: usize = usize::MAX;

/// `order` with the vertices below each vertex of the tree directly before
/// it. The factor stays as large, but its equal columns come together and
/// the branches of the tree are ranges.
pub(super) fn children_first(graph: &Graph, order: &[u32]) -> Vec<u32> {
    let parent = parents(graph, order);
    // The children of each vertex, the last one first.
    let (mut child, mut sibling) = (vec![NONE; order.len()], vec![NONE; order.len()]);
    let mut open: Vec<usize> = Vec::new();
    for (v, &p) in parent.iter().enumerate() {
        if p == NONE {
            open.push(v);
        } else {
            sibling[v] = child[p];
            child[p] = v;
        }
    }
    // From the last root down, each vertex before its children: the wanted
    // order backwards.
    let mut out = Vec::with_capacity(order.len());
    while let Some(v) = open.pop() {
        out.push(order[v]);
        let first = open.len();
        let mut c = child[v];
        while c != NONE {
            open.push(c);
            c = sibling[c];
        }
        open[first..].reverse();
    }
    out.reverse();
    out
}

/// The parent of each vertex, all by their place in `order`.
pub(super) fn parents(graph: &Graph, order: &[u32]) -> Vec<usize> {
    let mut place = vec![0; order.len()];
    (order.iter().enumerate()).for_each(|(i, &v)| place[v as usize] = i);
    let mut parent = vec![NONE; order.len()];
    // Shortcuts towards the root of what is joined so far.
    let mut above = vec![NONE; order.len()];
    for (i, &v) in order.iter().enumerate() {
        for &(u, _) in graph.neighbours(v as usize) {
            let mut at = place[u as usize];
            while at < i {
                let next = std::mem::replace(&mut above[at], i);
                if next == NONE {
                    parent[at] = i;
                    break;
                }
                at = next;
            }
        }
    }
    parent
}
