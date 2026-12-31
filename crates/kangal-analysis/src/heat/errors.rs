// SPDX-License-Identifier: AGPL-3.0-or-later
//! How wrong the flow of heat is in every element, for meshes made finer
//! where it is (docs/design/heat.md, "Finer meshes").

use crate::finer::together;
use crate::Meshed;
use kangal_fe::error::{estimate, gradient_flux, ErrorEstimate};
use kangal_heat::HeatMaterial;

/// Temperatures (K) that differ by less than this part of them are even: what
/// is left between them is rounding.
const EVEN: f64 = 1e-9;

/// The estimated error of the flux of each body at `moments` together, each
/// with the temperatures (K) at the nodes of all bodies. The energy of the
/// flux counts, so a moment in which much heat flows counts more. `None`: it
/// cannot be told.
pub fn heat_errors(
    materials: &[HeatMaterial],
    meshed: &[&Meshed],
    moments: &[&[f64]],
    stopped: &dyn Fn() -> bool,
) -> Option<Vec<ErrorEstimate>> {
    let count: usize = meshed.iter().map(|m| m.nodes()).sum();
    if materials.len() != meshed.len() || moments.iter().any(|t| t.len() != count) {
        return None;
    }
    let of = |kelvin: &&[f64]| {
        let mut rest: &[f64] = kelvin;
        let even = is_even(rest);
        let each = materials.iter().zip(meshed).map(|(material, on)| {
            let (own, others) = rest.split_at(on.nodes());
            rest = others;
            one(material, on, own, even, stopped)
        });
        each.collect::<Option<Vec<ErrorEstimate>>>()
    };
    let all: Option<Vec<Vec<ErrorEstimate>>> = moments.iter().map(of).collect();
    together(all?, false)
}

fn is_even(kelvin: &[f64]) -> bool {
    let first = kelvin.first().copied().unwrap_or(0.0);
    kelvin
        .iter()
        .all(|t| (t - first).abs() <= EVEN * first.abs())
}

/// One body; `even`: nothing flows anywhere.
fn one(
    material: &HeatMaterial,
    on: &Meshed,
    kelvin: &[f64],
    even: bool,
    stopped: &dyn Fn() -> bool,
) -> Option<ErrorEstimate> {
    let mesh = &*on.mesh;
    let law = &material.conductivity;
    let flux = gradient_flux(mesh, kelvin, 1, 3, |s, out| {
        if even {
            out.fill(0.0);
            return;
        }
        let (mut warm, mut at) = (0.0, [0.0; 3]);
        for (n, w) in s.nodes.iter().zip(s.shape) {
            let n = *n as usize;
            warm += w * kelvin[n];
            (at.iter_mut().zip(mesh.nodes[n])).for_each(|(a, x)| *a += w * x);
        }
        for (q, row) in out.iter_mut().zip(law.tensor(warm, at)) {
            let along = row.iter().zip(s.gradient[0]);
            *q = -along.map(|(k, g)| k * g).sum::<f64>();
        }
    });
    let block = mesh.blocks.first()?;
    let energy = |e: usize, q: &[f64]| {
        let n = block.element(e)[0] as usize;
        let k = law.tensor(kelvin[n], mesh.nodes[n]);
        let mean = (k[0][0] + k[1][1] + k[2][2]) / 3.0;
        q.iter().map(|q| q * q).sum::<f64>() / mean.max(f64::MIN_POSITIVE)
    };
    estimate(mesh, &flux.ok()?, &[], energy, stopped).ok()
}
