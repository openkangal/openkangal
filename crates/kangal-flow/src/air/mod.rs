// SPDX-License-Identifier: AGPL-3.0-or-later
//! The air of a room by formulas: its moisture, how warm it feels to people, and the film
//! of water that runs down a cold wall (docs/design/air-of-rooms.md). °C, Pa, m, kg, s, W.
//!
//! The solver uses the moisture alone, for walls colder than the dew point.

mod comfort;
mod film;
mod humid;

pub use comfort::{draught, speed_felt, Comfort, Draught, Felt};
pub use film::{Condensate, CondensateFilm};
pub use humid::{
    dew_point, moisture, relative, saturated, share_of, vapour_pressure, MOLAR_AIR, MOLAR_WATER,
};

#[cfg(test)]
#[path = "../air_tests.rs"]
mod tests;
