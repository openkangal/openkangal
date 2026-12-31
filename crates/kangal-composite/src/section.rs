// SPDX-License-Identifier: AGPL-3.0-or-later
//! What goes to the elements of a shell and what comes back
//! (docs/design/composites.md, "Interface to shells").
//!
//! Plain numbers only, so that the crate of the shells and this one need not
//! know each other.

use crate::laminate::{Laminate, Place};
use crate::response::{LayerState, Surroundings};

/// One layer of the section of an element, from the bottom up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SectionLayer {
    pub thickness: f64,
    pub e1: f64,
    pub e2: f64,
    pub nu12: f64,
    pub g12: f64,
    pub g13: f64,
    pub g23: f64,
    /// kg/mm³.
    pub density: f64,
    /// From the first axis of the element to the fibres, radians, anticlockwise
    /// about the normal of the element.
    pub angle: f64,
    /// The strain it would have alone, in its own axes `11 22 12`.
    pub free: [f64; 3],
}

impl Laminate {
    /// The layers for an element. `rosette`: from the first axis of the element
    /// to that of the laminate, radians. `turned`: how much the fibres of each
    /// layer lie off their direction there (draping), radians; empty for none.
    pub fn section(
        &self,
        rosette: f64,
        turned: &[f64],
        around: &Surroundings,
    ) -> Vec<SectionLayer> {
        let layers = self.layers().iter().enumerate();
        layers
            .map(|(n, l)| {
                let own = &l.material.lamina;
                SectionLayer {
                    thickness: l.thickness(),
                    e1: own.e1,
                    e2: own.e2,
                    nu12: own.nu12,
                    g12: own.g12,
                    g13: own.g13,
                    g23: own.g23,
                    density: l.material.density,
                    angle: rosette + l.radians() + turned.get(n).copied().unwrap_or(0.0),
                    free: l.free_strain(around),
                }
            })
            .collect()
    }

    /// The state of a layer from what a shell returns: strain and stress in the
    /// axes of the layer, and the shear stress between layers `13 23` there.
    pub fn state_from_shell(
        &self,
        layer: usize,
        place: Place,
        strain: [f64; 3],
        stress: [f64; 3],
        shear: [f64; 2],
    ) -> LayerState {
        LayerState {
            layer,
            place,
            z: place.height(self.layers()[layer].z),
            strain,
            stress,
            shear,
        }
    }
}
