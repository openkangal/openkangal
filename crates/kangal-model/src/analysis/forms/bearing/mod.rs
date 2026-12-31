// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bearings by calculation: what a rolling and a plain bearing carry, how
//! stiff they are and how much heat they make, over the speed
//! (docs/design/bearings.md). Both give the table [`SPEEDS`], from which a
//! shaft bearing of a rotor reads.

mod loads;
mod plain;
mod rolling;

pub use loads::{BEARING_SUPPORT, LIFE_FACTORS};
pub use plain::PLAIN_BEARING;
pub use rolling::ROLLING_BEARING;

use super::{always, ChartForm, Setting, Settings, TableForm, Takes};
use crate::analysis::kinds::{Basis, Family, Kind};
use crate::units::Quantity as Q;

/// The table both kinds give: the speed (1/min), then the stiffness xx, xy,
/// yx, yy (N/mm) and the damping (N·s/mm) in the same order.
pub const SPEEDS: &str = "speeds";

/// 1/min.
const FASTEST: f64 = 1e6;

const fn choice(
    id: &'static str,
    key: &'static str,
    ids: &'static [&'static str],
    keys: &'static [&'static str],
) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Choice {
            ids,
            keys,
            usual: 0,
        },
        when: always,
    }
}

const fn count(id: &'static str, key: &'static str, [usual, least, most]: [u32; 3]) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Count { usual, least, most },
        when: always,
    }
}

/// `of`, asked for only with these other settings.
const fn asked(of: Setting, when: fn(&Settings) -> bool) -> Setting {
    Setting { when, ..of }
}

/// What both kinds have in common: numbers from formulas, without a body.
const BEARING: Kind = Kind {
    family: Family::Vibration,
    basis: Basis::Solutions,
    has_values: |_| true,
    ..super::PLAIN
};

const STIFFNESS_OVER_SPEED: ChartForm = ChartForm {
    id: "stiffness",
    name: "f_ana_bearing_stiffness_chart",
    x: ("ana_axis_bearing_speed", Q::AngularVelocity),
    y: ("ana_col_bearing_stiffness", Q::Real),
    logarithmic: [false, true],
};

const DAMPING_OVER_SPEED: ChartForm = ChartForm {
    id: "damping",
    name: "f_ana_bearing_damping_chart",
    x: ("ana_axis_bearing_speed", Q::AngularVelocity),
    y: ("ana_col_bearing_damping", Q::Real),
    logarithmic: [false, false],
};

const HEAT_OVER_SPEED: ChartForm = ChartForm {
    id: "heat",
    name: "f_ana_bearing_heat_chart",
    x: ("ana_axis_bearing_speed", Q::AngularVelocity),
    y: ("ana_col_bearing_heat", Q::Power),
    logarithmic: [false, false],
};

const TABLE_OF_SPEEDS: TableForm = TableForm {
    id: SPEEDS,
    name: "f_ana_bearing_speeds",
    columns: &[
        ("ana_axis_bearing_speed", Q::AngularVelocity),
        ("ana_col_bearing_kxx", Q::Real),
        ("ana_col_bearing_kxy", Q::Real),
        ("ana_col_bearing_kyx", Q::Real),
        ("ana_col_bearing_kyy", Q::Real),
        ("ana_col_bearing_cxx", Q::Real),
        ("ana_col_bearing_cxy", Q::Real),
        ("ana_col_bearing_cyx", Q::Real),
        ("ana_col_bearing_cyy", Q::Real),
    ],
    of_steps: false,
};
