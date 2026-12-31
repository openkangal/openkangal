// SPDX-License-Identifier: AGPL-3.0-or-later
//! All usual criteria on the same stresses. No one of them is the truth, and
//! the smallest of them is not either: side by side they show where the layers
//! are judged alike and where not. One that lacks a strength says so.

use super::{Criterion, LayerReserve};
use crate::error::CompositeError;
use crate::laminate::Laminate;
use crate::response::{LayerState, Loads, Surroundings};

/// What one criterion says of a laminate.
#[derive(Clone, Debug, PartialEq)]
pub struct ByCriterion {
    pub criterion: Criterion,
    /// The layer that fails first and the criterion it was judged by, which is
    /// another one where this one does not fit the layer. The reason when it
    /// cannot be judged.
    pub found: Result<Option<(LayerReserve, Criterion)>, CompositeError>,
}

/// The critical layer by each of the usual criteria, from states as
/// [`Laminate::reserves_of`] takes them.
pub fn critical_of_all(
    laminate: &Laminate,
    constant: &[LayerState],
    grown: &[LayerState],
) -> Vec<ByCriterion> {
    let by = |criterion: Criterion| {
        let verdict = laminate.reserves_of(constant, grown, criterion);
        let found = verdict.map(|v| {
            v.critical().map(|own| {
                let kind = laminate.layers()[own.layer].material.kind;
                (*own, criterion.fitting(kind))
            })
        });
        ByCriterion { criterion, found }
    };
    Criterion::USUAL.into_iter().map(by).collect()
}

impl Laminate {
    /// What every criterion says of `loads` that grow in `around`.
    pub fn by_all(
        &self,
        loads: &Loads,
        around: &Surroundings,
    ) -> Result<Vec<ByCriterion>, CompositeError> {
        let dry = Surroundings::default();
        let grown = self.states(&self.response(loads, &dry)?, &dry);
        let constant = self.states(&self.response(&Loads::default(), around)?, around);
        Ok(critical_of_all(self, &constant, &grown))
    }
}
