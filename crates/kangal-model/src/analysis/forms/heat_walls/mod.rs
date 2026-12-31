// SPDX-License-Identifier: AGPL-3.0-or-later
//! The described loads of heat (docs/design/heat.md): films that follow from
//! formulas or the temperature of the wall, walls a liquid boils on, regulated
//! heat, thin layers, streams in channels and rubbing faces. They belong to
//! Steady Heat and Heat over Time, which have code of their own.

mod blown;
mod boiling;
mod cooled;
mod cooling;
mod fluid;
mod more;
mod regulated;
mod rows;
mod seebeck;
#[cfg(test)]
mod tests;
mod turning;

pub use blown::BLOWN_SURFACE;
pub use boiling::BOILING_WALL;
pub use cooled::COOLED_WALL;
pub use cooling::{COOLING_ITEM, PART_BY_RESISTANCES};
pub use more::{CHANNEL_STREAM, FILM_BY_TEMPERATURE, RUBBING_FACES, WALL_LAYERS};
pub use regulated::REGULATED_HEAT;
pub(in crate::analysis::forms) use rows::ROWS;
pub use seebeck::SEEBECK_VALUES;
pub use turning::TURNING_SURFACE;

use super::{always, Setting, Takes};
use crate::analysis::Load;
use crate::units::Quantity as Q;

const fn number(
    id: &'static str,
    key: &'static str,
    quantity: Q,
    [usual, least, most]: [f64; 3],
) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Number {
            quantity,
            usual,
            least,
            most,
        },
        when: always,
    }
}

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

/// Its values follow a schedule instead of the numbers typed.
const OVER_TIME: Setting = Setting {
    id: "over_time",
    key: "f_ana_wall_over_time",
    takes: Takes::Switch(false),
    when: always,
};

impl Load {
    /// Is it a described load of a study of heat?
    pub fn is_heat_wall(&self) -> bool {
        let others = [
            &REGULATED_HEAT,
            &WALL_LAYERS,
            &RUBBING_FACES,
            &PART_BY_RESISTANCES,
            &SEEBECK_VALUES,
        ];
        self.is_described_film() || others.iter().any(|f| self.is_form(f.id))
    }

    /// Is it one that exchanges heat with a fluid of a known temperature, all
    /// the time?
    pub fn is_described_film(&self) -> bool {
        [
            &TURNING_SURFACE,
            &COOLED_WALL,
            &BLOWN_SURFACE,
            &BOILING_WALL,
            &FILM_BY_TEMPERATURE,
            &CHANNEL_STREAM,
            &COOLING_ITEM,
        ]
        .iter()
        .any(|f| self.is_form(f.id))
    }
}
