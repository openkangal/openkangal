// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows that say which fluid passes a wall. Its values are taken at its own
//! temperature.

use super::{choice, number, Q};
use crate::analysis::forms::{Setting, Settings};

fn is_own(s: &Settings) -> bool {
    s.chosen("fluid") == "own"
}

pub(super) fn is_air(s: &Settings) -> bool {
    !is_own(s)
}

pub(super) const FLUID: Setting = choice(
    "fluid",
    "f_ana_wall_fluid",
    &["air", "own"],
    &["ana_medium_air", "ana_medium_own"],
);

/// MPa, absolute.
pub(super) const PRESSURE: Setting = number(
    "pressure",
    "f_ana_wall_pressure",
    Q::Pressure,
    [0.101_325, 1e-6, 1e3],
);

/// Water at 20 °C.
pub(super) const DENSITY: Setting = Setting {
    when: is_own,
    ..number(
        "density",
        "f_ana_wall_density",
        Q::Density,
        [998.2, 1e-6, 1e5],
    )
};
/// mPa·s
pub(super) const VISCOSITY: Setting = Setting {
    when: is_own,
    ..number(
        "viscosity",
        "f_ana_wall_viscosity",
        Q::Real,
        [1.002, 1e-6, 1e6],
    )
};
/// W/(m·K)
pub(super) const CONDUCTIVITY: Setting = Setting {
    when: is_own,
    ..number(
        "conductivity",
        "f_ana_wall_conductivity",
        Q::Real,
        [0.598, 1e-6, 1e4],
    )
};
/// J/(kg·K)
pub(super) const CAPACITY: Setting = Setting {
    when: is_own,
    ..number(
        "capacity",
        "f_ana_wall_capacity",
        Q::Real,
        [4182.0, 1.0, 1e5],
    )
};
