// SPDX-License-Identifier: AGPL-3.0-or-later
//! A fuel cell along its channels: hydrogen and air run beside each other the same way and get
//! poorer, one voltage holds for the whole plate, and the current is larger where the air is
//! still fresh.

use super::{GasCell, Place};
use crate::BatteryError;

/// Pieces of a channel.
pub const PIECES: usize = 20;
const ROUNDS: usize = 200;

/// The gas that enters, over the gas the mean current takes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fed {
    pub hydrogen: f64,
    pub air: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Along {
    pub voltage: f64,
    /// Of each piece from the inlet on, A/cm².
    pub currents: Vec<f64>,
    /// Oxygen in the dry air at the end of each piece.
    pub oxygen: Vec<f64>,
}

/// The pieces at a voltage, from the inlet on. Gases are counted over what the mean current
/// takes in the whole channel.
fn pieces(
    cell: &GasCell,
    place: &Place,
    fed: Fed,
    mean: f64,
    voltage: f64,
) -> Result<Along, BatteryError> {
    let mut oxygen = fed.air;
    // Whatever else is in the air goes through.
    let rest = fed.air * (1.0 - place.oxygen) / place.oxygen;
    let mut out = Along {
        voltage,
        currents: Vec::with_capacity(PIECES),
        oxygen: Vec::with_capacity(PIECES),
    };
    for _ in 0..PIECES {
        let takes = |current: f64| current / (mean * PIECES as f64);
        // With the oxygen in the middle of the piece.
        let off = |current: f64| -> Result<f64, BatteryError> {
            let middle = oxygen - 0.5 * takes(current);
            if middle <= 0.0 {
                return Ok(f64::NEG_INFINITY);
            }
            let share = middle / (middle + rest);
            let here = Place {
                oxygen: share,
                ..*place
            };
            let own = GasCell {
                // It follows as fast as there is oxygen.
                most: cell.most.map(|m| m * share / place.oxygen),
                ..*cell
            };
            let parts = own.parts(&here, current)?;
            Ok(parts.map_or(f64::NEG_INFINITY, |p| p.gives() - voltage))
        };
        let mut low = 0.0;
        // Not more than there is.
        let mut high = oxygen * mean * PIECES as f64;
        if off(low)? > 0.0 {
            for _ in 0..ROUNDS {
                let middle = 0.5 * (low + high);
                match off(middle)? > 0.0 {
                    true => low = middle,
                    false => high = middle,
                }
            }
        }
        oxygen -= takes(low);
        out.currents.push(low);
        out.oxygen.push(oxygen / (oxygen + rest));
    }
    Ok(out)
}

/// The cell at the `mean` current, A/cm². The hydrogen is taken as pure: its pressure stays, so
/// that only its amount has to do.
pub fn along(cell: &GasCell, place: &Place, fed: Fed, mean: f64) -> Result<Along, BatteryError> {
    cell.check()?;
    place.check()?;
    if !(mean > 0.0 && mean.is_finite()) {
        return BatteryError::input("The current has no usable value.");
    }
    if !(fed.hydrogen >= 1.0 && fed.air >= 1.0 && (fed.hydrogen + fed.air).is_finite()) {
        return BatteryError::input("Less gas enters than the current takes.");
    }
    let (mut low, mut high) = (0.0, place.without_loss());
    let mut out = None;
    for _ in 0..60 {
        let voltage = 0.5 * (low + high);
        let own = pieces(cell, place, fed, mean, voltage)?;
        // A lower voltage gives more current.
        let got = own.currents.iter().sum::<f64>() / PIECES as f64;
        match got > mean {
            true => low = voltage,
            false => high = voltage,
        }
        out = Some((own, got));
    }
    match out {
        Some((own, got)) if (got / mean - 1.0).abs() < 1e-6 => Ok(own),
        _ => Err(BatteryError::Outside(
            "The cell cannot give this current: the oxygen does not follow, or too little air \
             enters."
                .to_owned(),
        )),
    }
}
