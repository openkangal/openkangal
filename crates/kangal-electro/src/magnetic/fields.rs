// SPDX-License-Identifier: AGPL-3.0-or-later
//! What follows from the vector potential: the flux density, energies, and
//! the forces on bodies.

use super::equations::Equations;
use super::laws::Slope;
use super::potential::gradients;
use crate::electric::BodyForce;
use crate::ElectroError;
use kangal_field::vec3::{add, dot, V3};
use kangal_field::Bary;

/// In the middle of an element and at its corners.
pub(super) struct AtPlaces {
    pub flux: Vec<V3>,
    pub corner_flux: Vec<[V3; 4]>,
    /// The magnetic field in the middle, A/mm.
    pub field: Vec<V3>,
    pub slopes: Vec<Slope>,
}

pub(super) fn at_places(equations: &Equations, a: &[f64]) -> Result<AtPlaces, ElectroError> {
    let mesh = equations.model.mesh;
    let count = mesh.tets.len();
    let mut out = AtPlaces {
        flux: Vec::with_capacity(count),
        corner_flux: Vec::with_capacity(count),
        field: Vec::with_capacity(count),
        slopes: Vec::with_capacity(count),
    };
    for t in 0..count {
        let (g, _) = gradients(mesh, t)?;
        let at = |l: Bary| equations.flux_at(t, &g, &l, a);
        let corner = |k: usize| std::array::from_fn(|i| f64::from(u8::from(i == k)));
        let middle = at([0.25; 4]);
        let kept = equations.kept(t);
        let answer = equations.answer(t, middle, kept);
        out.field.push(answer.h);
        out.slopes.push(answer.slope);
        out.flux.push(middle);
        out.corner_flux.push(std::array::from_fn(|k| at(corner(k))));
    }
    Ok(out)
}

/// `∫ H dB` in each region, J; of a magnet counted from its remanence.
pub(super) fn energies(equations: &Equations, a: &[f64]) -> Result<Vec<f64>, ElectroError> {
    let model = equations.model;
    let mut out = vec![0.0; model.materials.len()];
    for t in 0..model.mesh.tets.len() {
        let region = model.mesh.region[t] as usize;
        let (g, volume) = gradients(model.mesh, t)?;
        let kept = equations.kept(t);
        for (l, w) in equations.rule() {
            let b = equations.flux_at(t, &g, l, a);
            out[region] += w * volume * equations.answer(t, b, kept).energy;
        }
    }
    Ok(out)
}

/// On each region, that of the room left at 0, by the virtual work of
/// `electric/forces.rs`: `F = -∫ (H (B grad g) - (H B - w) grad g)` over the
/// layer of elements around a body, `w` the energy there.
pub(super) fn forces(equations: &Equations, a: &[f64]) -> Result<Vec<BodyForce>, ElectroError> {
    let regions = equations.model.materials.len() as u32;
    let mut out = vec![BodyForce::default()];
    for r in 1..regions {
        out.push(force_on(equations, a, &|own| own == r)?);
    }
    Ok(out)
}

/// On the regions for which `is_own` holds, as one body.
pub(super) fn force_on(
    equations: &Equations,
    a: &[f64],
    is_own: &dyn Fn(u32) -> bool,
) -> Result<BodyForce, ElectroError> {
    let mesh = equations.model.mesh;
    let on = mesh.nodes_of(|t| is_own(mesh.region[t]));
    let share: Vec<f64> = on.iter().map(|on| f64::from(u8::from(*on))).collect();
    force_by(equations, a, &share)
}

/// The same with `g` as wanted, by node: the push on all where it is 1, and on
/// currents where it lies between by that part.
pub(super) fn force_by(
    equations: &Equations,
    a: &[f64],
    share: &[f64],
) -> Result<BodyForce, ElectroError> {
    let mesh = equations.model.mesh;
    let mut out = BodyForce::default();
    for (t, corners) in mesh.tets.iter().enumerate() {
        let own = corners.map(|v| share[v as usize]);
        if own.iter().all(|s| *s == own[0]) {
            continue;
        }
        let (g, volume) = gradients(mesh, t)?;
        let mut slope = [0.0; 3];
        for (s, g) in own.into_iter().zip(g) {
            add(&mut slope, s, g);
        }
        let kept = equations.kept(t);
        let tet = mesh.element(t, false);
        for (l, w) in equations.rule() {
            let b = equations.flux_at(t, &g, l, a);
            let answer = equations.answer(t, b, kept);
            let mut push = [0.0; 3];
            add(&mut push, -dot(b, slope), answer.h);
            add(&mut push, dot(answer.h, b) - answer.energy, slope);
            out.push(push.map(|p| w * volume * p), tet.place(l));
        }
    }
    Ok(out)
}
