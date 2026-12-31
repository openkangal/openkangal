// SPDX-License-Identifier: AGPL-3.0-or-later
//! Burning of gases: what heat they hold, what is left when they have burnt, and
//! how hot it gets. SI units, K, amounts in mol.
//!
//! ```
//! use kangal_burn::{flame, Feed, Fuel};
//! let feed = Feed::new(Fuel::Methane, 1.0);
//! let burnt = flame(&feed, 101_325.0).unwrap();
//! assert!((burnt.temperature - 2225.0).abs() < 5.0);
//! ```

mod adiabatic;
pub mod coated;
pub mod cylinder;
mod dense_carbon;
mod equilibrium;
mod front;
mod fuel;
mod gas;
mod light;
mod mixture;
mod nitric;
mod pressed;
mod rates;
mod reactor;
pub mod scheme;
mod solve;
mod stiff;
mod transport;

pub use adiabatic::{flame, flame_complete};
pub use dense_carbon::{carbon_dioxide_density, carbon_dioxide_pressure};
pub use equilibrium::{at_enthalpy, at_temperature, Settled};
pub use front::travel::{flame_range, measured_flames, travelling, FlameRange, MeasuredFlame};
pub use front::{front, Front, FrontPoint};
pub use fuel::{Feed, Fuel};
pub use gas::{Element, Gas, HOTTEST, MEET, R};
pub use light::absorption;
pub use mixture::Mixture;
pub use nitric::{nitric, Nitric};
pub use pressed::{Cubic, AIR, CARBON_DIOXIDE};
pub use rates::{reactions, Reaction, Speed, Steps};
pub use reactor::{blow_out, ignition, stirred, Ignition, Stirred};
pub use transport::{spreading, Spreading};

/// Why there is no result.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BurnError {
    /// This value makes no sense.
    BadInput(&'static str),
    /// The rounds did not settle.
    NotSettled,
    /// No source gives how fast this fuel burns by these steps.
    NoRates,
    /// However long it stays, the gas does not go on burning.
    DoesNotBurn,
    /// So little heat is left that the gases are colder than their data reach, or so
    /// much that they are hotter.
    OutOfRange,
    /// The scheme does not have this gas.
    NotInScheme(&'static str),
    /// The user ended it.
    Stopped,
}

impl std::fmt::Display for BurnError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            BurnError::BadInput(what) => write!(f, "{what} has no usable value"),
            BurnError::NotSettled => write!(f, "the computation does not settle"),
            BurnError::NoRates => write!(f, "no rates are known for this fuel by these steps"),
            BurnError::DoesNotBurn => write!(f, "this mixture does not go on burning"),
            BurnError::NotInScheme(gas) => write!(f, "the scheme does not have the gas {gas}"),
            BurnError::Stopped => write!(f, "stopped"),
            BurnError::OutOfRange => {
                write!(f, "the gases get colder or hotter than their data reach")
            }
        }
    }
}

impl std::error::Error for BurnError {}
