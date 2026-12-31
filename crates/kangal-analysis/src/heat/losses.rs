// SPDX-License-Identifier: AGPL-3.0-or-later
//! Losses computed on another mesh, as of an alternating field, as heat at
//! the nodes of the bodies (docs/design/heat.md, "Heat from losses").

use super::input::HeatSource;
use crate::{AnalysisError, Meshed};
use kangal_field::{ElementType, FieldKind, LoadMap, Mesh, PlacedHeat};
use kangal_heat::Strength;

/// Losses in the tetrahedra of a mesh of their own, which may also fill what
/// is around the bodies.
#[derive(Clone, Copy, Debug)]
pub struct Losses<'a> {
    pub mesh: &'a Mesh,
    /// W/mm³, of each element of its first block.
    pub density: &'a [f64],
    /// The number of the body each element is in; `None`: outside of all,
    /// whose losses warm no body.
    pub body: &'a [Option<usize>],
}

/// Places in a tetrahedron that each stand for a quarter of it.
const NEAR: f64 = 0.585_410_196_624_968_5;
const FAR: f64 = 0.138_196_601_125_010_5;

/// How far outside the mesh of the heat a place may lie, in sizes of its
/// elements: both follow the same faces, each with its own corners.
const REACH: f64 = 0.5;

/// `losses` as a source at the nodes of the bodies meshed as `on`. Every
/// body gets exactly the heat it has in the other mesh; losses that lie too
/// far outside its mesh are refused, not dropped.
pub fn heat_from_losses(
    name: &str,
    losses: &Losses,
    on: &[&Meshed],
) -> Result<HeatSource, AnalysisError> {
    const BAD: AnalysisError = AnalysisError::BadInput("the losses");
    let [block, ..] = losses.mesh.blocks.as_slice() else {
        return Err(BAD);
    };
    let tets = matches!(block.ty, ElementType::Tet4 | ElementType::Tet10);
    let count = losses.mesh.element_count();
    if !tets || losses.density.len() != count || losses.body.len() != count {
        return Err(BAD);
    }
    if losses.body.iter().flatten().any(|b| *b >= on.len()) {
        return Err(BAD);
    }
    let mut all = Vec::with_capacity(on.len());
    for (b, meshed) in on.iter().enumerate() {
        let mut places = Vec::new();
        let mut heat = Vec::new();
        for (e, density) in losses.density.iter().enumerate() {
            if losses.body[e] != Some(b) || *density == 0.0 {
                continue;
            }
            let conn = block.element(e);
            let corners = [0, 1, 2, 3].map(|i| losses.mesh.nodes[conn[i] as usize]);
            // W to mW, a quarter for each place.
            let part = 1e3 * density * volume(&corners) / 4.0;
            for own in 0..4 {
                let share = |i| if i == own { NEAR } else { FAR };
                let along = |axis| (0..4).map(|i| share(i) * corners[i][axis]).sum();
                places.push([along(0), along(1), along(2)]);
                heat.push(part);
            }
        }
        all.push(at_nodes(name, &places, &heat, meshed)?);
    }
    Ok(source(name, on, all))
}

/// `heat`, `factor` times, as a source at the nodes of the bodies meshed as
/// `on`. Every body gets exactly what is said of it.
pub fn heat_from_places(
    name: &str,
    heat: &PlacedHeat,
    factor: f64,
    on: &[&Meshed],
) -> Result<HeatSource, AnalysisError> {
    if !heat.is_sound() || !factor.is_finite() {
        return Err(AnalysisError::BadInput("the losses"));
    }
    if heat.body.iter().any(|b| *b as usize >= on.len()) {
        let why = format!("{name}: it is about other bodies; compute it again");
        return Err(AnalysisError::Condition(why));
    }
    let of = |(b, meshed): (usize, &&Meshed)| {
        let own = || (0..heat.body.len()).filter(|i| heat.body[*i] as usize == b);
        let places: Vec<_> = own().map(|i| heat.at[i]).collect();
        // W to mW.
        let own: Vec<f64> = own().map(|i| 1e3 * factor * heat.heat[i]).collect();
        at_nodes(name, &places, &own, meshed)
    };
    let all = on.iter().enumerate().map(of).collect::<Result<_, _>>()?;
    Ok(source(name, on, all))
}

fn source(name: &str, on: &[&Meshed], all: Vec<Vec<f64>>) -> HeatSource {
    HeatSource {
        name: name.to_owned(),
        bodies: (0..on.len()).collect(),
        strength: Strength::AtNodes(all),
    }
}

/// `heat` (mW) at `places` as heat at the nodes of a body.
fn at_nodes(
    name: &str,
    places: &[[f64; 3]],
    heat: &[f64],
    meshed: &Meshed,
) -> Result<Vec<f64>, AnalysisError> {
    if places.is_empty() {
        return Ok(vec![0.0; meshed.nodes()]);
    }
    let refused = |e: kangal_field::MapError| {
        AnalysisError::Condition(format!(
            "{name}: the losses do not fit the mesh of the heat: {e}"
        ))
    };
    let size = (meshed.volume() / meshed.elements().max(1) as f64).cbrt();
    let map = LoadMap::new(places, &meshed.mesh, REACH * size).map_err(refused)?;
    let mapped = map.apply(FieldKind::Scalar, heat).map_err(refused)?;
    mapped.complete().map_err(refused)
}

fn volume(c: &[[f64; 3]; 4]) -> f64 {
    let [a, b, d] = [1, 2, 3].map(|i| [0, 1, 2].map(|k| c[i][k] - c[0][k]));
    let cross = [
        b[1] * d[2] - b[2] * d[1],
        b[2] * d[0] - b[0] * d[2],
        b[0] * d[1] - b[1] * d[0],
    ];
    (a[0] * cross[0] + a[1] * cross[1] + a[2] * cross[2]).abs() / 6.0
}
