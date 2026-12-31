// SPDX-License-Identifier: AGPL-3.0-or-later
//! How hot a flame gets.

use crate::equilibrium::{at_enthalpy, Settled};
use crate::fuel::burnt_wholly;
use crate::{BurnError, Feed};

/// The flame at constant pressure, with what hot gases fall apart into. The hottest
/// parts of a real one stay below it, by what they shine and lead away.
pub fn flame(feed: &Feed, pressure: f64) -> Result<Settled, BurnError> {
    feed.check()?;
    at_enthalpy(&feed.mixture(), feed.enthalpy(), pressure)
}

/// The same when all carbon and hydrogen burn as far as the oxygen goes and nothing
/// falls apart, as it is worked out by hand: some 100 K too hot for air.
pub fn flame_complete(feed: &Feed, pressure: f64) -> Result<Settled, BurnError> {
    feed.check()?;
    let mixture = burnt_wholly(&feed.mixture());
    Ok(Settled {
        temperature: mixture.temperature(feed.enthalpy())?,
        mixture,
        pressure,
    })
}
