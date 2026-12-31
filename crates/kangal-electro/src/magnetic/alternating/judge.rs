// SPDX-License-Identifier: AGPL-3.0-or-later
//! Are the elements small enough for the skin the current runs in?

use super::model::AlternatingModel;
use super::result::AlternatingState;
use crate::{ElectroMesh, MU_0};
use kangal_field::vec3::{add, cross, dot, norm, V3};
use std::f64::consts::TAU;

/// How deep a field gets into metal until it is 1/e of that at its face, mm:
/// `√(2 / ω μ σ)`.
pub fn skin_depth(frequency: f64, permeability: f64, conductivity: f64) -> f64 {
    (2.0 / (TAU * frequency * MU_0 * permeability * conductivity)).sqrt()
}

/// The elements of solid metal against its skin, weighted by their heat: what
/// makes no heat needs no small elements. Only their size across the skin
/// counts: flat ones that lie along the faces follow it as well as small ones.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkinMesh {
    /// mm.
    pub depth: f64,
    /// How far an element reaches across the skin, mm.
    pub size: f64,
    /// The size over the depth.
    pub ratio: f64,
}

/// How far element `t` reaches the way the energy that heats it flows,
/// `Re (E × H*)`, which is the way the current falls off; the mean length of
/// its edges where none flows.
fn across(mesh: &ElectroMesh, state: &AlternatingState, t: usize) -> f64 {
    let mut way = [0.0; 3];
    for (j, b) in state.current[t].iter().zip(&state.flux[t]) {
        add(&mut way, 1.0, cross(*j, *b));
    }
    let size = norm(way);
    if !(size > 0.0) {
        return mesh.size(t);
    }
    let along = |v: u32| {
        let p: V3 = mesh.nodes[v as usize];
        dot(p, way) / size
    };
    let places = mesh.tets[t].map(along);
    let high = places.into_iter().fold(f64::MIN, f64::max);
    high - places.into_iter().fold(f64::MAX, f64::min)
}

/// Of each region; `None` where no heat is made in solid metal.
pub fn skins(model: &AlternatingModel, state: &AlternatingState) -> Vec<Option<SkinMesh>> {
    let mut sums = vec![[0.0; 4]; model.materials.len()];
    for (t, heat) in state.heat.iter().enumerate() {
        let region = model.mesh.region[t] as usize;
        let conductivity = model.inside(model.mesh.region[t]);
        if conductivity == 0.0 {
            continue;
        }
        let weight = heat * model.mesh.volume(t);
        let depth = skin_depth(model.frequency, state.permeability[t], conductivity);
        let size = across(model.mesh, state, t);
        for (sum, v) in sums[region]
            .iter_mut()
            .zip([1.0, depth, size, size / depth])
        {
            *sum += weight * v;
        }
    }
    let mean = |[all, depth, size, ratio]: [f64; 4]| {
        (all > 0.0).then(|| SkinMesh {
            depth: depth / all,
            size: size / all,
            ratio: ratio / all,
        })
    };
    sums.into_iter().map(mean).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 9.35 mm in copper with 58 MS/m at 50 Hz.
    #[test]
    fn copper_at_the_mains_has_a_skin_of_nine_millimetres() {
        let depth = skin_depth(50.0, 1.0, 5.8e4);
        assert!((depth - 9.346).abs() < 1e-3, "{depth}");
        // Four times the frequency, half the skin.
        assert!((depth / skin_depth(200.0, 1.0, 5.8e4) - 2.0).abs() < 1e-12);
    }
}
