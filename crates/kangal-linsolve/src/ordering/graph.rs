// SPDX-License-Identifier: AGPL-3.0-or-later
//! The graph of a symmetric matrix. Unknowns with the same couplings (those
//! of one node) are one vertex, which makes it nine times smaller for solids.
//! Design: `docs/design/simulation-core.md`.

use crate::Csr;
use std::collections::BTreeMap;

const NONE: u32 = u32::MAX;

/// Vertices with weights, joined by edges with weights. Every edge is there
/// from both ends; no vertex is joined to itself.
pub(super) struct Graph {
    ptr: Vec<usize>,
    edges: Vec<(u32, u32)>,
    pub weight: Vec<u32>,
}

/// The unknowns of each vertex.
pub(super) struct Groups {
    ptr: Vec<usize>,
    members: Vec<u32>,
}

impl Groups {
    pub fn members(&self, vertex: usize) -> &[u32] {
        &self.members[self.ptr[vertex]..self.ptr[vertex + 1]]
    }
}

/// The number of each vertex of the whole in the part at work.
pub(super) struct Local(Vec<u32>);

impl Local {
    pub fn new(size: usize) -> Local {
        Local(vec![NONE; size])
    }
}

impl Graph {
    /// The graph of the symmetric matrix whose lower triangle is that of `a`,
    /// and which unknowns stand behind each vertex.
    pub fn of(a: &Csr) -> (Graph, Groups) {
        let (ptr, columns) = both_triangles(a);
        let row = |r: usize| &columns[ptr[r]..ptr[r + 1]];
        // Rows with the same sum may be the same; compare those only.
        let mut first_with: BTreeMap<(usize, u64), Vec<u32>> = BTreeMap::new();
        let mut vertex = vec![0u32; a.nrows];
        let mut members: Vec<Vec<u32>> = Vec::new();
        for r in 0..a.nrows {
            let sum = row(r).iter().fold(0u64, |s, &c| {
                s.wrapping_add(
                    (u64::from(c) + 1)
                        .wrapping_mul(0x9e37_79b9_7f4a_7c15)
                        .rotate_left(29),
                )
            });
            let same = first_with.entry((row(r).len(), sum)).or_default();
            let like = same
                .iter()
                .find(|&&g| row(members[g as usize][0] as usize) == row(r));
            vertex[r] = match like {
                Some(&g) => g,
                None => {
                    let g = members.len() as u32;
                    same.push(g);
                    members.push(Vec::new());
                    g
                }
            };
            members[vertex[r] as usize].push(r as u32);
        }
        let mut out = Graph {
            ptr: vec![0],
            edges: Vec::new(),
            weight: members.iter().map(|m| m.len() as u32).collect(),
        };
        let mut seen = vec![NONE; members.len()];
        for (v, own) in members.iter().enumerate() {
            seen[v] = v as u32;
            for &c in row(own[0] as usize) {
                let u = vertex[c as usize];
                if seen[u as usize] != v as u32 {
                    seen[u as usize] = v as u32;
                    out.edges.push((u, 1));
                }
            }
            out.ptr.push(out.edges.len());
        }
        let mut groups = Groups {
            ptr: vec![0],
            members: Vec::with_capacity(a.nrows),
        };
        for own in members {
            groups.members.extend(own);
            groups.ptr.push(groups.members.len());
        }
        (out, groups)
    }

    pub fn size(&self) -> usize {
        self.weight.len()
    }

    /// The vertices joined to `v`, with the weights of the edges.
    pub fn neighbours(&self, v: usize) -> &[(u32, u32)] {
        &self.edges[self.ptr[v]..self.ptr[v + 1]]
    }

    pub fn total(&self) -> u64 {
        self.weight.iter().map(|w| u64::from(*w)).sum()
    }

    /// `vertices` split into connected pieces.
    pub fn pieces(&self, vertices: Vec<u32>, local: &mut Local) -> Vec<Vec<u32>> {
        const HERE: u32 = 0;
        vertices.iter().for_each(|&v| local.0[v as usize] = HERE);
        let mut out = Vec::new();
        for &start in &vertices {
            if local.0[start as usize] == NONE {
                continue;
            }
            local.0[start as usize] = NONE;
            let mut piece = vec![start];
            let mut at = 0;
            while at < piece.len() {
                for &(u, _) in self.neighbours(piece[at] as usize) {
                    if local.0[u as usize] == HERE {
                        local.0[u as usize] = NONE;
                        piece.push(u);
                    }
                }
                at += 1;
            }
            piece.sort_unstable();
            out.push(piece);
        }
        out
    }

    /// The graph of some of the vertices, numbered as in `vertices`.
    pub fn part(&self, vertices: &[u32], local: &mut Local) -> Graph {
        for (i, &v) in vertices.iter().enumerate() {
            local.0[v as usize] = i as u32;
        }
        let mut out = Graph {
            ptr: vec![0],
            edges: Vec::new(),
            weight: vertices.iter().map(|&v| self.weight[v as usize]).collect(),
        };
        for &v in vertices {
            let own = self.neighbours(v as usize).iter();
            let inside = own.map(|&(u, w)| (local.0[u as usize], w));
            out.edges.extend(inside.filter(|e| e.0 != NONE));
            out.ptr.push(out.edges.len());
        }
        vertices.iter().for_each(|&v| local.0[v as usize] = NONE);
        out
    }

    /// The graph with the vertices of one number in `coarse` (up to `count`)
    /// drawn together.
    pub fn drawn_together(&self, coarse: &[u32], count: usize) -> Graph {
        let mut members: Vec<Vec<u32>> = vec![Vec::new(); count];
        for (v, &c) in coarse.iter().enumerate() {
            members[c as usize].push(v as u32);
        }
        let mut out = Graph {
            ptr: vec![0],
            edges: Vec::with_capacity(self.edges.len() / 2),
            weight: Vec::with_capacity(count),
        };
        // Where the edge to a vertex lies in the row at work.
        let mut place = vec![usize::MAX; count];
        for (c, own) in members.iter().enumerate() {
            let first = out.edges.len();
            for &v in own {
                for &(u, w) in self.neighbours(v as usize) {
                    let to = coarse[u as usize] as usize;
                    if to == c {
                        continue;
                    }
                    if place[to] == usize::MAX {
                        place[to] = out.edges.len();
                        out.edges.push((to as u32, 0));
                    }
                    out.edges[place[to]].1 += w;
                }
            }
            for e in &out.edges[first..] {
                place[e.0 as usize] = usize::MAX;
            }
            out.ptr.push(out.edges.len());
            out.weight
                .push(own.iter().map(|&v| self.weight[v as usize]).sum());
        }
        out
    }
}

/// The columns of each row of the symmetric matrix with the lower triangle of
/// `a` and a whole diagonal, in order.
fn both_triangles(a: &Csr) -> (Vec<usize>, Vec<u32>) {
    let below = |r: usize| {
        let own = a.indices[a.indptr[r]..a.indptr[r + 1]].iter();
        own.map(|c| *c as usize).filter(move |c| *c < r)
    };
    let mut ptr = vec![0usize; a.nrows + 1];
    for r in 0..a.nrows {
        ptr[r + 1] += 1;
        for c in below(r) {
            ptr[r + 1] += 1;
            ptr[c + 1] += 1;
        }
    }
    for r in 0..a.nrows {
        ptr[r + 1] += ptr[r];
    }
    let mut at = ptr.clone();
    let mut columns = vec![0u32; ptr[a.nrows]];
    let mut put = |r: usize, c: usize| {
        columns[at[r]] = c as u32;
        at[r] += 1;
    };
    // A row has all from below when the rows after it begin to add theirs.
    for r in 0..a.nrows {
        for c in below(r) {
            put(r, c);
            put(c, r);
        }
        put(r, r);
    }
    (ptr, columns)
}
