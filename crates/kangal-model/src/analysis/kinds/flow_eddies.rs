// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which equations tell of the turbulence of a flow, and what more they take in
//! (docs/design/flow-turbulence.md).

use super::flow::Flowing;
use super::flow_cells::FlowSection;
use super::flow_choices::{FlowHeat, Swirls};
use super::flow_onset::FlowOnset;
use super::flow_steps::FlowPace;
use serde::{Deserialize, Serialize};

/// The equations of the turbulence.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum FlowModel {
    /// Two equations, k and omega, with a limit to the shear stress.
    #[default]
    Usual,
    /// One equation, for bodies in a stream.
    Quick,
    /// Two equations with free factors.
    Tunable(FlowTuning),
    /// One equation for each of the six stresses, for strong swirl.
    Stresses,
    /// None: the large eddies are followed in time (docs/design/flow-large-eddies.md).
    Followed(FlowFollowed),
}

/// How large eddies are followed.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FlowFollowed {
    /// How far those smaller than a cell mix, over its size.
    pub small: f64,
    /// Of the eddies that enter: over which their speed goes together, mm; 0: as long as those
    /// of the averaged flow that is computed before.
    pub long: f64,
    /// Another one makes other eddies.
    pub seed: u32,
}

impl FlowFollowed {
    pub const USUAL: FlowFollowed = FlowFollowed {
        small: 0.325,
        long: 0.0,
        seed: 0,
    };
    pub const SMALL: [f64; 2] = [0.1, 0.6];
    pub const SEED: [u32; 2] = [0, 9999];

    fn is_usable(&self) -> bool {
        let [least, most] = FlowFollowed::SMALL;
        (least..=most).contains(&self.small) && self.long.is_finite() && self.long >= 0.0
    }
}

impl FlowModel {
    pub const ALL: [FlowModel; 5] = [
        FlowModel::Usual,
        FlowModel::Quick,
        FlowModel::Tunable(FlowTuning::USUAL),
        FlowModel::Stresses,
        FlowModel::Followed(FlowFollowed::USUAL),
    ];
    pub const KEYS: &'static [&'static str] = &[
        "ana_flow_model_usual",
        "ana_flow_model_quick",
        "ana_flow_model_tunable",
        "ana_flow_model_stresses",
        "ana_flow_model_followed",
    ];

    /// Its place in [`FlowModel::ALL`], whatever its factors.
    pub fn index(self) -> usize {
        match self {
            FlowModel::Usual => 0,
            FlowModel::Quick => 1,
            FlowModel::Tunable(_) => 2,
            FlowModel::Stresses => 3,
            FlowModel::Followed(_) => 4,
        }
    }
}

/// The free factors of [`FlowModel::Tunable`]. None changes the layer on an even wall.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FlowTuning {
    /// The larger, the sooner a flow leaves its wall.
    pub leaves: f64,
    /// Heat at walls where a flow comes back to them.
    pub wall_heat: f64,
    /// How strongly free layers mix.
    pub mixes: f64,
    /// How far that is taken back in round jets.
    pub jets: f64,
}

impl FlowTuning {
    pub const USUAL: FlowTuning = FlowTuning {
        leaves: 1.75,
        wall_heat: 0.5,
        mixes: 0.0,
        jets: 1.0,
    };
    /// Least and largest of each, in the order of the members.
    pub const RANGES: [[f64; 2]; 4] = [[0.7, 2.5], [-2.0, 2.0], [-0.2, 1.0], [0.0, 1.2]];

    pub fn values(&self) -> [f64; 4] {
        [self.leaves, self.wall_heat, self.mixes, self.jets]
    }

    pub fn values_mut(&mut self) -> [&mut f64; 4] {
        [
            &mut self.leaves,
            &mut self.wall_heat,
            &mut self.mixes,
            &mut self.jets,
        ]
    }
}

/// How the turbulence of a flow is told, where it has any.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FlowEddies {
    pub model: FlowModel,
    /// Swirl and bent walls damp it or feed it.
    pub bends: bool,
    /// It drives the flow into the corners of ducts.
    pub corners: bool,
    /// Warm layers over cold ones damp it.
    pub warm_layers: bool,
    /// The flow is computed again by other equations, to see how much hangs on them.
    pub compared: bool,
    /// Of bodies in a stream: where their layers turn turbulent.
    #[serde(default, skip_serializing_if = "is_at_once")]
    pub onset: FlowOnset,
}

fn is_at_once(onset: &FlowOnset) -> bool {
    *onset == FlowOnset::AtOnce
}

impl FlowEddies {
    pub(super) fn is_usable(&self) -> bool {
        if !self.onset.is_usable() {
            return false;
        }
        let t = match self.model {
            FlowModel::Tunable(t) => t,
            FlowModel::Followed(f) => return f.is_usable(),
            _ => return true,
        };
        let all = t.values().into_iter().zip(FlowTuning::RANGES);
        let mut all = all.map(|(v, [least, most])| (least..=most).contains(&v));
        all.all(|within| within)
    }
}

impl Flowing {
    /// Can it be turbulent?
    pub fn may_swirl(&self) -> bool {
        matches!(self.swirls, Swirls::Told | Swirls::Turbulent)
    }

    /// Bends, corners and warm layers, in this order: does each go with the rest that is
    /// chosen, or would its switch do nothing?
    pub fn takes_corrections(&self) -> [bool; 3] {
        let own = self.model_used();
        // Neither knows them: the stresses by themselves, eddies that are followed do not need
        // them.
        let single = matches!(own, FlowModel::Stresses | FlowModel::Followed(_));
        [
            !single,
            !single && !self.fast,
            !single && !self.fast && own != FlowModel::Quick && self.heat == FlowHeat::Rising,
        ]
    }

    /// Can its large eddies be followed? In space and in even steps, of one fluid that carries
    /// nothing.
    pub fn takes_followed(&self) -> bool {
        self.may_swirl()
            && self.time.is_some_and(|t| t.pace == FlowPace::Even)
            && self.heat == FlowHeat::None
            && !self.fast
            && self.section == FlowSection::Whole
            && self.carries.is_none()
            && self.grains.is_none()
            && self.gases.is_none()
            && !self.age
            && self.burns.is_none()
    }

    /// What tells of its turbulence: the usual equations where eddies cannot be followed.
    pub fn model_used(&self) -> FlowModel {
        match self.eddies.model {
            FlowModel::Followed(_) if !self.takes_followed() => FlowModel::Usual,
            own => own,
        }
    }

    /// Can other equations be asked beside its own?
    pub fn takes_comparing(&self) -> bool {
        self.time.is_none() && self.burns.is_none()
    }

    /// What of its settings of the turbulence counts.
    pub fn eddies_used(&self) -> FlowEddies {
        let own = self.eddies;
        let [bends, corners, warm_layers] = self.takes_corrections();
        FlowEddies {
            model: self.model_used(),
            bends: own.bends && bends,
            corners: own.corners && corners,
            warm_layers: own.warm_layers && warm_layers,
            compared: own.compared && self.takes_comparing(),
            onset: match self.takes_onset() {
                true => own.onset,
                false => FlowOnset::AtOnce,
            },
        }
    }
}
