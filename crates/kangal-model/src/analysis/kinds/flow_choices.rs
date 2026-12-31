// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is chosen of a flow of either kind: how it swirls, its heat, its cells.

use serde::{Deserialize, Serialize};

/// Does the flow swirl?
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Swirls {
    /// Told by its Reynolds number.
    #[default]
    Told,
    Laminar,
    Turbulent,
    /// It has no friction at all.
    Frictionless,
}

impl Swirls {
    pub const ALL: [Swirls; 4] = [
        Swirls::Told,
        Swirls::Laminar,
        Swirls::Turbulent,
        Swirls::Frictionless,
    ];
    pub const KEYS: &'static [&'static str] = &[
        "ana_swirls_told",
        "ana_swirls_laminar",
        "ana_swirls_turbulent",
        "ana_swirls_frictionless",
    ];
}

/// Which thin layers of flat cells stand on the walls.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FlowLayers {
    /// Those of the mesh.
    #[default]
    Mesh,
    /// On all walls, so low that the first lies in the film where friction alone rules.
    Film,
    /// On all walls, the first so high that the law of the wall holds in it.
    Law,
}

impl FlowLayers {
    pub const ALL: [FlowLayers; 3] = [FlowLayers::Mesh, FlowLayers::Film, FlowLayers::Law];
    pub const KEYS: &'static [&'static str] = &[
        "ana_flow_layers_mesh",
        "ana_flow_layers_film",
        "ana_flow_layers_law",
    ];

    /// How far from the wall the middle of the first is to be, in wall units.
    pub fn units(self) -> Option<f64> {
        match self {
            FlowLayers::Mesh => None,
            FlowLayers::Film => Some(1.0),
            FlowLayers::Law => Some(40.0),
        }
    }
}

/// What a steady flow begins from, when no other study is chosen to begin it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FlowBegins {
    #[default]
    Rest,
    /// The same flow in cells four times and twice as large.
    Coarse,
    /// The result the study had before it was changed.
    Last,
}

impl FlowBegins {
    pub const ALL: [FlowBegins; 3] = [FlowBegins::Rest, FlowBegins::Coarse, FlowBegins::Last];
    pub const KEYS: &'static [&'static str] = &[
        "ana_flow_begins_rest",
        "ana_flow_begins_coarse",
        "ana_flow_begins_last",
    ];
}

/// When the rounds of a steady flow may end, though not all balances yet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FlowEnds {
    /// Forces and losses have hardly moved for long.
    #[default]
    Stands,
    /// They are known to 1 %, 0.3 % and 0.1 %.
    Rough,
    Usual,
    Careful,
    /// Never.
    Settled,
}

impl FlowEnds {
    pub const ALL: [FlowEnds; 5] = [
        FlowEnds::Stands,
        FlowEnds::Rough,
        FlowEnds::Usual,
        FlowEnds::Careful,
        FlowEnds::Settled,
    ];
    pub const KEYS: &'static [&'static str] = &[
        "ana_flow_ends_stands",
        "ana_flow_ends_rough",
        "ana_flow_ends_usual",
        "ana_flow_ends_careful",
        "ana_flow_ends_settled",
    ];

    /// The part of the numbers they are to be known to.
    pub fn within(self) -> Option<f64> {
        match self {
            FlowEnds::Rough => Some(1e-2),
            FlowEnds::Usual => Some(3e-3),
            FlowEnds::Careful => Some(1e-3),
            FlowEnds::Stands | FlowEnds::Settled => None,
        }
    }
}

/// What is computed of the heat.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FlowHeat {
    #[default]
    None,
    /// The flow carries heat and is not changed by it.
    Carried,
    /// Warm fluid also rises.
    Rising,
}

impl FlowHeat {
    pub const ALL: [FlowHeat; 3] = [FlowHeat::None, FlowHeat::Carried, FlowHeat::Rising];
    pub const KEYS: &'static [&'static str] = &[
        "ana_flow_heat_none",
        "ana_flow_heat_carried",
        "ana_flow_heat_rising",
    ];
}

/// How fine the cells are, when no size is typed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FlowCells {
    Coarse,
    #[default]
    Usual,
    Fine,
}

impl FlowCells {
    pub const ALL: [FlowCells; 3] = [FlowCells::Coarse, FlowCells::Usual, FlowCells::Fine];
    pub const KEYS: &'static [&'static str] = &[
        "ana_flow_cells_coarse",
        "ana_flow_cells_usual",
        "ana_flow_cells_fine",
    ];

    /// How many times finer than usual.
    pub fn finer(self) -> f64 {
        match self {
            FlowCells::Coarse => 0.7,
            FlowCells::Usual => 1.0,
            FlowCells::Fine => 1.4,
        }
    }
}
