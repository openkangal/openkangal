// SPDX-License-Identifier: AGPL-3.0-or-later
//! The order in which a factorisation eliminates the unknowns. Large
//! matrices are taken apart by nested dissection (George 1973): a small set
//! of unknowns whose removal leaves two parts of like size comes last, and
//! the parts are treated the same way. On meshes of solids this leaves a
//! smaller factor than minimum degree, and one with parts that do not depend
//! on each other. Design: `docs/design/simulation-core.md`.
//!
//! * `graph.rs`: the unknowns that go together, and what couples them.
//! * `bisect.rs`: the small set between two halves, on ever coarser graphs.
//! * `refine.rs`: makes that set smaller, step by step.
//! * `tree.rs`: what depends on what in the elimination.

mod bisect;
mod graph;
mod refine;
mod tree;

use crate::Csr;
use bisect::{bisect, FIRST, SECOND};
use faer::dyn_stack::{MemBuffer, MemStack};
use faer::sparse::linalg::amd;
use faer::sparse::SymbolicSparseColMatRef;
use graph::{Graph, Groups, Local};

/// Parts with fewer groups are ordered by minimum degree.
const SMALL: usize = 120;

/// The unknowns of the symmetric matrix `a` in the order of elimination.
/// `None` when it cannot be had for want of memory.
pub(crate) fn order(a: &Csr) -> Option<Vec<usize>> {
    let (graph, groups) = Graph::of(a);
    let mut local = Local::new(graph.size());
    let mut order: Vec<u32> = Vec::with_capacity(graph.size());
    let all = (0..graph.size() as u32).collect();
    dissect(&graph, all, &mut local, &mut order)?;
    Some(unknowns(&graph, &groups, &order))
}

/// The unknowns of the vertices in `order`, or in one that is as good and
/// has everything below a vertex of the elimination tree next to it.
fn unknowns(graph: &Graph, groups: &Groups, order: &[u32]) -> Vec<usize> {
    let members = |g: &u32| groups.members(*g as usize).iter().map(|&i| i as usize);
    let order = tree::children_first(graph, order);
    order.iter().flat_map(members).collect()
}

/// Appends the vertices of `part`, those between its halves last.
fn dissect(whole: &Graph, part: Vec<u32>, local: &mut Local, out: &mut Vec<u32>) -> Option<()> {
    for piece in whole.pieces(part, local) {
        if piece.len() <= SMALL {
            by_degree(&whole.part(&piece, local), &piece, out)?;
            continue;
        }
        let own = whole.part(&piece, local);
        let Some(side) = bisect(&own) else {
            by_degree(&own, &piece, out)?;
            continue;
        };
        drop(own);
        let of = |s: u8| {
            let on = piece.iter().zip(&side).filter(move |v| *v.1 == s);
            on.map(|v| *v.0).collect::<Vec<u32>>()
        };
        dissect(whole, of(FIRST), local, out)?;
        dissect(whole, of(SECOND), local, out)?;
        out.extend(of(bisect::BETWEEN));
    }
    Some(())
}

/// Appends the vertices `names` of `graph` by approximate minimum degree.
fn by_degree(graph: &Graph, names: &[u32], out: &mut Vec<u32>) -> Option<()> {
    let n = graph.size();
    let (mut ptr, mut rows) = (vec![0usize], Vec::new());
    for v in 0..n {
        let before = graph.neighbours(v).iter().map(|&(u, _)| u as usize);
        rows.extend(before.filter(|u| *u < v));
        rows.push(v);
        ptr.push(rows.len());
    }
    let upper = SymbolicSparseColMatRef::new_checked(n, n, &ptr, None, &rows);
    let mut buffer = MemBuffer::try_new(amd::order_scratch::<usize>(n, rows.len())).ok()?;
    let (mut order, mut inverse) = (vec![0usize; n], vec![0usize; n]);
    amd::order(
        &mut order,
        &mut inverse,
        upper,
        Default::default(),
        MemStack::new(&mut buffer),
    )
    .ok()?;
    out.extend(order.iter().map(|&v| names[v]));
    Some(())
}

#[cfg(test)]
#[path = "ordering_tests.rs"]
pub(crate) mod tests;
