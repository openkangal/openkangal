// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the layers on bodies in a stream turn turbulent (docs/design/flow-onset.md).

use super::flow::Flowing;
use super::flow_eddies::FlowModel;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum FlowOnset {
    /// At the front edge.
    #[default]
    AtOnce,
    /// So far behind the foremost place of the bodies, mm.
    Behind(f64),
    /// Found, by two equations more.
    Found(FlowStir),
    /// Found, by one equation more.
    FoundInPlace(FlowStir),
}

/// How stirred a stream arrives at the bodies.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FlowStir {
    /// How much its speed goes up and down, % of the speed.
    pub percent: f64,
    /// The viscosity its eddies add over that of the fluid.
    pub ratio: f64,
}

impl FlowStir {
    /// Open air and good wind tunnels.
    pub const USUAL: FlowStir = FlowStir {
        percent: 0.1,
        ratio: 10.0,
    };
    pub const MOST: f64 = 50.0;

    fn is_usable(&self) -> bool {
        self.percent > 0.0
            && self.percent <= FlowStir::MOST
            && self.ratio > 0.0
            && self.ratio.is_finite()
    }
}

impl FlowOnset {
    pub const KEYS: &'static [&'static str] = &[
        "ana_flow_onset_at_once",
        "ana_flow_onset_behind",
        "ana_flow_onset_found",
        "ana_flow_onset_in_place",
    ];

    pub fn index(self) -> usize {
        match self {
            FlowOnset::AtOnce => 0,
            FlowOnset::Behind(_) => 1,
            FlowOnset::Found(_) => 2,
            FlowOnset::FoundInPlace(_) => 3,
        }
    }

    /// The usual one of each kind.
    pub fn of_index(index: usize) -> FlowOnset {
        match index {
            1 => FlowOnset::Behind(10.0),
            2 => FlowOnset::Found(FlowStir::USUAL),
            3 => FlowOnset::FoundInPlace(FlowStir::USUAL),
            _ => FlowOnset::AtOnce,
        }
    }

    pub(super) fn is_usable(&self) -> bool {
        match self {
            FlowOnset::AtOnce => true,
            FlowOnset::Behind(at) => at.is_finite() && *at >= 0.0,
            FlowOnset::Found(s) | FlowOnset::FoundInPlace(s) => s.is_usable(),
        }
    }
}

impl Flowing {
    /// Around bodies: can it be asked where their layers turn turbulent? They need the usual
    /// equations and thin cells, which some flows are not computed with.
    pub fn takes_onset(&self) -> bool {
        self.may_swirl()
            && self.model_used() == FlowModel::Usual
            && !self.fast
            && !self.warms_solid()
            && self.burns.is_none()
    }
}
