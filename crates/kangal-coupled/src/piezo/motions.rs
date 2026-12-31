// SPDX-License-Identifier: AGPL-3.0-or-later
//! Natural motions, once with all electrodes joined and once with the driven ones
//! open. Between the two lies what a motion turns of its work into charge.

use super::model::{Equations, Of, PiezoModel};
use crate::error::CoupledError;
use crate::system::Factor;
use crate::Stopped;
use kangal_field::vec3::V3;
use kangal_linsolve::{largest_pairs, Csr, Pencil, SolveError};
use std::f64::consts::PI;

/// Motions slower than this part of the shift are those of a rigid body.
const RIGID: f64 = 1e-7;
/// Two motions are one when they have this much in common.
const SAME: f64 = 0.7;

#[derive(Clone, Debug)]
pub struct Motion {
    /// Hz, with all electrodes at one voltage.
    pub joined: f64,
    /// Hz of the same motion with the driven electrodes open; `None` when none of
    /// those found is the same.
    pub open: Option<f64>,
    /// Its shape at the nodes, the largest way 1.
    pub moved: Vec<V3>,
}

impl Motion {
    /// `k²`: the part of its work that comes as charge.
    pub fn coupling(&self) -> Option<f64> {
        let open = self.open?;
        Some((1.0 - (self.joined / open).powi(2)).max(0.0))
    }
}

#[derive(Clone, Debug, Default)]
pub struct Motions {
    /// The slowest first; those of a rigid body are left out.
    pub all: Vec<Motion>,
    /// How many of a rigid body there are.
    pub rigid: usize,
}

struct Shifted<'a> {
    factor: Factor<'a>,
    mass: Csr,
    /// Unknowns that are movements come first.
    movements: usize,
    whole: usize,
}

impl Pencil for Shifted<'_> {
    fn size(&self) -> usize {
        self.movements
    }

    fn solve(&self, b: &[f64]) -> Result<Vec<f64>, SolveError> {
        let mut all = b.to_vec();
        all.resize(self.whole, 0.0);
        let mut x = self.factor.solve_real(&all)?;
        x.truncate(self.movements);
        Ok(x)
    }

    fn mass(&self, x: &[f64], y: &mut [f64]) {
        let mut all = x.to_vec();
        all.resize(self.whole, 0.0);
        let mut out = vec![0.0; self.whole];
        self.mass.matvec(&all, &mut out);
        y.copy_from_slice(&out[..self.movements]);
    }
}

/// Frequencies with their shapes at all nodes, of length 1 in the mass.
type Found = (Vec<(f64, Vec<f64>)>, usize);

/// `open`: of each electrode, whether it is.
fn found(
    model: &PiezoModel,
    open: &[bool],
    count: usize,
    stopped: Stopped,
) -> Result<Found, CoupledError> {
    let drives: Vec<Option<f64>> = open.iter().map(|o| (!o).then_some(0.0)).collect();
    let eq = Equations::new(model, &drives, true, stopped)?;
    let rest = eq.numbers(Of::Rest, stopped)?;
    let mass = eq.numbers(Of::Mass, stopped)?;
    let speed = model.bodies.iter().map(|b| {
        let stiff = match &b.made {
            super::Made::Solid(c) => c[2][2],
            super::Made::Ceramic { constants, .. } => constants.stiffness[2][2],
        };
        stiff / b.density
    });
    let speed = speed.fold(0.0, kangal_field::larger);
    let shift = 0.1 * speed * (PI / model.mesh.size()).powi(2);
    let values: Vec<f64> = (rest.values.iter().zip(&mass.values))
        .map(|(k, m)| k + shift * m)
        .collect();
    let whole = eq.system.pattern.nrows;
    let pencil = Shifted {
        factor: eq.system.factor_real(&values, stopped)?,
        mass: Csr {
            vals: mass.values,
            ..eq.system.pattern.clone()
        },
        movements: eq.movements,
        whole,
    };
    let (_, pieces) = model.mesh.pieces(|_| true);
    let pairs = largest_pairs(&pencil, &[], count + 6 * pieces, stopped)?;
    let mut rigid = 0;
    let mut out = Vec::new();
    for p in pairs {
        let square = 1.0 / p.theta - shift;
        if square < RIGID * shift {
            rigid += 1;
            continue;
        }
        let mut x = p.vector;
        x.resize(whole, 0.0);
        out.push((square.sqrt() / (2.0 * PI), eq.system.spread(&x, false)));
    }
    out.truncate(count);
    Ok((out, rigid))
}

/// The `count` slowest motions. Electrodes with a voltage other than 0 and open
/// ones are open the second time.
pub fn motions(
    model: &PiezoModel,
    count: usize,
    stopped: Stopped,
) -> Result<Motions, CoupledError> {
    let driven = |e: &super::Electrode| e.drive != super::Drive::Voltage(0.0);
    let open: Vec<bool> = model.electrodes.iter().map(driven).collect();
    let (joined, rigid) = found(model, &vec![false; open.len()], count, stopped)?;
    let others = match open.contains(&true) {
        true => found(model, &open, count + 4, stopped)?.0,
        false => Vec::new(),
    };
    let nodes = 3 * model.mesh.nodes.len();
    // All values stand free here but the held ones, which are 0 in both.
    let eq = match others.is_empty() {
        true => None,
        false => Some(Equations::new(
            model,
            &vec![Some(0.0); open.len()],
            true,
            stopped,
        )?),
    };
    let all = joined.into_iter().map(|(f, x)| {
        let heavy = eq.as_ref().map(|eq| eq.left(&x, Of::Mass));
        let alike = |y: &Vec<f64>| {
            let heavy = heavy.as_deref().unwrap_or(&[]);
            let own = heavy.iter().take(nodes).zip(y);
            own.map(|(a, b)| a * b).sum::<f64>().abs()
        };
        let best = others.iter().map(|(f, y)| (alike(y), *f));
        let best = best.max_by(|a, b| a.0.total_cmp(&b.0));
        let largest = (x[..nodes].chunks_exact(3))
            .map(|c| c.iter().map(|v| v * v).sum::<f64>().sqrt())
            .fold(0.0, kangal_field::larger);
        Motion {
            joined: f,
            open: best.filter(|b| b.0 > SAME).map(|b| b.1),
            moved: (x[..nodes].chunks_exact(3))
                .map(|c| [c[0], c[1], c[2]].map(|v| v / largest))
                .collect(),
        }
    });
    Ok(Motions {
        all: all.collect(),
        rigid,
    })
}
