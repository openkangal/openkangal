// SPDX-License-Identifier: AGPL-3.0-or-later
//! The computed antenna many times over in rows and columns
//! (docs/design/waves.md, "Rows of antennas").

use kangal_waves::far::{
    array_factor, array_pattern, directions, ArrayPattern, FarField, Lattice, Pattern,
};
use std::f64::consts::{PI, TAU};

/// Steps around in a cut: beams of rows are narrow.
const AROUND: usize = 1440;

#[derive(Clone, Debug, PartialEq)]
pub struct AntennaRows {
    pub pattern: ArrayPattern,
    /// Over an antenna that sends evenly everywhere, of the power taken in.
    pub gain: f64,
    /// Gain by angle in the plane through Z and the strongest direction, from
    /// Z (rad).
    pub cut: Vec<[f64; 2]>,
}

impl AntennaRows {
    /// `efficiency`: of one antenna.
    pub(super) fn of(
        far: &FarField,
        one: &Pattern,
        lattice: &Lattice,
        efficiency: f64,
    ) -> AntennaRows {
        let found = array_pattern(far, one, lattice);
        let gain = efficiency * found.directivity;
        let [theta, phi] = found.strongest;
        let at = |theta: f64, phi: f64| {
            let ray = directions(theta, phi)[0];
            far.intensity(ray) * array_factor(lattice, far.wave_number, ray)
        };
        let most = at(theta, phi);
        let cut = (0..=AROUND).map(|i| {
            let angle = TAU * i as f64 / AROUND as f64 - PI;
            let side = if angle < 0.0 { phi + PI } else { phi };
            [angle, gain * at(angle.abs(), side) / most]
        });
        AntennaRows {
            gain,
            cut: cut.collect(),
            pattern: found,
        }
    }
}
