// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the nodes of the contacts add to the stiffness of the bodies, as a
//! sparse matrix whose structure is the same whatever touches. Design:
//! `docs/design/mesh-connections.md`, "Contact".

use super::lines::{Line, Lines, Loosened};
use kangal_linsolve::Csr;

/// `Aᵀ D A` for the lines `A` and any stiffness `D` of the nodes.
pub(super) struct Touching {
    /// The unknowns each node depends on, and their part in each of its
    /// lines, line after line.
    nodes: Vec<Own>,
    /// The nodes that depend on each unknown, one unknown after the other.
    first: Vec<usize>,
    of: Vec<u32>,
    loosened: Vec<f64>,
    areas: Vec<f64>,
}

struct Own {
    unknowns: Vec<u32>,
    parts: Vec<f64>,
}

impl Own {
    fn new<'l>(lines: impl Iterator<Item = &'l Line> + Clone) -> Own {
        let terms = lines.clone().flat_map(|l| l.terms.iter().map(|t| t.0));
        let mut unknowns: Vec<u32> = terms.collect();
        unknowns.sort_unstable();
        unknowns.dedup();
        let mut parts = Vec::new();
        for line in lines {
            let start = parts.len();
            parts.resize(start + unknowns.len(), 0.0);
            for (i, v) in &line.terms {
                let at = unknowns.binary_search(i).expect("collected above");
                parts[start + at] += v;
            }
        }
        Own { unknowns, parts }
    }

    fn line(&self, k: usize) -> &[f64] {
        let n = self.unknowns.len();
        self.parts.get(k * n..(k + 1) * n).unwrap_or_default()
    }

    /// The row of the unknown at `at` in the matrix of this node with the
    /// stiffness `k` (across; 11, 12, 22 along).
    fn row(&self, at: usize, k: [f64; 4], mut add: impl FnMut(u32, f64)) {
        let part = |l: usize| self.line(l).get(at).copied().unwrap_or(0.0);
        let (n, a, b) = (part(0), part(1), part(2));
        let by = [k[0] * n, k[1] * a + k[2] * b, k[2] * a + k[3] * b];
        let lines = self.parts.len() / self.unknowns.len().max(1);
        for (j, &column) in self.unknowns.iter().enumerate() {
            let value = (0..lines).map(|l| by[l] * self.line(l)[j]).sum();
            add(column, value);
        }
    }
}

impl Touching {
    pub fn new(nodes: &[Lines], loosened: &[Loosened], size: usize) -> Touching {
        let own = nodes
            .iter()
            .map(|l| Own::new(std::iter::once(&l.across).chain(l.along.iter().flatten())));
        let bolts = loosened.iter().map(|l| Own::new(std::iter::once(&l.line)));
        let all: Vec<Own> = own.chain(bolts).collect();
        let mut first = vec![0; size + 1];
        for i in all.iter().flat_map(|n| &n.unknowns) {
            first[*i as usize + 1] += 1;
        }
        (0..size).for_each(|i| first[i + 1] += first[i]);
        let mut free = first.clone();
        let mut of = vec![0; first[size]];
        for (n, node) in (0u32..).zip(&all) {
            for i in &node.unknowns {
                of[free[*i as usize]] = n;
                free[*i as usize] += 1;
            }
        }
        Touching {
            nodes: all,
            first,
            of,
            loosened: loosened.iter().map(|l| l.stiffness).collect(),
            areas: nodes.iter().map(|l| l.area).collect(),
        }
    }

    /// `bodies` with the stiffness `nodes` of each node, without the bolts
    /// that are `loose`.
    pub fn added_to(&self, bodies: &Csr, nodes: &[[f64; 4]], loose: bool) -> Csr {
        let of_node = |n: usize| match nodes.get(n) {
            Some(k) => k.map(|k| k * self.areas[n]),
            None if loose => [-self.loosened[n - nodes.len()], 0.0, 0.0, 0.0],
            None => [0.0; 4],
        };
        let size = bodies.nrows;
        let mut out = Csr {
            nrows: size,
            ncols: size,
            indptr: vec![0],
            indices: Vec::with_capacity(bodies.nnz()),
            vals: Vec::with_capacity(bodies.nnz()),
        };
        let mut sum = vec![0.0; size];
        let mut seen = vec![usize::MAX; size];
        let mut columns: Vec<u32> = Vec::new();
        for r in 0..size {
            let own = bodies.indptr[r]..bodies.indptr[r + 1];
            let touching = &self.of[self.first[r]..self.first[r + 1]];
            if touching.is_empty() {
                out.indices.extend_from_slice(&bodies.indices[own.clone()]);
                out.vals.extend_from_slice(&bodies.vals[own]);
                out.indptr.push(out.indices.len());
                continue;
            }
            columns.clear();
            let mut add = |c: u32, v: f64| {
                let at = c as usize;
                if seen[at] != r {
                    seen[at] = r;
                    sum[at] = 0.0;
                    columns.push(c);
                }
                sum[at] += v;
            };
            own.for_each(|k| add(bodies.indices[k], bodies.vals[k]));
            for &n in touching {
                let node = &self.nodes[n as usize];
                let at = node.unknowns.binary_search(&(r as u32));
                node.row(at.expect("listed"), of_node(n as usize), &mut add);
            }
            columns.sort_unstable();
            out.vals.extend(columns.iter().map(|c| sum[*c as usize]));
            out.indices.extend_from_slice(&columns);
            out.indptr.push(out.indices.len());
        }
        out
    }
}
