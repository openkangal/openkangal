// SPDX-License-Identifier: AGPL-3.0-or-later
//! Dry air at the pressure of the sea, 100 to 2000 K. Worked out from
//! published equations, both free to read at the standard reference data
//! of the American institute of standards (srd.nist.gov/jpcrdreprint):
//!
//! - conductivity and viscosity: equations 3 and 5 of Kadoya, Matsunaga
//!   and Nagashima, J. Phys. Chem. Ref. Data 14 (1985) 947, for 85 to
//!   2000 K; the viscosity is known there to 2 %;
//! - density and heat capacity: the 0.101325 MPa table of Lemmon, Jacobsen,
//!   Penoncello and Friend, J. Phys. Chem. Ref. Data 29 (2000) 331, for
//!   60 to 2000 K.
//!
//! The diffusivity is the conductivity over density and heat capacity.

use crate::curve::Curve;
use crate::natural::Fluid;

/// K, mW/(m·K), mm²/s (kinematic viscosity), mm²/s (diffusivity).
const AIR: [[f64; 4]; 24] = [
    [100.0, 9.406, 1.971, 2.508],
    [120.0, 11.335, 2.837, 3.723],
    [140.0, 13.177, 3.830, 5.113],
    [160.0, 14.948, 4.949, 6.671],
    [180.0, 16.672, 6.187, 8.404],
    [200.0, 18.357, 7.537, 10.307],
    [220.0, 20.006, 8.992, 12.373],
    [250.0, 22.409, 11.364, 15.766],
    [280.0, 24.730, 13.947, 19.495],
    [300.0, 26.232, 15.780, 22.147],
    [350.0, 29.845, 20.733, 29.325],
    [400.0, 33.276, 26.183, 37.183],
    [450.0, 36.557, 32.099, 45.648],
    [500.0, 39.713, 38.458, 54.640],
    [600.0, 45.733, 52.426, 73.974],
    [700.0, 51.464, 67.958, 94.965],
    [800.0, 56.991, 84.961, 117.615],
    [900.0, 62.367, 103.360, 141.900],
    [1000.0, 67.631, 123.086, 167.965],
    [1200.0, 77.917, 166.339, 225.580],
    [1400.0, 87.982, 214.381, 290.749],
    [1600.0, 97.900, 266.971, 363.684],
    [1800.0, 107.716, 323.879, 444.254],
    [2000.0, 117.458, 384.953, 532.470],
];

fn column(k: usize, scale: f64) -> Curve {
    let at = AIR.map(|row| row[0]);
    Curve::through(&at, &AIR.map(|row| scale * row[k]))
}

impl Curve {
    /// The conductivity of still air at the pressure of the sea, mW/(mm·K),
    /// from 100 to 2000 K.
    pub fn air() -> Curve {
        column(1, 1e-3)
    }
}

impl Fluid {
    /// Air at the pressure of the sea, from 100 to 2000 K.
    pub fn air() -> Fluid {
        Fluid {
            conductivity: Curve::air(),
            viscosity: column(2, 1.0),
            diffusivity: column(3, 1.0),
            expansion: None,
        }
    }
}
