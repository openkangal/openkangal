// SPDX-License-Identifier: AGPL-3.0-or-later
//! A steady voltage and steady loads.

use super::model::{Drive, Equations, Of, PiezoModel};
use crate::error::CoupledError;
use crate::held::{check_loose, forces};
use crate::tensor::Six;
use crate::Stopped;
use kangal_field::vec3::{dot, V3};

#[derive(Clone, Debug, Default)]
pub struct PiezoState {
    /// mm, at the nodes.
    pub moved: Vec<V3>,
    /// V, at the nodes; 0 beside ceramics.
    pub potential: Vec<f64>,
    /// MPa and V/mm at the corners of each element.
    pub corners: Vec<[(Six, V3); 4]>,
    /// V, of each electrode.
    pub voltages: Vec<f64>,
    /// Brought onto each electrode, N·mm/V (mC).
    pub charges: Vec<f64>,
    /// V/mm, the strongest field against the poling.
    pub against: f64,
}

/// What the voltages and the loads do.
pub fn steady(model: &PiezoModel, stopped: Stopped) -> Result<PiezoState, CoupledError> {
    let drives: Vec<Option<f64>> = (model.electrodes.iter())
        .map(|e| match e.drive {
            Drive::Voltage(v) => Some(v),
            Drive::Open => None,
        })
        .collect();
    let eq = Equations::new(model, &drives, false, stopped)?;
    let numbers = eq.numbers(Of::Rest, stopped)?;
    let mut applied = forces(&model.mesh, &model.loads)?;
    let pushed = applied.len();
    applied.resize(eq.system.of.len(), 0.0);
    let mut right = eq.system.gathered(&applied);
    right
        .iter_mut()
        .zip(&numbers.right)
        .for_each(|(r, n)| *r += n);
    let x = eq
        .system
        .factor_real(&numbers.values, stopped)?
        .solve_real(&right)?;
    let x = eq.system.spread(&x, true);
    let left = eq.left(&x, Of::Rest);
    let missing: Vec<f64> = left.iter().zip(&applied).map(|(l, f)| l - f).collect();
    check_loose(&eq.loose, &missing[..pushed], &applied[..pushed])?;
    let (moved, potential) = (eq.moved(&x), eq.potential(&x));
    let corners: Vec<_> = (0..model.mesh.tets.len())
        .map(|t| eq.at_corners(t, &moved, &potential))
        .collect();
    let mut against = 0.0;
    for (own, b) in corners.iter().zip(&model.mesh.body) {
        let Some(axis) = eq.poled(*b as usize) else {
            continue;
        };
        for (_, field) in own {
            against = kangal_field::larger(against, -dot(*field, axis));
        }
    }
    Ok(PiezoState {
        voltages: (model.electrodes.iter())
            .map(|e| potential[e.sides[0][0] as usize])
            .collect(),
        charges: eq.charges(&left),
        moved,
        potential,
        corners,
        against,
    })
}
