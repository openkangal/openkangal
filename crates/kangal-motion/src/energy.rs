// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the energy is: what goes in must be found again.

use crate::acceleration::Answer;
use crate::state::{turned_inertia, State};
use crate::system::System;

/// The energies at one moment. Without error the sum of the first three and
/// `lost`, less `given`, stays the same.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Energy {
    /// Of the motion.
    pub moving: f64,
    /// Of the height, against the start.
    pub lifted: f64,
    /// In springs, stops, contacts and bodies that bend.
    pub stored: f64,
    /// Brought in by drives and forces from outside since the start.
    pub given: f64,
    /// Taken by friction, dampers and blows since the start.
    pub lost: f64,
}

impl Energy {
    pub(crate) fn of(sys: &System, s: &State, a: &Answer, [given, lost]: [f64; 2]) -> Energy {
        let mut out = Energy {
            stored: a.gathered.flow.stored,
            given,
            lost,
            ..Energy::default()
        };
        for (i, b) in sys
            .model
            .bodies
            .iter()
            .enumerate()
            .filter(|(_, b)| b.is_free())
        {
            let v = &s.speeds[i];
            out.moving += 0.5 * b.mass * v.along.length_squared();
            if b.bends.is_none() {
                let spin = turned_inertia(&b.inertia, &s.places[i]) * v.turning;
                out.moving += 0.5 * v.turning.dot(spin);
            }
            out.lifted -= b.mass * sys.model.gravity.dot(s.places[i].at - sys.centres[i]);
        }
        let [moving, stored, _] = sys.bending_energy(s);
        out.moving += moving;
        out.stored += stored;
        out
    }

    /// What stays the same.
    pub fn balance(&self) -> f64 {
        self.moving + self.lifted + self.stored + self.lost - self.given
    }
}

/// The largest change of the balance over `all`, as a part of the largest
/// energy that moved about.
pub(crate) fn imbalance(all: &[Energy]) -> f64 {
    let Some(first) = all.first() else {
        return 0.0;
    };
    let mut off: f64 = 0.0;
    let mut most: f64 = 0.0;
    for e in all {
        off = kangal_field::larger(off, (e.balance() - first.balance()).abs());
        let sizes = [
            e.moving,
            (e.lifted - first.lifted).abs(),
            e.stored,
            e.given.abs(),
            e.lost.abs(),
        ];
        most = sizes.into_iter().fold(most, kangal_field::larger);
    }
    if off == 0.0 {
        0.0
    } else {
        off / most
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn energy_that_is_no_number_does_not_balance() {
        let at = |moving: f64| Energy {
            moving,
            ..Energy::default()
        };
        assert_eq!(imbalance(&[at(0.0), at(0.0)]), 0.0);
        assert_eq!(imbalance(&[at(1.0), at(2.0)]), 0.5);
        assert!(imbalance(&[at(1.0), at(f64::NAN), at(1.0)]).is_nan());
    }
}
