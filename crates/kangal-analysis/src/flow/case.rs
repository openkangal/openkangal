// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a flow through or around solids is computed from, in terms of their
//! faces (docs/design/flow-case.md). Lengths are in mm, temperatures in °C,
//! everything else in SI units.

mod cells;
mod eddies;
mod ends;
mod matter;
mod place;
mod runs;
mod shine;
mod warmth;

pub use cells::{Cells, FlatCells, Stirred};
pub use eddies::Eddies;
pub use ends::{AtWall, Blows, Does, End, EndMore, Passes};
pub(super) use matter::OneFluid;
pub use matter::{Between, BodyMatter, Boils, InBodies, Matter, OtherFluid};
pub use place::{FluidPlace, Ground, Stream};
pub use runs::{Begins, Runs, Until};
pub use shine::{Shines, SunOn};
pub use warmth::{Heating, Warmth};

use super::air::RoomAir;
use super::course::FlowTime;
use super::fast::FastGas;
use super::fire::Fire;
use super::grains::Grains;
use super::ice::Icing;
use super::zones::InZone;
use kangal_flow::Fluid;
use kangal_geom::brep::Solid;

/// The flow to compute.
#[derive(Clone, Debug)]
pub struct FlowCase<'a> {
    pub bodies: Vec<&'a Solid>,
    pub fluid: Fluid,
    /// What more there is to say of it, and of others beside it.
    pub matter: Matter,
    /// Its density follows its pressure; `None`: it is that of `fluid` everywhere.
    pub gas: Option<FastGas>,
    /// It is air in which the share of what enters is a stream of fuel, and burns.
    pub fire: Option<Fire>,
    pub place: FluidPlace,
    /// Where fluid enters and leaves a passage.
    pub ends: Vec<End>,
    pub walls: Vec<AtWall>,
    pub turbulence: Stirred,
    pub warmth: Warmth,
    pub cells: Cells,
    /// Rounds at most.
    pub rounds: usize,
    /// How they go.
    pub runs: Runs,
    /// Parts of the room with rules of their own.
    pub zones: Vec<InZone<'a>>,
    /// Followed over time; `None`: steady.
    pub time: Option<FlowTime>,
    /// The flow carries a substance that spreads by itself so fast, m²/s.
    pub carried: Option<f64>,
    /// What is asked of the air of a room.
    pub air: RoomAir,
    pub grains: Option<Grains>,
    /// The stream carries a cloud that leaves ice on the bodies.
    pub ice: Option<Icing>,
}

impl FlowCase<'_> {
    /// The fluid of the case (0), or another one (from 1 on).
    pub(super) fn fluid_of(&self, number: usize) -> OneFluid<'_> {
        match number
            .checked_sub(1)
            .and_then(|k| self.matter.others.get(k))
        {
            Some(o) => OneFluid {
                fluid: &o.fluid,
                changes: &o.changes,
            },
            None => OneFluid {
                fluid: &self.fluid,
                changes: &self.matter.changes,
            },
        }
    }
}
