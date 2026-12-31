// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the order of elimination.

use super::*;
use crate::{Analysis, Coo};

/// Blocks of three unknowns on a grid, each coupled with those around it;
/// `split`: nothing couples the two halves along the first direction.
pub(crate) fn solid(n: [usize; 3], split: bool) -> Csr {
    let count = n[0] * n[1] * n[2];
    let at = |v: usize| [v / (n[1] * n[2]), v / n[2] % n[1], v % n[2]];
    let mut out = Coo::new(3 * count, 3 * count);
    for v in 0..count {
        for u in 0..count {
            let (p, q) = (at(v), at(u));
            let near = (0..3).all(|k| p[k].abs_diff(q[k]) <= 1);
            let apart = split && (p[0] < n[0] / 2) != (q[0] < n[0] / 2);
            if near && !apart {
                for (i, j) in (0..9).map(|k| (k / 3, k % 3)) {
                    let own = if v == u && i == j { 90.0 } else { 0.0 };
                    out.push(3 * v + i, 3 * u + j, own - 1.0 + 0.1 * (i + j) as f64);
                }
            }
        }
    }
    out.to_csr()
}

#[test]
fn every_unknown_has_one_place() {
    for (n, split) in [([1, 1, 1], false), ([9, 8, 7], false), ([10, 7, 7], true)] {
        let a = solid(n, split);
        let mut order = order(&a).unwrap();
        order.sort_unstable();
        assert!(order.iter().enumerate().all(|(i, o)| i == *o));
        assert_eq!(order.len(), a.nrows);
    }
}

/// The unknowns of a node are one vertex, and a lower triangle is enough.
#[test]
fn unknowns_of_a_node_go_together() {
    let a = solid([4, 3, 3], false);
    let mut half = Coo::new(a.nrows, a.ncols);
    for r in 0..a.nrows {
        for k in a.indptr[r]..a.indptr[r + 1] {
            if a.indices[k] as usize <= r {
                half.push(r, a.indices[k] as usize, a.vals[k]);
            }
        }
    }
    for a in [a, half.to_csr()] {
        let (graph, groups) = Graph::of(&a);
        assert_eq!(graph.size(), 36);
        assert_eq!(groups.members(1), [3, 4, 5]);
        assert_eq!(graph.weight, [3; 36]);
        assert_eq!(graph.neighbours(0).len(), 7);
    }
}

/// What lies between two halves is about one layer of the grid, and nothing
/// joins the halves.
#[test]
fn the_halves_are_apart_and_alike() {
    let n = [16, 9, 9];
    let (graph, _) = Graph::of(&solid(n, false));
    let side = bisect(&graph).unwrap();
    let count = |s: u8| side.iter().filter(|x| **x == s).count();
    let [a, b, between] = [FIRST, SECOND, bisect::BETWEEN].map(count);
    assert!(between <= 90, "{between} between {a} and {b}");
    assert!(a.min(b) * 10 >= 6 * a.max(b), "{a} and {b}");
    for v in 0..graph.size() {
        for &(u, _) in graph.neighbours(v) {
            assert!(side[v] + side[u as usize] != 1 || side[v] == side[u as usize]);
        }
    }
}

/// The factor of a solid is smaller than by minimum degree alone.
#[test]
fn a_solid_has_a_small_factor() {
    let a = solid([13, 13, 13], false);
    let (graph, groups) = Graph::of(&a);
    let names: Vec<u32> = (0..graph.size() as u32).collect();
    let mut by_degree_alone = Vec::new();
    by_degree(&graph, &names, &mut by_degree_alone).unwrap();
    let by_degree_alone = unknowns(&graph, &groups, &by_degree_alone);
    let of = |order| Analysis::with_order(&a, None, order).unwrap().bytes();
    let (small, large) = (of(order(&a).unwrap()), of(by_degree_alone));
    println!("on {small} against {large} bytes");
    assert!(small < large, "{small} {large}");
}

/// Everything below a vertex of the tree stands directly before it.
#[test]
fn branches_are_ranges() {
    let (graph, _) = Graph::of(&solid([9, 8, 7], true));
    let mixed: Vec<u32> = (0..graph.size() as u32).map(|v| v * 5 % 504).collect();
    let order = tree::children_first(&graph, &mixed);
    let parent = tree::parents(&graph, &order);
    let mut first: Vec<usize> = (0..order.len()).collect();
    let mut below = vec![1; order.len()];
    for v in 0..order.len() {
        assert_eq!(below[v], v + 1 - first[v]);
        if parent[v] != usize::MAX {
            assert!(parent[v] > v);
            first[parent[v]] = first[parent[v]].min(first[v]);
            below[parent[v]] += below[v];
        }
    }
}
