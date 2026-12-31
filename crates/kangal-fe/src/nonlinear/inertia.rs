// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the mass adds to a step in time: forces against the change of speed,
//! and stiffness. Design: `docs/design/nonlinear.md`, "Motion".

use super::forces::Forces;
use super::matrix::Equations;
use super::setup::{freedoms, Ready};
use super::NonlinearError;
use crate::mass::Rule;
use crate::FeError;

/// The mass of every element: a number per pair of its nodes.
pub(super) struct Masses {
    parts: Vec<Part>,
}

struct Part {
    at: Vec<u32>,
    pairs: Vec<f64>,
}

impl Masses {
    /// `densities`: one per body.
    pub fn new(ready: &Ready, densities: &[f64]) -> Result<Masses, NonlinearError> {
        let mut parts = Vec::new();
        let names = ready.study.model.bodies.iter().map(|b| &b.name);
        let solids = ready.solids.iter().zip(&ready.meshes).zip(names);
        for (((solid, mesh), name), density) in solids.zip(densities) {
            let rules: Vec<Rule> = mesh.blocks.iter().map(|b| Rule::new(b.ty)).collect();
            let numbers = rules.iter().zip(&mesh.blocks);
            let mut own = numbers.flat_map(|(rule, b)| (0..b.len()).map(move |_| rule));
            for e in 0..solid.elements() {
                let conn = solid.element(e);
                let rule = own.next().expect("a rule for every element");
                let pairs = rule.element(&mesh.nodes, conn);
                let mut pairs = pairs.ok_or_else(|| NonlinearError::Body {
                    body: name.clone(),
                    error: FeError::BadElement(e),
                })?;
                pairs.iter_mut().for_each(|m| *m *= density);
                parts.push(Part {
                    at: freedoms(solid.first, conn),
                    pairs,
                });
            }
        }
        Ok(Masses { parts })
    }

    /// `M v` on all freedoms.
    pub fn times(&self, v: &[f64]) -> Vec<f64> {
        let mut out = vec![0.0; v.len()];
        for part in &self.parts {
            let nodes = part.at.len() / 3;
            for (a, row) in part.pairs.chunks_exact(nodes).enumerate() {
                for k in 0..3 {
                    let each = row.iter().enumerate();
                    out[part.at[3 * a + k] as usize] += each
                        .map(|(b, m)| m * v[part.at[3 * b + k] as usize])
                        .sum::<f64>();
                }
            }
        }
        out
    }

    /// Adds `factor M` to the equations.
    pub fn add(&self, equations: &Equations, k: &mut kangal_linsolve::Csr, factor: f64) {
        for part in &self.parts {
            let size = part.at.len();
            let mut block = vec![0.0; size * size];
            for (a, row) in part.pairs.chunks_exact(size / 3).enumerate() {
                for (b, m) in row.iter().enumerate() {
                    for k in 0..3 {
                        block[(3 * a + k) * size + 3 * b + k] = factor * m;
                    }
                }
            }
            equations.add(k, &part.at, &block);
        }
    }
}

/// One step in time as Newton's method sees it: a force on every freedom that
/// falls evenly with the displacement, `steady - stiff M (u - u0)`.
pub(super) struct Inertia<'a> {
    pub masses: &'a Masses,
    pub stiff: f64,
    /// The displacements the step starts from.
    pub from: Vec<f64>,
    pub steady: Vec<f64>,
    /// How long the step takes.
    pub hours: f64,
}

impl Inertia<'_> {
    /// Adds its part to the forces at the displacements `u`; `along` as in
    /// [`Ready::forces`].
    pub fn act(&self, equations: &Equations, u: &[f64], along: Option<&[f64]>, on: &mut Forces) {
        let way: Vec<f64> = u.iter().zip(&self.from).map(|(a, b)| a - b).collect();
        let back = self.masses.times(&way);
        for ((o, s), b) in on.inertia.iter_mut().zip(&self.steady).zip(back) {
            *o += s - self.stiff * b;
        }
        if let Some(k) = &mut on.matrix {
            self.masses.add(equations, k, self.stiff);
        }
        if let Some(along) = along {
            let drag = self.masses.times(along);
            for (d, m) in on.drag.iter_mut().zip(drag) {
                *d += self.stiff * m;
            }
        }
    }
}
