// SPDX-License-Identifier: AGPL-3.0-or-later
//! The bodies as the contacts feel them. Only the motions along the lines of
//! the contact matter for what touches and what slides, so the stiffness is
//! reduced to these once; the steps then work with a full matrix of a few
//! hundred or thousand rows. Design: `docs/design/mesh-connections.md`,
//! "Contact".
//!
//! With `A` the lines, `C = A K⁻¹ Aᵀ` says how far each line gives way to a
//! force along each other one, and `C⁻¹` is the stiffness between them. A
//! body that only contacts hold would make `K` singular, or nearly so: `K` is
//! factorised with a few springs to the ground, which are lines like the
//! others and taken away again afterwards, as is the stiffness of a bolt
//! while it is tightened.

use super::bodies::numbers;
use super::lines::{Line, Lines, Loosened};
use crate::coupling::dense;
use kangal_linsolve::{Analysis, Cholesky, Csr, DenseCholesky, SolveError};

/// Added to how far each line gives way, as a part of the largest: lines
/// that say the same (two contacts at one edge) or that cannot move would
/// make the matrix singular. The corrections of the settler take it out.
const GIVING: f64 = 1e-10;
/// Below this ratio a pivot of the lines besides the contact counts as zero.
const SINGULAR: f64 = 1e-13;
/// Full matrices of the size of the lines held at the same time.
const MATRICES: usize = 4;

/// Springs from single unknowns to the ground: unknown and stiffness.
pub(crate) type Grounds = Vec<(usize, f64)>;

pub(crate) struct Condensed<'a> {
    pub nodes: &'a [Lines],
    /// The number of the first line of each node, and that of all of them.
    pub first: Vec<usize>,
    loosened: &'a [Loosened],
    grounds: Grounds,
    /// The stiffness with the springs to the ground.
    stiffness: Csr,
    factor: Cholesky,
    /// The lines of the contacts, then the loosened ones, then the grounds.
    lines: Csr,
    /// The stiffness between the lines.
    between: Vec<f64>,
}

/// The stiffness between the lines of the contacts alone, in one phase of
/// the loads.
pub(crate) struct Stage {
    /// Full and symmetric.
    pub stiffness: Vec<f64>,
    /// What is taken off the other lines.
    taken: Vec<f64>,
    /// How the other lines follow the forces on them, and the contact ones.
    alone: Vec<f64>,
    follow: Vec<f64>,
}

/// The answer of the bodies to forces that are not in balance, before the
/// contacts do anything about it.
pub(crate) struct Start {
    /// How far each contact line would move.
    pub motion: Vec<f64>,
    /// The force on each contact line that would hold it in place.
    pub force: Vec<f64>,
    /// How far the other lines would move.
    others: Vec<f64>,
}

impl<'a> Condensed<'a> {
    pub fn new(
        mut stiffness: Csr,
        nodes: &'a [Lines],
        loosened: &'a [Loosened],
        grounds: Grounds,
        memory: usize,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Self, SolveError> {
        for &(i, k) in &grounds {
            let at = stiffness.position(i, i).ok_or(SolveError::BadDiagonal)?;
            stiffness.vals[at] += k;
        }
        let lines = rows(stiffness.nrows, nodes, loosened, &grounds);
        let analysis = Analysis::bordered(&stiffness, &lines)?;
        let full = (lines.nrows * lines.nrows).saturating_mul(8 * MATRICES);
        let bytes = analysis.bytes().saturating_add(full);
        if bytes > memory {
            return Err(SolveError::TooLarge(bytes));
        }
        let (factor, response) = analysis.factor_bordered(&stiffness, &lines, stopped)?;
        let (m, mut giving) = (response.count, response.values);
        let largest = (0..m).map(|i| giving[i * m + i]).fold(0.0, f64::max);
        (0..m).for_each(|i| giving[i * m + i] += GIVING * largest);
        let between = DenseCholesky::factor(giving, m, stopped)?.inverse(stopped)?;
        Ok(Condensed {
            nodes,
            first: numbers(nodes),
            loosened,
            grounds,
            stiffness,
            factor,
            lines,
            between,
        })
    }

    /// The number of the unknowns.
    pub fn size(&self) -> usize {
        self.stiffness.nrows
    }

    /// The number of the lines of the contacts.
    pub fn count(&self) -> usize {
        self.first[self.nodes.len()]
    }

    /// The stiffness of a phase in which the bolts are `loose` or not.
    pub fn stage(&self, loose: bool) -> Result<Stage, SolveError> {
        let (m, c) = (self.lines.nrows, self.count());
        let e = m - c;
        let off = self
            .loosened
            .iter()
            .map(|l| if loose { l.stiffness } else { 0.0 });
        let taken: Vec<f64> = off.chain(self.grounds.iter().map(|g| g.1)).collect();
        let entry = |r: usize, k: usize| self.between[r * m + k];
        let mut own = vec![0.0; e * e];
        let mut unit = vec![0.0; e * e];
        let mut to_contact = vec![0.0; e * c];
        for i in 0..e {
            for j in 0..e {
                own[i * e + j] = entry(c + i, c + j);
            }
            own[i * e + i] -= taken[i];
            unit[i * e + i] = 1.0;
            to_contact[i * c..(i + 1) * c].copy_from_slice(&self.between[(c + i) * m..][..c]);
        }
        let solve = |b: Vec<f64>| {
            if e == 0 {
                return Ok(b);
            }
            dense::solve(own.clone(), b, e, SINGULAR).ok_or(SolveError::NotPositiveDefinite)
        };
        let (alone, follow) = (solve(unit)?, solve(to_contact)?);
        let mut stiffness = vec![0.0; c * c];
        for (r, row) in stiffness.chunks_exact_mut(c.max(1)).enumerate() {
            row[..=r].copy_from_slice(&self.between[r * m..][..r + 1]);
            for (i, follow) in follow.chunks_exact(c.max(1)).enumerate() {
                let part = entry(r, c + i);
                for (x, f) in row[..=r].iter_mut().zip(follow) {
                    *x -= part * f;
                }
            }
        }
        for r in 0..c {
            for k in r + 1..c {
                stiffness[r * c + k] = stiffness[k * c + r];
            }
        }
        Ok(Stage {
            stiffness,
            taken,
            alone,
            follow,
        })
    }

    /// The stiffness of the bodies in this stage times `q`.
    pub fn product(&self, stage: &Stage, q: &[f64]) -> Vec<f64> {
        let mut out = vec![0.0; q.len()];
        self.stiffness.matvec(q, &mut out);
        for (l, k) in self.loosened.iter().zip(&stage.taken) {
            l.line.add_to(-k * l.line.of(q), &mut out);
        }
        for &(i, k) in &self.grounds {
            out[i] -= k * q[i];
        }
        out
    }

    /// The rounding of [`Condensed::product`], relative to the precision.
    pub fn magnitude(&self, q: &[f64]) -> f64 {
        self.stiffness.largest_row_magnitude(q)
    }

    /// What the forces `left` over would do.
    pub fn start(&self, stage: &Stage, left: &[f64]) -> Result<Start, SolveError> {
        let moved = self.factor.solve(left)?;
        let mut motion = vec![0.0; self.lines.nrows];
        self.lines.matvec(&moved, &mut motion);
        let c = self.count();
        let others = motion.split_off(c);
        // The springs and bolts that were too much held the lines back.
        let pushed: Vec<f64> = others
            .iter()
            .zip(&stage.taken)
            .map(|(m, k)| m * k)
            .collect();
        let mut force = vec![0.0; c];
        kangal_linsolve::dense_product(&stage.stiffness, &motion, &mut force);
        for (push, follow) in pushed.iter().zip(stage.follow.chunks_exact(c.max(1))) {
            for (f, x) in force.iter_mut().zip(follow) {
                *f -= push * x;
            }
        }
        Ok(Start {
            motion,
            force,
            others,
        })
    }

    /// The change of the unknowns under the forces `left` over and those of
    /// the contacts, which moved their lines by `motion` with `forces` along
    /// them.
    pub fn whole(
        &self,
        stage: &Stage,
        start: &Start,
        left: &[f64],
        motion: &[f64],
        forces: &[f64],
    ) -> Result<Vec<f64>, SolveError> {
        let (c, e) = (motion.len(), stage.taken.len());
        // The other lines: as without contacts, but for what was too much
        // there and what the contacts change.
        let more: Vec<f64> = motion
            .iter()
            .zip(&start.motion)
            .map(|(a, b)| a - b)
            .collect();
        let pushed = |j: usize| stage.taken[j] * start.others[j];
        let mut along = forces.to_vec();
        for i in 0..e {
            let own = start.others[i]
                + (0..e)
                    .map(|j| stage.alone[i * e + j] * pushed(j))
                    .sum::<f64>();
            let follow = &stage.follow[i * c..(i + 1) * c];
            let moved = own - follow.iter().zip(&more).map(|(f, x)| f * x).sum::<f64>();
            along.push(stage.taken[i] * moved);
        }
        let mut all = left.to_vec();
        for (r, f) in along.iter().enumerate() {
            for k in self.lines.indptr[r]..self.lines.indptr[r + 1] {
                all[self.lines.indices[k] as usize] += f * self.lines.vals[k];
            }
        }
        self.factor.solve(&all)
    }
}

fn rows(size: usize, nodes: &[Lines], loosened: &[Loosened], grounds: &Grounds) -> Csr {
    let mut out = Csr {
        nrows: 0,
        ncols: size,
        indptr: vec![0],
        indices: Vec::new(),
        vals: Vec::new(),
    };
    let mut row = |terms: &mut dyn Iterator<Item = (u32, f64)>| {
        for (i, v) in terms {
            out.indices.push(i);
            out.vals.push(v);
        }
        out.indptr.push(out.indices.len());
        out.nrows += 1;
    };
    let own = |l: &Line| l.terms.clone().into_iter();
    for node in nodes {
        row(&mut own(&node.across));
        node.along.iter().flatten().for_each(|l| row(&mut own(l)));
    }
    loosened.iter().for_each(|l| row(&mut own(&l.line)));
    grounds
        .iter()
        .for_each(|g| row(&mut std::iter::once((g.0 as u32, 1.0))));
    out
}
