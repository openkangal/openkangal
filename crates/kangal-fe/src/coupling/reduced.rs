// SPDX-License-Identifier: AGPL-3.0-or-later
//! The equations left when the dependent freedoms are taken out, and how
//! they are solved: by a factor, or on large parabolic meshes by conjugate
//! gradients with the two-level preconditioner of a single mesh. The coarse
//! motions follow the connections as the fine ones do. Design:
//! `docs/design/mesh-connections.md`, "Large models".

use super::assemble::System;
use super::error::CouplingError;
use super::solve::ModelOptions;
use super::transform::Transform;
use crate::coarse::Corners;
use crate::elements::is_parabolic;
use crate::system::{ITERATIONS, TOLERANCE};
use crate::together::together;
use kangal_field::Mesh;
use kangal_linsolve::place::{Iterated, Node};
use kangal_linsolve::{Block, BlockCsr, Cholesky, Csr, Prolongation, SolveError};
use std::collections::BTreeMap;

pub(super) enum Reduced {
    Direct(Cholesky),
    /// Over all freedoms; the dependent ones have equations `x = 0`.
    Iterative {
        matrix: BlockCsr,
        iterated: Iterated,
        /// The freedom of each unknown.
        free: Vec<usize>,
    },
}

impl Reduced {
    /// Prepares the solution with the reduced matrix `k` of `system`;
    /// `factor` makes the factor of it, or says that it is too large.
    pub fn new(
        k: &Csr,
        system: &System,
        options: &ModelOptions,
        factor: impl FnOnce() -> Result<Cholesky, CouplingError>,
    ) -> Result<Reduced, CouplingError> {
        let large = system.layout.nodes() > options.direct_nodes;
        let iterates = system.meshes.iter().all(is_parabolic);
        if !(large && iterates) {
            match factor() {
                Err(CouplingError::Solve(SolveError::TooLarge(_))) if iterates => {}
                made => return Ok(Reduced::Direct(made?)),
            }
        }
        let t = &system.transform;
        let matrix = embedded(k, t);
        let coarse = prolongation(&system.meshes, t);
        let nodes = || nodes(system);
        let iterated = Iterated::new(&matrix, coarse, nodes, options.memory, options.stopped)?;
        Ok(Reduced::Iterative {
            matrix,
            iterated,
            free: t.free.clone(),
        })
    }

    /// [`Reduced::solve`] for several right sides.
    pub fn solve_all(
        &self,
        b: &[Vec<f64>],
        stopped: &dyn Fn() -> bool,
    ) -> Result<Vec<Vec<f64>>, SolveError> {
        if let Reduced::Direct(factor) = self {
            return factor.solve_all(b);
        }
        if let Reduced::Iterative { iterated, .. } = self {
            // A card does one after the other.
            if iterated.is_elsewhere() {
                return b.iter().map(|b| self.solve(b, stopped)).collect();
            }
        }
        together(b, stopped, |b, stopped| self.solve(b, stopped))
    }

    pub fn solve(&self, b: &[f64], stopped: &dyn Fn() -> bool) -> Result<Vec<f64>, SolveError> {
        match self {
            Reduced::Direct(factor) => factor.solve(b),
            Reduced::Iterative {
                matrix,
                iterated,
                free,
            } => {
                let mut all = vec![0.0; 3 * matrix.rows()];
                for (&i, b) in free.iter().zip(b) {
                    all[i] = *b;
                }
                let found = iterated.solve(matrix, &all, TOLERANCE, ITERATIONS, stopped)?;
                Ok(free.iter().map(|&i| found[i]).collect())
            }
        }
    }
}

/// The nodes of all bodies and the points, two for each: its shifts and its
/// turns. Dependent freedoms have equations `x = 0`.
fn nodes(system: &System) -> Vec<Node> {
    let one = |place, turns| Node {
        place,
        axes: None,
        turns,
        held: [true; 3],
    };
    let nodes = system.meshes.iter().flat_map(|m| &m.nodes);
    let points = system.points.iter();
    let mut out: Vec<Node> = (nodes.map(|p| one(*p, false)))
        .chain(points.flat_map(|p| [one(*p, false), one(*p, true)]))
        .collect();
    for &i in &system.transform.free {
        out[i / 3].held[i % 3] = false;
    }
    out
}

/// `k` over all freedoms in blocks of three, with `x = 0` for the dependent
/// ones.
fn embedded(k: &Csr, t: &Transform) -> BlockCsr {
    const NONE: usize = usize::MAX;
    let rows = t.constants().len() / 3;
    let mut unknown = vec![NONE; 3 * rows];
    for (q, &i) in t.free.iter().enumerate() {
        unknown[i] = q;
    }
    let mut out = BlockCsr::zero(vec![0], Vec::new());
    // Where the block of a column lies in the row at work.
    let mut place = vec![NONE; rows];
    let mut columns: Vec<u32> = Vec::new();
    for r in 0..rows {
        let entries = |a: usize| {
            let q = unknown[3 * r + a];
            let row = if q == NONE {
                0..0
            } else {
                k.indptr[q]..k.indptr[q + 1]
            };
            row.map(|at| (t.free[k.indices[at] as usize], k.vals[at]))
        };
        columns.clear();
        columns.push(r as u32);
        place[r] = 0;
        for (j, _) in (0..3).flat_map(entries) {
            if place[j / 3] == NONE {
                place[j / 3] = 0;
                columns.push(j as u32 / 3);
            }
        }
        columns.sort_unstable();
        let first = out.indices.len();
        for (at, &c) in columns.iter().enumerate() {
            place[c as usize] = first + at;
        }
        out.indices.extend(&columns);
        out.vals.resize(out.indices.len(), [0.0; 9]);
        out.indptr.push(out.indices.len());
        for a in 0..3 {
            for (j, v) in entries(a) {
                out.vals[place[j / 3]][3 * a + j % 3] += v;
            }
            if unknown[3 * r + a] == NONE {
                out.vals[place[r]][4 * a] = 1.0;
            }
        }
        columns.iter().for_each(|&c| place[c as usize] = NONE);
    }
    out
}

/// A freedom as a sum over coarse unknowns.
type Sum = BTreeMap<u32, f64>;

/// What the free corner nodes and points move. A corner node that depends on
/// others moves as its connection says, and takes the mid-side nodes beside
/// it along.
struct Coarse<'a> {
    t: &'a Transform,
    /// The corner nodes that move each node, over all bodies; a point has
    /// its two blocks for itself.
    parents: Vec<Vec<(usize, f64)>>,
    free: Vec<bool>,
}

impl Coarse<'_> {
    /// The motion of freedom `i` by free corner nodes alone.
    fn simple(&self, i: usize, factor: f64, out: &mut Sum) {
        for &(c, part) in &self.parents[i / 3] {
            let from = 3 * c + i % 3;
            if self.free[from] {
                *out.entry(from as u32).or_insert(0.0) += factor * part;
            }
        }
    }

    /// The motion of freedom `i`, through the connections of the corner nodes
    /// it depends on.
    fn full(&self, i: usize) -> Sum {
        let mut out = Sum::new();
        self.simple(i, 1.0, &mut out);
        let matrix = self.t.matrix();
        for &(c, part) in &self.parents[i / 3] {
            let from = 3 * c + i % 3;
            if self.free[from] {
                continue;
            }
            for at in matrix.indptr[from]..matrix.indptr[from + 1] {
                let of = self.t.free[matrix.indices[at] as usize];
                self.simple(of, part * matrix.vals[at], &mut out);
            }
        }
        out
    }
}

fn prolongation(meshes: &[Mesh], t: &Transform) -> Prolongation {
    let rows = t.constants().len() / 3;
    let mut parents: Vec<Vec<(usize, f64)>> = Vec::with_capacity(rows);
    for mesh in meshes {
        let (corners, first) = (Corners::of(mesh), parents.len());
        let of = |n: usize| {
            corners
                .parents(n)
                .map(|(c, part)| (first + c, part))
                .collect()
        };
        parents.extend((0..mesh.nodes.len()).map(of));
    }
    parents.extend((parents.len()..rows).map(|n| vec![(n, 1.0)]));
    let mut free = vec![false; 3 * rows];
    t.free.iter().for_each(|&i| free[i] = true);
    // The nodes that move themselves are the coarse ones.
    let mut number = vec![None; rows];
    let mut count = 0u32;
    for (n, own) in parents.iter().enumerate() {
        if own.first().is_some_and(|p| p.0 == n) {
            number[n] = Some(count);
            count += 1;
        }
    }
    let coarse = Coarse { t, parents, free };
    let mut out = Prolongation::new(count as usize);
    for n in 0..rows {
        let mut row: BTreeMap<u32, Block> = BTreeMap::new();
        for a in (0..3).filter(|a| coarse.free[3 * n + a]) {
            for (from, part) in coarse.full(3 * n + a) {
                let block = row.entry(from / 3).or_insert([0.0; 9]);
                block[3 * a + from as usize % 3] = part;
            }
        }
        let numbered = |c: u32| number[c as usize].expect("a coarse node");
        out.push(row.into_iter().map(|(c, b)| (numbered(c), b)));
    }
    out
}

#[cfg(test)]
#[path = "reduced_tests.rs"]
mod tests;
