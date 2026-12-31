// SPDX-License-Identifier: AGPL-3.0-or-later
//! A laminate as the layers of a shell, and the state of a layer back from it
//! (docs/design/composites.md, "Interface to shells").

use kangal_composite::{Laminate, LayerState, Place, SectionLayer, Surroundings};
use kangal_shell::{Layer, Layers, Ply, Side};

/// From kg to t: a model in mm, N and MPa has its mass in tonnes.
const TONNE: f64 = 1e-3;

/// How a laminate lies on an element.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lying<'a> {
    /// From the first axis of the element to that of the laminate, radians.
    pub rosette: f64,
    /// How much the fibres of each layer lie off their direction there
    /// (draping), radians; empty for none.
    pub turned: &'a [f64],
    /// How far the middle of the thickness lies above the element.
    pub offset: f64,
}

/// The layers of an element. Their free strains are those of `around`.
pub fn layers(laminate: &Laminate, lying: &Lying, around: &Surroundings) -> Layers {
    let section = laminate.section(lying.rosette, lying.turned, around);
    Layers {
        layers: section.into_iter().map(layer).collect(),
        offset: lying.offset,
    }
}

/// How much each layer grows per kelvin along and across its fibres.
pub fn heat(laminate: &Laminate) -> Vec<[f64; 2]> {
    let own = laminate.layers().iter();
    own.map(|l| l.material.lamina.heat).collect()
}

fn layer(own: SectionLayer) -> Layer {
    Layer {
        thickness: own.thickness,
        ply: Ply {
            e1: own.e1,
            e2: own.e2,
            nu12: own.nu12,
            g12: own.g12,
            g13: own.g13,
            g23: own.g23,
            density: own.density * TONNE,
        },
        angle: own.angle,
        free: own.free,
    }
}

/// The states of all layers, bottom, middle and top of each, of the eight
/// strains of a place. `free`: the factor on the free strains, 1 as they are
/// and 0 for none. The failure criteria of the laminate take them.
pub fn states(
    laminate: &Laminate,
    layers: &Layers,
    strains: &[f64; 8],
    free: f64,
) -> Vec<LayerState> {
    let mut out = Vec::with_capacity(3 * layers.layers.len());
    for n in 0..layers.layers.len() {
        for place in Place::ALL {
            let side = match place {
                Place::Bottom => Side::Bottom,
                Place::Middle => Side::Middle,
                Place::Top => Side::Top,
            };
            let (strain, stress) = layers.in_layer(n, side, strains, free);
            let shear = layers.shear_in_layer(n, side, strains);
            out.push(laminate.state_from_shell(n, place, strain, stress, shear));
        }
    }
    out
}

#[cfg(test)]
#[path = "laminate_tests.rs"]
mod tests;
