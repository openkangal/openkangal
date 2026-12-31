// SPDX-License-Identifier: AGPL-3.0-or-later
//! The resonances of a closed space.
//!
//! `∫ 1/μ curl E · curl v = k² ∫ ε E · v` has, beside the resonances, every
//! gradient of a potential as a solution with `k = 0`: as many as there are
//! nodes. Edge elements hold these gradients exactly, so they do not spread
//! into false resonances, and each vector is made orthogonal to them
//! (R. Hiptmair, Acta Numerica 11 (2002) 237, section 4). A potential may
//! differ between separate pieces of metal, so the field of charges at rest
//! on them is taken out as well.
//!
//! What is lost is small against what swings: it is worked out from the field
//! without losses (D. M. Pozar, Microwave Engineering, 4th ed., chapter 6).
//! Design: `docs/design/waves.md`, "Resonances".

use crate::losses::Losses;
use crate::matrices::{Law, System, GONE};
use crate::vector::ONE;
use crate::waves::Waves;
use crate::{frequency, WaveError};
use faer::c64;
use kangal_field::edge::Potential;
use kangal_field::vec3::{norm, sub};
use kangal_linsolve::{largest_pairs, Analysis, Cholesky, Csr, Pencil, SolveError};
use std::f64::consts::PI;

/// Below this part of the shift a solution is a field at rest: in a space
/// with a hole and mirrors around it one is left.
const AT_REST: f64 = 1e-6;

/// A resonance with its field.
#[derive(Clone, Debug)]
pub struct Resonance {
    /// In empty space, 1/mm; without the change the losses make.
    pub wave_number: f64,
    /// The unknowns of the field, for [`Waves::corner_fields`]; as strong as
    /// `losses.energy` says.
    pub field: Vec<c64>,
    pub losses: Losses,
}

impl Resonance {
    /// Hz.
    pub fn frequency(&self) -> f64 {
        frequency(self.wave_number)
    }

    fn over(&self, lost: f64) -> Option<f64> {
        let turned = 2.0 * PI * self.frequency() * self.losses.energy;
        (lost > 0.0).then(|| turned / lost)
    }

    /// The quality when only metal loses.
    pub fn quality_of_walls(&self) -> Option<f64> {
        self.over(self.losses.walls)
    }

    /// The quality when only materials lose.
    pub fn quality_of_fill(&self) -> Option<f64> {
        self.over(self.losses.regions.iter().sum())
    }

    /// `2π` times the energy over what is lost in a period; `None` without
    /// losses.
    pub fn quality(&self) -> Option<f64> {
        self.over(self.losses.total())
    }

    /// The factor on the field that makes its energy `joule`.
    pub fn strength_for(&self, joule: f64) -> f64 {
        (joule / self.losses.energy).sqrt()
    }
}

fn root(parent: &mut [u32], mut v: u32) -> u32 {
    while parent[v as usize] != v {
        let up = parent[parent[v as usize] as usize];
        parent[v as usize] = up;
        v = up;
    }
    v
}

/// The gradients among the unknowns.
struct Gradients {
    /// Of each unknown of the field those of the potential, with factors.
    rows: Vec<[Option<(u32, f64)>; 2]>,
    count: usize,
}

impl Gradients {
    fn of(system: &System, nodes: usize) -> Gradients {
        let space = &system.space;
        let all = || (0..nodes as u32).collect::<Vec<u32>>();
        let (mut metal, mut body) = (all(), all());
        let mut in_metal = vec![false; nodes];
        for (e, [a, b]) in space.edges.iter().enumerate() {
            let (p, q) = (root(&mut body, *a), root(&mut body, *b));
            body[p as usize] = q;
            if system.place[e] == GONE {
                let (p, q) = (root(&mut metal, *a), root(&mut metal, *b));
                metal[p as usize] = q;
                (in_metal[*a as usize], in_metal[*b as usize]) = (true, true);
            }
        }
        // In each body one place is at 0: a piece of metal if there is one.
        let mut zero = vec![GONE; nodes];
        for wanted in [true, false] {
            for v in 0..nodes as u32 {
                let own = root(&mut body, v) as usize;
                if in_metal[v as usize] == wanted && zero[own] == GONE {
                    zero[own] = root(&mut metal, v);
                }
            }
        }
        let mut number = vec![GONE; nodes];
        let mut of_edge = vec![GONE; space.edges.len()];
        let mut count = 0u32;
        let mut rows = vec![[None; 2]; system.count];
        for (i, place) in system.place.iter().enumerate() {
            if *place == GONE {
                continue;
            }
            let parts = space.of_gradient(i);
            rows[*place as usize] = parts.map(|p| {
                let (of, factor) = p?;
                let own = match of {
                    Potential::Node(v) => {
                        // Metal in one piece has one potential.
                        let at = root(&mut metal, v);
                        if zero[root(&mut body, v) as usize] == at {
                            return None;
                        }
                        &mut number[at as usize]
                    }
                    Potential::Edge(e) => &mut of_edge[e as usize],
                };
                if *own == GONE {
                    *own = count;
                    count += 1;
                }
                Some((*own, factor))
            });
        }
        Gradients {
            rows,
            count: count as usize,
        }
    }

    /// `Gᵀ M G`.
    fn weighed(&self, mass: &Csr) -> Csr {
        let mut of: Vec<Vec<(u32, f64)>> = vec![Vec::new(); self.count];
        for (i, row) in self.rows.iter().enumerate() {
            for (a, f) in row.iter().flatten() {
                of[*a as usize].push((i as u32, *f));
            }
        }
        let mut out = Csr {
            nrows: self.count,
            ncols: self.count,
            indptr: vec![0],
            indices: Vec::new(),
            vals: Vec::new(),
        };
        let mut sum = vec![0.0; self.count];
        let mut seen = vec![false; self.count];
        let mut row: Vec<u32> = Vec::new();
        for own in &of {
            row.clear();
            for (i, f) in own {
                for at in mass.indptr[*i as usize]..mass.indptr[*i as usize + 1] {
                    for (b, g) in self.rows[mass.indices[at] as usize].iter().flatten() {
                        let b = *b as usize;
                        if !seen[b] {
                            seen[b] = true;
                            row.push(b as u32);
                        }
                        sum[b] += f * g * mass.vals[at];
                    }
                }
            }
            row.sort_unstable();
            for b in &row {
                out.indices.push(*b);
                out.vals.push(std::mem::take(&mut sum[*b as usize]));
                seen[*b as usize] = false;
            }
            out.indptr.push(out.indices.len());
        }
        out
    }
}

/// `(curls + shift · field)⁻¹ field`, without the gradients.
struct Cavity {
    factor: Cholesky,
    field: Csr,
    gradients: Gradients,
    potential: Option<Cholesky>,
}

impl Cavity {
    /// Takes the gradients out of `x`.
    fn cleaned(&self, mut x: Vec<f64>) -> Result<Vec<f64>, SolveError> {
        let Some(potential) = &self.potential else {
            return Ok(x);
        };
        let mut weighed = vec![0.0; x.len()];
        self.field.matvec(&x, &mut weighed);
        let mut side = vec![0.0; self.gradients.count];
        for (w, row) in weighed.iter().zip(&self.gradients.rows) {
            for (a, f) in row.iter().flatten() {
                side[*a as usize] += f * w;
            }
        }
        let p = potential.solve(&side)?;
        for (x, row) in x.iter_mut().zip(&self.gradients.rows) {
            for (a, f) in row.iter().flatten() {
                *x -= f * p[*a as usize];
            }
        }
        Ok(x)
    }
}

impl Pencil for Cavity {
    fn size(&self) -> usize {
        self.field.nrows
    }

    fn solve(&self, b: &[f64]) -> Result<Vec<f64>, SolveError> {
        self.cleaned(self.factor.solve(b)?)
    }

    fn solve_all(&self, b: &[Vec<f64>]) -> Result<Vec<Vec<f64>>, SolveError> {
        let all = self.factor.solve_all(b)?;
        all.into_iter().map(|x| self.cleaned(x)).collect()
    }

    fn mass(&self, x: &[f64], y: &mut [f64]) {
        self.field.matvec(x, y);
    }
}

impl Waves<'_> {
    /// The `count` lowest resonances, rising; made with [`Waves::closed`].
    pub fn resonances(&self, count: usize) -> Result<Vec<Resonance>, WaveError> {
        let system = &self.system;
        let real = |law: Law| {
            let term = system.terms.iter().find(|t| t.law == law);
            let vals = match term {
                Some(t) => t.values.iter().map(|v| v.re).collect(),
                None => vec![0.0; system.pattern.nnz()],
            };
            Csr {
                vals,
                ..system.pattern.clone()
            }
        };
        if system.count == 0 {
            return Err(WaveError::BadMesh(
                "it is too coarse for a wave to be in it; use smaller elements".into(),
            ));
        }
        let (curls, field) = (real(Law::Curls), real(Law::Field));
        // Near the lowest resonance the space can have.
        let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for v in self.surfaces.tets.iter().flatten() {
            for k in 0..3 {
                lo[k] = lo[k].min(self.model.mesh.nodes[*v as usize][k]);
                hi[k] = hi[k].max(self.model.mesh.nodes[*v as usize][k]);
            }
        }
        let shift = (PI / norm(sub(hi, lo))).powi(2);
        let mut shifted = curls;
        for (a, m) in shifted.vals.iter_mut().zip(&field.vals) {
            *a += shift * m;
        }
        let gradients = Gradients::of(system, self.model.mesh.nodes.len());
        let stopped = self.options.stopped;
        let analysis = Analysis::of(&shifted)?;
        if analysis.bytes() > self.options.memory {
            return Err(WaveError::TooLarge);
        }
        let factor = analysis.factor(&shifted, stopped)?;
        drop(shifted);
        let potential = match gradients.count {
            0 => None,
            _ => {
                let a = gradients.weighed(&field);
                Some(Analysis::of(&a)?.factor(&a, stopped)?)
            }
        };
        let cavity = Cavity {
            factor,
            field,
            gradients,
            potential,
        };
        let pairs = largest_pairs(&cavity, &[], count, stopped)?;
        let found = pairs.into_iter().filter_map(|p| {
            let square = 1.0 / p.theta - shift;
            (square > AT_REST * shift).then(|| (square.sqrt(), p.vector))
        });
        let mut out: Vec<Resonance> = found
            .map(|(k, vector)| {
                let field: Vec<c64> = vector.into_iter().map(|v| ONE * v).collect();
                Resonance {
                    wave_number: k,
                    losses: self.losses(&field, k),
                    field,
                }
            })
            .collect();
        out.sort_by(|a, b| a.wave_number.total_cmp(&b.wave_number));
        Ok(out)
    }
}
