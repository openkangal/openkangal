// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which unknowns are given: those on sides the field runs along, and the
//! edges of a tree through all nodes, along which the potential may be
//! anything without a change of the field (R. Albanese and G. Rubinacci, IEE
//! Proc. A 135 (1988) 457). In metal an alternating potential is the electric
//! field itself: there nothing is free to choose, and gradients count.

use crate::far::column;
use crate::{ElectroMesh, Outside, RoundEdge, WallEdge, ROUND};
use kangal_field::edge::EdgeSpace;
use kangal_field::TET_EDGES;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Sets of nodes that belong together.
pub(super) struct Groups(Vec<u32>);

impl Groups {
    pub fn new(count: usize) -> Groups {
        Groups((0..count as u32).collect())
    }

    pub fn of(&mut self, mut i: u32) -> u32 {
        while self.0[i as usize] != i {
            let up = self.0[self.0[i as usize] as usize];
            self.0[i as usize] = up;
            i = up;
        }
        i
    }

    /// Joins two; `false` when they were together already.
    pub fn join(&mut self, a: u32, b: u32) -> bool {
        let (a, b) = (self.of(a), self.of(b));
        self.0[a as usize] = b;
        a != b
    }
}

/// The metal an alternating field drives currents in.
#[derive(Clone, Copy, Default)]
pub(super) struct Metal<'a> {
    /// By element; empty: there is none.
    pub is: &'a [bool],
    /// Faces of one voltage each, where currents come in or leave.
    pub ends: &'a [[u32; 3]],
    /// Faces with currents along them.
    pub faces: &'a [[u32; 3]],
    /// Elements in which nothing is computed; empty: there are none.
    pub hollow: &'a [bool],
}

/// Is an unknown free? All given ones are 0.
pub(super) fn free(
    mesh: &ElectroMesh,
    space: &EdgeSpace,
    outside: &Outside,
    metal: Metal,
) -> Vec<bool> {
    let mut out = vec![true; space.size()];
    for f in &mesh.outer {
        let along = match f.side {
            ROUND => outside.round == RoundEdge::Along,
            w => outside.walls[usize::from(w)] == WallEdge::Along,
        };
        if along {
            let own = space.of_face(f.nodes).into_iter().flatten();
            own.take(space.order.on_face()).for_each(|i| out[i] = false);
        }
    }
    for f in metal.ends {
        let own = space.of_face(*f).into_iter().flatten();
        own.take(space.order.on_face()).for_each(|i| out[i] = false);
    }
    if metal.hollow.contains(&true) {
        let mut used = vec![false; space.size()];
        for (t, _) in metal.hollow.iter().enumerate().filter(|(_, h)| !**h) {
            let own = space.of_tet(t).into_iter().take(space.order.count());
            own.for_each(|i| used[i] = true);
        }
        out.iter_mut().zip(used).for_each(|(o, used)| *o &= used);
    }
    let ends = &space.edges;
    let mut inside = vec![false; ends.len()];
    for f in metal.faces {
        for (a, b) in [(0, 1), (1, 2), (0, 2)] {
            if let Some(e) = space.edge(f[a], f[b]) {
                inside[e as usize] = true;
            }
        }
    }
    for (t, _) in metal.is.iter().enumerate().filter(|(_, m)| **m) {
        for e in space.of_tet(t).into_iter().take(TET_EDGES.len()) {
            inside[e] = true;
        }
    }
    if inside.contains(&true) {
        for e in way_along(mesh, space, outside, &out) {
            out[e] = false;
        }
    }
    let mut groups = Groups::new(mesh.nodes.len());
    for (e, [a, b]) in ends.iter().enumerate() {
        if inside[e] {
            groups.join(*a, *b);
            continue;
        }
        // Beside its value an edge may have a gradient, which does nothing.
        space.of_edge(e as u32).skip(1).for_each(|i| out[i] = false);
        if !out[e] {
            groups.join(*a, *b);
        }
    }
    for (e, [a, b]) in ends.iter().enumerate() {
        if out[e] && !inside[e] && groups.join(*a, *b) {
            out[e] = false;
        }
    }
    out
}

/// Edges on the round side of a column that lead from one flat end to the
/// other; none where given ones do so already.
///
/// Metal through the whole column is no part of the tree. Then an even
/// potential along the column, with the same voltage on every conductor,
/// changes nothing, and the voltages could be anything. Held to 0 on this way
/// they count against the round side, where a current far away comes back.
fn way_along(
    mesh: &ElectroMesh,
    space: &EdgeSpace,
    outside: &Outside,
    free: &[bool],
) -> Vec<usize> {
    let Some(axis) = column(outside) else {
        return Vec::new();
    };
    let sides = [2 * axis, 2 * axis + 1];
    if sides.iter().any(|s| outside.walls[*s] != WallEdge::Along) {
        return Vec::new();
    }
    let nodes = |side: u8| -> BTreeSet<u32> {
        let own = mesh.outer.iter().filter(|f| f.side == side);
        own.flat_map(|f| f.nodes).collect()
    };
    let [low, high] = sides.map(|s| nodes(s as u8));
    let mut groups = Groups::new(mesh.nodes.len());
    for ([a, b], _) in space.edges.iter().zip(free).filter(|(_, f)| !**f) {
        groups.join(*a, *b);
    }
    let from: BTreeSet<u32> = low.iter().map(|v| groups.of(*v)).collect();
    if high.iter().any(|v| from.contains(&groups.of(*v))) {
        return Vec::new();
    }
    let round = mesh.outer.iter().filter(|f| f.side == ROUND);
    let round: BTreeSet<[u32; 2]> = round
        .flat_map(|f| [(0, 1), (1, 2), (0, 2)].map(|(i, j)| [f.nodes[i], f.nodes[j]]))
        .map(|[a, b]| [a.min(b), a.max(b)])
        .collect();
    let mut beside: BTreeMap<u32, Vec<(u32, usize)>> = BTreeMap::new();
    for (e, ends) in space.edges.iter().enumerate() {
        if round.contains(ends) {
            let [a, b] = *ends;
            beside.entry(a).or_default().push((b, e));
            beside.entry(b).or_default().push((a, e));
        }
    }
    // The shortest one, from all of the low end at once.
    let mut came: BTreeMap<u32, Option<(u32, usize)>> = low.iter().map(|v| (*v, None)).collect();
    let mut next: VecDeque<u32> = low.into_iter().collect();
    while let Some(v) = next.pop_front() {
        if high.contains(&v) {
            let mut way = Vec::new();
            let mut at = v;
            while let Some(Some((before, e))) = came.get(&at) {
                way.push(*e);
                at = *before;
            }
            return way;
        }
        for (w, e) in beside.get(&v).into_iter().flatten() {
            came.entry(*w).or_insert_with(|| {
                next.push_back(*w);
                Some((v, *e))
            });
        }
    }
    Vec::new()
}
