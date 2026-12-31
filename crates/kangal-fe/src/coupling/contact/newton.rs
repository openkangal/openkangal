// SPDX-License-Identifier: AGPL-3.0-or-later
//! One Newton step between the lines of the contacts: the stiffness of the
//! bodies and that of the nodes that touch now. The factor of a step serves
//! the next ones while conjugate gradients make up for what changed in a few
//! iterations. Design: `docs/design/mesh-connections.md`, "Contact".

use super::condensed::Condensed;
use kangal_linsolve::{
    dense_product, pcg_with, DenseCholesky, Operator, Preconditioner, SolveError,
};

/// A new factor takes about as long as one iteration for each of this many
/// lines: the most iterations there may be, and the most lines that may have
/// changed much since the factor was made, as each takes about one.
const WORTH: usize = 60;
/// Relative remainder of the solution of a step. The next step takes the rest
/// along; a finer one would be lost whenever the touching nodes change.
const TOLERANCE: f64 = 1e-6;

/// `(row, column, place in the stiffness of a node)`, lines of the node.
const PAIRS: [(usize, usize, usize); 5] = [(0, 0, 0), (1, 1, 1), (1, 2, 2), (2, 1, 2), (2, 2, 3)];

/// Solves the steps.
#[derive(Default)]
pub(super) struct Newton {
    /// The factor and the stiffness of the nodes it was made of.
    factor: Option<(DenseCholesky, Vec<[f64; 4]>)>,
}

struct Tangent<'a> {
    bodies: &'a Condensed<'a>,
    between: &'a [f64],
    nodes: &'a [[f64; 4]],
}

impl Tangent<'_> {
    /// Does `run` for each entry the nodes add: row, column, value.
    fn each(&self, mut run: impl FnMut(usize, usize, f64)) {
        let lines = self.bodies.first.windows(2).zip(self.bodies.nodes);
        for ((of, node), k) in lines.zip(self.nodes) {
            let count = of[1] - of[0];
            for (r, c, at) in PAIRS {
                if r < count && c < count && k[at] != 0.0 {
                    run(of[0] + r, of[0] + c, node.area * k[at]);
                }
            }
        }
    }
}

impl Operator for Tangent<'_> {
    fn size(&self) -> usize {
        self.bodies.count()
    }

    fn apply(&self, x: &[f64], y: &mut [f64]) {
        dense_product(self.between, x, y);
        self.each(|r, c, v| y[r] += v * x[c]);
    }
}

struct Old<'a>(&'a DenseCholesky);

impl Preconditioner for Old<'_> {
    fn precondition(&self, r: &[f64], z: &mut [f64]) {
        z.copy_from_slice(r);
        self.0.solve(z);
    }
}

impl Newton {
    /// The stiffness of the bodies is another one now.
    pub fn forget(&mut self) {
        self.factor = None;
    }

    /// The motion of the lines under the forces `b`. `between` is the
    /// stiffness of the bodies between the lines, `nodes` that of each node.
    pub fn solve(
        &mut self,
        bodies: &Condensed,
        between: &[f64],
        nodes: Vec<[f64; 4]>,
        b: &[f64],
        stopped: &dyn Fn() -> bool,
    ) -> Result<Vec<f64>, SolveError> {
        let a = Tangent {
            bodies,
            between,
            nodes: &nodes,
        };
        if let Some((factor, before)) = &self.factor {
            let differ = nodes.iter().zip(before).zip(bodies.first.windows(2));
            let changed: usize = differ
                .filter(|((new, old), _)| differ_much(new, old))
                .map(|(_, of)| of[1] - of[0])
                .sum();
            let worth = (bodies.count() / WORTH).max(8);
            if changed <= worth {
                match pcg_with(&a, &Old(factor), b, TOLERANCE, worth, stopped) {
                    Ok(found) => return Ok(found.x),
                    Err(SolveError::Stopped) => return Err(SolveError::Stopped),
                    Err(_) => {}
                }
            }
        }
        // Frees the old one first.
        self.factor = None;
        let count = bodies.count();
        let mut full = between.to_vec();
        a.each(|r, c, v| full[c * count + r] += v);
        let factor = DenseCholesky::factor(full, count, stopped)?;
        let mut x = b.to_vec();
        factor.solve(&mut x);
        self.factor = Some((factor, nodes));
        Ok(x)
    }
}

/// Is a node so much stiffer or softer now that the old factor misses it?
fn differ_much(a: &[f64; 4], b: &[f64; 4]) -> bool {
    let size = |k: &[f64; 4]| k.iter().fold(0.0f64, |m, x| m.max(x.abs()));
    let off = [0, 1, 2, 3].map(|i| a[i] - b[i]);
    size(&off) > 0.5 * size(a).max(size(b))
}
