// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies whose material wants another shape by itself, not the same in every
//! direction: iron along its flux.

use crate::error::CoupledError;
use crate::held::{check_loose, forces, Load, Movements, Stand};
use crate::mesh::{Mesh, CORNERS, FOUR};
use crate::system::System;
use crate::tensor::{strains, times, Six, Tensor};
use crate::Stopped;
use kangal_field::vec3::V3;

#[derive(Clone, Debug)]
pub struct StrainedModel {
    pub mesh: Mesh,
    /// MPa, of each body.
    pub stiffness: Vec<Tensor>,
    /// The strain without stress at the corners of each element.
    pub free: Vec<[Six; 4]>,
    pub stands: Vec<Stand>,
    pub loads: Vec<Load>,
}

#[derive(Clone, Debug, Default)]
pub struct StrainedState {
    /// mm, at the nodes.
    pub moved: Vec<V3>,
    /// MPa at the corners of each element.
    pub stress: Vec<[Six; 4]>,
}

/// The numbers of the movements of element `t`.
pub(crate) fn on(mesh: &Mesh, t: usize) -> [u32; 30] {
    let own = mesh.tets[t];
    std::array::from_fn(|i| 3 * own[i / 3] + (i % 3) as u32)
}

/// The stiffness matrix of element `t`, by rows.
pub(crate) fn stiffness(mesh: &Mesh, t: usize, law: &Tensor) -> Vec<f64> {
    let e = mesh.element(t);
    let mut out = vec![0.0; 900];
    for l in &FOUR {
        let b = e.gradients(l).map(strains);
        let pulled = b.map(|b| b.map(|s| times(law, &s)));
        for i in 0..30 {
            for j in 0..30 {
                let own = b[i / 3][i % 3].iter().zip(&pulled[j / 3][j % 3]);
                out[i * 30 + j] += 0.25 * e.volume * own.map(|(a, b)| a * b).sum::<f64>();
            }
        }
    }
    out
}

/// The strain at a place of element `t`.
pub(crate) fn strain(mesh: &Mesh, t: usize, l: &[f64; 4], moved: &[V3]) -> Six {
    let mut out = [0.0; 6];
    for (g, n) in mesh.element(t).gradients(l).into_iter().zip(mesh.tets[t]) {
        for (b, u) in strains(g).iter().zip(moved[n as usize]) {
            out.iter_mut().zip(b).for_each(|(s, b)| *s += u * b);
        }
    }
    out
}

pub fn strained(model: &StrainedModel, stopped: Stopped) -> Result<StrainedState, CoupledError> {
    let mesh = &model.mesh;
    if model.free.len() != mesh.tets.len()
        || mesh
            .body
            .iter()
            .any(|b| *b as usize >= model.stiffness.len())
    {
        return Err(CoupledError::bad("the strains do not fit the bodies"));
    }
    let moved = Movements::new(mesh, &model.stands, false)?;
    let elements: Vec<Vec<u32>> = (0..mesh.tets.len()).map(|t| on(mesh, t).to_vec()).collect();
    let system = System::new(moved.of, moved.count, &elements)?;
    let mut numbers = system.numbers();
    let mut own = vec![0.0; 3 * mesh.nodes.len()];
    for (t, free) in model.free.iter().enumerate() {
        if t % 1024 == 0 && stopped() {
            return Err(CoupledError::Stopped);
        }
        let law = &model.stiffness[mesh.body[t] as usize];
        system.add(&mut numbers, &elements[t], &stiffness(mesh, t, law));
        // What would hold the free strain back pushes the nodes.
        let e = mesh.element(t);
        for l in &FOUR {
            let here: Six =
                std::array::from_fn(|k| free.iter().zip(l).map(|(f, l)| l * f[k]).sum());
            let pushed = times(law, &here);
            for (g, n) in e.gradients(l).into_iter().zip(mesh.tets[t]) {
                for (k, b) in strains(g).iter().enumerate() {
                    let work: f64 = b.iter().zip(&pushed).map(|(b, s)| b * s).sum();
                    own[3 * n as usize + k] += 0.25 * e.volume * work;
                }
            }
        }
    }
    let applied = forces(mesh, &model.loads)?;
    let all: Vec<f64> = own.iter().zip(&applied).map(|(a, b)| a + b).collect();
    let mut right = system.gathered(&all);
    right
        .iter_mut()
        .zip(&numbers.right)
        .for_each(|(r, n)| *r += n);
    let x = system
        .factor_real(&numbers.values, stopped)?
        .solve_real(&right)?;
    let x = system.spread(&x, true);
    let mut missing: Vec<f64> = all.iter().map(|f| -f).collect();
    for (t, on) in elements.iter().enumerate() {
        let law = &model.stiffness[mesh.body[t] as usize];
        for (row, a) in stiffness(mesh, t, law).chunks_exact(30).zip(on) {
            let sum: f64 = row.iter().zip(on).map(|(k, b)| k * x[*b as usize]).sum();
            missing[*a as usize] += sum;
        }
    }
    check_loose(&moved.loose, &missing, &applied)?;
    let moved: Vec<V3> = x.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect();
    let stress = (0..mesh.tets.len()).map(|t| {
        let law = &model.stiffness[mesh.body[t] as usize];
        std::array::from_fn(|k| {
            let own = strain(mesh, t, &CORNERS[k], &moved);
            times(law, &std::array::from_fn(|i| own[i] - model.free[t][k][i]))
        })
    });
    Ok(StrainedState {
        stress: stress.collect(),
        moved,
    })
}

/// The free strain of iron that gets longer by the part `along` along `flux`; its
/// volume stays.
pub fn along_flux(along: f64, flux: V3) -> Six {
    let size = kangal_field::vec3::norm(flux);
    if !(size > 0.0) {
        return [0.0; 6];
    }
    let n = flux.map(|v| v / size);
    std::array::from_fn(|k| {
        let (a, b) = crate::tensor::PAIRS[k];
        match a == b {
            true => 1.5 * along * (n[a] * n[b] - 1.0 / 3.0),
            // As an angle.
            false => 3.0 * along * n[a] * n[b],
        }
    })
}
