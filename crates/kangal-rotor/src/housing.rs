// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the bearings of a rotor stand on, when it moves too
//! (docs/design/rotor-dynamics.md, "On its housing").
//!
//! With `r` the unknowns of the shaft and `h` those of the housing a bearing
//! sees `d = N r - H h`: the forces of its stiffness and damping go to both.
//! The housing stands still, so it has no gyroscopic part and need not be
//! round.

use crate::{Rotor, RotorError};

/// A housing brought down to its bearings and a few motions. Tables are
/// symmetric, row by row over its unknowns.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Housing {
    pub stiffness: Vec<f64>,
    pub damping: Vec<f64>,
    pub mass: Vec<f64>,
    /// For each bearing how its seat moves with the unknowns: along `x` and
    /// `y`, then the slope along the axis of its way in `x` and in `y`.
    pub seats: Vec<[Vec<f64>; 4]>,
}

impl Housing {
    /// The number of its unknowns.
    pub fn size(&self) -> usize {
        (self.mass.len() as f64).sqrt().round() as usize
    }

    pub(crate) fn check(&self, bearings: usize) -> Result<(), RotorError> {
        const BAD: RotorError = RotorError::BadValue("the housing under the bearings");
        let n = self.size();
        let tables = [&self.stiffness, &self.damping, &self.mass];
        let square = tables.iter().all(|t| t.len() == n * n);
        let sound = tables.iter().all(|t| t.iter().all(|v| v.is_finite()));
        let seat = |s: &[Vec<f64>; 4]| {
            s.iter()
                .all(|r| r.len() == n && r.iter().all(|v| v.is_finite()))
        };
        let seats = self.seats.len() == bearings && self.seats.iter().all(seat);
        if n == 0 || !(square && sound && seats) {
            return Err(BAD);
        }
        Ok(())
    }
}

impl Rotor {
    /// How bearing `b` sees the unknowns: the way of the shaft in it along
    /// `x` and `y`, then its slope in both, less those of its seat.
    pub(crate) fn seen(&self, b: usize) -> [Vec<(usize, f64)>; 4] {
        let plane = self.plane();
        let at = 2 * self.bearings[b].station;
        let own = [at, plane + at, at + 1, plane + at + 1];
        std::array::from_fn(|k| {
            let mut row = vec![(own[k], 1.0)];
            if let Some(h) = &self.housing {
                let seat = h.seats[b][k].iter().enumerate();
                let seat = seat.filter(|(_, v)| **v != 0.0);
                row.extend(seat.map(|(i, v)| (2 * plane + i, -v)));
            }
            row
        })
    }
}
