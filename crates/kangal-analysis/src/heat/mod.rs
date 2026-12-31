// SPDX-License-Identifier: AGPL-3.0-or-later
//! Heat in one or several bodies, in terms of their faces: steady, over
//! time, and as a load of a static case ([`warming`], which gives
//! [`crate::structure::Load::Warmed`]). The computation is that of
//! `kangal-heat`; what acts and the materials are its types.
//!
//! Units: mm, s, K (absolute temperatures) and mW, as in `kangal-heat`.
//! Design: `docs/design/heat.md`.

mod blown;
mod boiling;
mod compute;
mod cooled;
mod current;
mod elsewhere;
mod errors;
mod from_walls;
mod input;
mod losses;
mod passing;
mod result;
mod still;
mod turning;
mod wall;
pub(crate) mod warming;
mod whom;
mod with_flow;

pub use kangal_field::PlacedHeat;

pub use blown::{air_above_sea, pressure_above_sea, water, Blown, BlownFilm, BlownShape};
pub use boiling::{warmest_on, Boiling, BoilingLiquid};
pub use compute::{compute_heat_on, compute_heat_steps_on};
pub(crate) use compute::{heat_error, in_words, model_of, options};
pub use cooled::{CooledWall, Covering, HoleRows};
pub use current::{
    compute_currents_on, compute_heated_on, compute_heated_steps_on, ElectricBodies, ElectricJoint,
    ElectricTerminal, Heated, HeatedSteps,
};
pub use elsewhere::values_from;
pub use errors::heat_errors;
pub use from_walls::{from_walls, WarmSkin};
pub use input::{
    HeatBolt, HeatCoat, HeatCondition, HeatContact, HeatEnclosure, HeatPart, HeatSensor,
    HeatSource, HeatStructure, HeatSwitch,
};
pub use kangal_heat::electric::{Drive, ElectricState, Joint};
pub use kangal_heat::{
    hand, Amount, Aspect, Balance, Between, Coefficient, Conductivity, ContactFlow, CriticalPlace,
    Curve, EnclosureFlow, Ended, Ends, FaceAction, FilmField, Flows, Fluid, Friction, HeatMaterial,
    HeatQuality, Keep, Layer, Melting, Mirror, Molecules, Moment, OnOff, Pass, PlaceField, Pressed,
    Rubbing, Rule, Spot, Start, StepQuality, StepSize, StepSummary, Stream, Strength, Surface,
    Switched, TimeSpan, Verdict, ZERO_CELSIUS,
};
pub use losses::{heat_from_losses, heat_from_places, Losses};
pub use passing::{pipe_film, pressed_air};
pub use result::{HeatResult, HeatSteps};
pub use still::{flat_face, reach_along, surface_in_still_fluid, surfaces_in_still_fluid};
pub use turning::{Turning, TurningFilm, TurningShape};
pub use wall::{film_by_place, wall_state};
pub use warming::warming;
pub use whom::{who_warms_whom, HeatOf, WarmedBy};
pub use with_flow::{settle_part_with_flow, settle_with_flow, WithFlow, WithFlowOptions};
