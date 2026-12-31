// SPDX-License-Identifier: AGPL-3.0-or-later
//! What loads, temperature and moisture do to a laminate and its layers.

use crate::error::CompositeError;
use crate::laminate::{Laminate, Place, Placed};
use crate::matrix::times;
use crate::turn::{strain_to_laminate, strain_to_layer, stress_to_laminate};
use serde::{Deserialize, Serialize};

/// Per width of the laminate: N/mm and N·mm/mm, in the order `x y xy`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Loads {
    pub forces: [f64; 3],
    pub moments: [f64; 3],
}

impl Loads {
    pub fn forces(x: f64, y: f64, xy: f64) -> Loads {
        Loads {
            forces: [x, y, xy],
            ..Loads::default()
        }
    }

    pub fn moments(x: f64, y: f64, xy: f64) -> Loads {
        Loads {
            moments: [x, y, xy],
            ..Loads::default()
        }
    }
}

/// What makes the layers expand, against the state in which they are free of
/// stress (after curing: the temperature of the hardening, dry).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Surroundings {
    /// Kelvin above that state; cooling is negative.
    pub warmer: f64,
    /// Mass of water over dry mass.
    pub moisture: f64,
    /// The resin has shrunk as it hardened (`Lamina::shrink`).
    pub shrunk: bool,
}

impl Placed {
    /// The strain the layer would have alone, in its own axes.
    pub fn free_strain(&self, around: &Surroundings) -> [f64; 3] {
        let l = &self.material.lamina;
        let own = |i: usize| {
            let shrunk = if around.shrunk { l.shrink[i] } else { 0.0 };
            l.heat[i] * around.warmer + l.moisture[i] * around.moisture + shrunk
        };
        [own(0), own(1), 0.0]
    }

    /// The state at a height with this strain in the axes of the laminate.
    pub(crate) fn state(
        &self,
        layer: usize,
        place: Place,
        whole: [f64; 3],
        around: &Surroundings,
    ) -> LayerState {
        let strain = strain_to_layer(whole, self.radians());
        let free = self.free_strain(around);
        let carried = [0, 1, 2].map(|i| strain[i] - free[i]);
        LayerState {
            layer,
            place,
            z: place.height(self.z),
            strain,
            stress: times(&self.material.lamina.stiffness(), &carried),
            shear: [0.0; 2],
        }
    }
}

/// Strain and stress at a height of a layer, in its own axes `11 22 12`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LayerState {
    pub layer: usize,
    pub place: Place,
    pub z: f64,
    /// As it is seen, with the free expansion in it.
    pub strain: [f64; 3],
    pub stress: [f64; 3],
    /// Between the layers, `13 23`. A plate at one place has none: it comes
    /// from the shell.
    pub shear: [f64; 2],
}

impl LayerState {
    /// The stress in the axes of the laminate.
    pub fn stress_in_laminate(&self, laminate: &Laminate) -> [f64; 3] {
        stress_to_laminate(self.stress, laminate.layers()[self.layer].radians())
    }
}

/// The deformation of a laminate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Response {
    /// Of the middle plane, `x y xy`.
    pub strain: [f64; 3],
    pub curvature: [f64; 3],
}

impl Response {
    pub(crate) fn of(e: [f64; 6]) -> Response {
        Response {
            strain: [e[0], e[1], e[2]],
            curvature: [e[3], e[4], e[5]],
        }
    }

    pub fn strain_at(&self, z: f64) -> [f64; 3] {
        [0, 1, 2].map(|i| self.strain[i] + z * self.curvature[i])
    }

    /// The height between the lowest and the highest place of a plate `length`
    /// by `width` that is free to bend, `x` along the length.
    pub fn rise(&self, length: f64, width: f64) -> f64 {
        let [kx, ky, kxy] = self.curvature;
        let (mut low, mut high) = (0.0f64, 0.0f64);
        for x in [-0.5 * length, 0.0, 0.5 * length] {
            for y in [-0.5 * width, 0.0, 0.5 * width] {
                let w = -0.5 * (kx * x * x + ky * y * y + kxy * x * y);
                low = low.min(w);
                high = high.max(w);
            }
        }
        high - low
    }
}

impl Laminate {
    /// The forces and moments that would hold back all free expansion.
    pub fn free_loads(&self, around: &Surroundings) -> [f64; 6] {
        let mut out = [0.0; 6];
        for l in &self.layers()[..] {
            let free = strain_to_laminate(l.free_strain(around), l.radians());
            let held = times(&l.turned_stiffness(), &free);
            let mid = Place::Middle.height(l.z);
            for i in 0..3 {
                out[i] += held[i] * l.thickness();
                out[3 + i] += held[i] * l.thickness() * mid;
            }
        }
        out
    }

    pub fn response(
        &self,
        loads: &Loads,
        around: &Surroundings,
    ) -> Result<Response, CompositeError> {
        let soft = self.stiffness().compliance(self.thickness())?;
        let mut all = self.free_loads(around);
        for i in 0..3 {
            all[i] += loads.forces[i];
            all[3 + i] += loads.moments[i];
        }
        Ok(Response::of(times(&soft, &all)))
    }

    /// Every layer at its lower side, middle and upper side, from the bottom up.
    pub fn states(&self, response: &Response, around: &Surroundings) -> Vec<LayerState> {
        let mut out = Vec::with_capacity(3 * self.layers().len());
        for (n, l) in self.layers().iter().enumerate() {
            for place in Place::ALL {
                let whole = response.strain_at(place.height(l.z));
                out.push(l.state(n, place, whole, around));
            }
        }
        out
    }
}
