// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the turning of joined bodies takes from their stiffness, with the
//! masses they carry (docs/design/loaded-states.md, "Under load and while
//! turning").
//!
//! With `T = sum w² a aᵀ` over the lines a body turns about, a mass `m` that
//! moves by `u` is pulled by `m (tr T - T) u` more: the stiffness
//! `m (T - tr T)`, which is [`Prestress::pull`] times the mass.

use super::assemble::Layout;
use super::error::CouplingError;
use super::model::Model;
use crate::assembly::Graph;
use crate::{mass, FeError, Prestress};
use kangal_field::Mesh;
use kangal_linsolve::{Block, Coo, Csr};

impl Model {
    /// The matrix over all freedoms; `None` when no body turns. `state`: of
    /// each body. A point goes with the body it is linked to.
    pub(crate) fn softening(
        &self,
        meshes: &[&Mesh],
        densities: &[f64],
        state: &[Prestress],
        stopped: &dyn Fn() -> bool,
    ) -> Result<Option<Csr>, CouplingError> {
        if !state.iter().any(Prestress::turns) {
            return Ok(None);
        }
        if state.len() != self.bodies.len() || densities.len() != self.bodies.len() {
            return Err(CouplingError::BadReference("what turns".into()));
        }
        let layout = Layout::of(self);
        let size = layout.freedoms();
        let mut out = Csr {
            nrows: size,
            ncols: size,
            indptr: vec![0],
            indices: Vec::new(),
            vals: Vec::new(),
        };
        for (b, (mesh, state)) in meshes.iter().zip(state).enumerate() {
            let first = (out.indptr.len() - 1) as u32;
            if !state.turns() {
                let end = out.indptr.len() + 3 * mesh.nodes.len();
                out.indptr.resize(end, out.indices.len());
                continue;
            }
            let refuse = |error| match error {
                FeError::Solve(e) => CouplingError::Solve(e),
                error => CouplingError::Engine {
                    body: self.bodies[b].name.clone(),
                    error,
                },
            };
            let graph = Graph::of(mesh).map_err(refuse)?;
            let own = mass::assemble(mesh, densities[b], &graph, stopped).map_err(refuse)?;
            for r in 0..own.nrows {
                for row in state.pull.chunks_exact(3) {
                    for k in own.indptr[r]..own.indptr[r + 1] {
                        for (j, s) in (0u32..).zip(row) {
                            out.indices.push(first + 3 * own.indices[k] + j);
                            out.vals.push(own.vals[k] * s);
                        }
                    }
                    out.indptr.push(out.indices.len());
                }
            }
        }
        out.indptr.resize(size + 1, out.indices.len());
        Ok(Some(match self.carried(&layout, state) {
            Some(more) => out.sum(&more),
            None => out,
        }))
    }

    /// The same of the masses spread over nodes and of those at points.
    fn carried(&self, layout: &Layout, state: &[Prestress]) -> Option<Csr> {
        let size = layout.freedoms();
        let mut out = Coo::new(size, size);
        let mut push = |first: usize, block: &Block, times: f64| {
            for (at, v) in block.iter().enumerate() {
                if times * v != 0.0 {
                    out.push(first + at / 3, first + at % 3, times * v);
                }
            }
        };
        for (b, body) in self.bodies.iter().enumerate() {
            for (node, mass) in &body.lumps {
                let first = 3 * (layout.first_node[b] + *node as usize);
                push(first, &state[b].pull, *mass);
            }
        }
        for (i, point) in self.points.iter().enumerate() {
            let Some(link) = self.links.iter().find(|l| l.point == i) else {
                continue;
            };
            let pull = &state[link.face.body].pull;
            let first = layout.of_point(i);
            push(first, pull, point.mass);
            push(first + 3, &of_inertia(pull, point.inertia), 1.0);
        }
        (!out.vals.is_empty()).then(|| out.to_csr())
    }
}

/// What a small turn of a rigid piece with the moments of inertia `inertia`
/// about X, Y and Z meets while it goes round: the change of the moment
/// `-w x (I w)`. A flat disc on the axis is held upright, a long pin turned
/// over.
fn of_inertia(pull: &Block, inertia: [f64; 3]) -> Block {
    let square = -0.5 * (pull[0] + pull[4] + pull[8]);
    let t = |i: usize, k: usize| pull[3 * i + k] + if i == k { square } else { 0.0 };
    let whole: f64 = (0..3).map(|m| inertia[m] * t(m, m)).sum();
    // `[e_m]x`, whose rows are those of `u -> e_m x u`.
    let across = |m: usize, i: usize, k: usize| match (i + 3 - k) % 3 {
        1 if 3 - i - k == m => 1.0,
        2 if 3 - i - k == m => -1.0,
        _ => 0.0,
    };
    std::array::from_fn(|at| {
        let (i, k) = (at / 3, at % 3);
        let mut sum = 0.5 * (inertia[i] + inertia[k]) * t(i, k);
        if i == k {
            sum -= whole;
        }
        for m in 0..3 {
            for a in 0..3 {
                for b in 0..3 {
                    sum += inertia[m] * across(m, i, a) * t(a, b) * across(m, k, b);
                }
            }
        }
        -sum
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `sum w² (a aᵀ - 1)`.
    fn pull(w: [f64; 3]) -> Block {
        let square: f64 = w.iter().map(|w| w * w).sum();
        std::array::from_fn(|k| w[k / 3] * w[k % 3] - if k % 4 == 0 { square } else { 0.0 })
    }

    fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    }

    /// Half of `w I w` of the piece turned by `by`, to the second order: the
    /// energy it gives is the stiffness, seen from what turns.
    #[test]
    fn a_turned_piece_meets_the_change_of_its_energy() {
        let (w, inertia) = ([1.3, -0.7, 2.1], [2.0, 5.0, 3.5]);
        let k = of_inertia(&pull(w), inertia);
        let energy = |by: [f64; 3], part: f64| {
            // The axis seen from the piece: turned back.
            let by = by.map(|v| -part * v);
            let angle = by.iter().map(|v| v * v).sum::<f64>().sqrt();
            let once = cross(by, w);
            let twice = cross(by, once);
            let (s, c) = (angle.sin() / angle, (1.0 - angle.cos()) / (angle * angle));
            let seen: [f64; 3] = std::array::from_fn(|i| w[i] + s * once[i] + c * twice[i]);
            -0.5 * (0..3).map(|i| inertia[i] * seen[i] * seen[i]).sum::<f64>()
        };
        let rest = -0.5 * (0..3).map(|i| inertia[i] * w[i] * w[i]).sum::<f64>();
        for by in [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.4, -0.9, 0.3]] {
            let step = 1e-3;
            let want = (energy(by, step) + energy(by, -step) - 2.0 * rest) / (step * step);
            let got: f64 = (0..9).map(|n| by[n / 3] * k[n] * by[n % 3]).sum();
            assert!(
                (got - want).abs() < 1e-5 * want.abs().max(1.0),
                "{got} {want}"
            );
        }
    }

    #[test]
    fn a_disc_is_held_upright_by_its_turning() {
        // About z with 2 rad/s: `w² (Iz - Iy)`.
        let k = of_inertia(&pull([0.0, 0.0, 2.0]), [3.0, 4.0, 7.0]);
        let want = [12.0, 0.0, 0.0, 0.0, 16.0, 0.0, 0.0, 0.0, 0.0];
        assert!(
            k.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-12),
            "{k:?}"
        );
    }
}
