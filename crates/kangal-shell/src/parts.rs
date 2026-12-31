// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the elements of a model need to know beyond their own corners.

use crate::layers::{Layers, Stiffness};
use crate::model::{Model, ShellError};
use crate::tri::LEAD;
use std::collections::BTreeSet;

#[derive(Clone, Debug)]
pub(crate) struct Parts {
    /// Of each set of layers.
    pub stiffness: Vec<Stiffness>,
    /// How far the turns at its corners lead the sides of each element with
    /// three corners. The sides of those with four stay straight; where both
    /// meet, the side is straight for both. Otherwise a gap would open and even
    /// strains would not be met.
    pub leads: Vec<[f64; 3]>,
}

impl Parts {
    pub fn new(model: &Model) -> Result<Parts, ShellError> {
        let side = |own: &[u32], k: usize| {
            let (a, b) = (own[k], own[(k + 1) % own.len()]);
            [a.min(b), a.max(b)]
        };
        let straight: BTreeSet<[u32; 2]> = (model.shells.iter())
            .map(|s| s.corners())
            .filter(|c| c.len() == 4)
            .flat_map(|c| (0..4).map(move |k| side(c, k)))
            .collect();
        let leads = model.shells.iter().map(|s| {
            let own = s.corners();
            [0, 1, 2].map(|k| {
                if straight.contains(&side(own, k)) {
                    0.0
                } else {
                    LEAD
                }
            })
        });
        let stiffness: Result<_, _> = model.layers.iter().map(Layers::stiffness).collect();
        Ok(Parts {
            leads: leads.collect(),
            stiffness: stiffness?,
        })
    }
}
