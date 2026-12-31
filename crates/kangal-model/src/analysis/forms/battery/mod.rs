// SPDX-License-Identifier: AGPL-3.0-or-later
//! The studies of batteries (docs/design/batteries.md): a pack of drawn
//! cells under a load, cells that get too hot, a cell from its layers and
//! its ageing.

mod ageing;
mod cells;
mod layers;
mod pack;
mod safety;

pub use ageing::CELL_AGEING;
pub(super) use cells::ROWS;
pub use cells::{BATTERY_CELLS, CELL_KINDS};
pub use layers::CELL_LAYERS;
pub use pack::{BATTERY_PACK, HEAT_OF_CELLS};
pub use safety::BATTERY_SAFETY;

use super::sound::number;
use super::{always, ChartForm, Setting, Settings, Takes};
use crate::units::Quantity as Q;

/// 0 °C in K.
const ZERO: f64 = 273.15;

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

const fn warmth(id: &'static str, key: &'static str, usual: f64) -> Setting {
    number(id, key, Q::Temperature, [usual, 200.0, 1500.0])
}

/// A part of a whole, 0 to 1.
const fn part(id: &'static str, key: &'static str, usual: f64) -> Setting {
    number(id, key, Q::Real, [usual, 0.0, 1.0])
}

const fn over(
    id: &'static str,
    name: &'static str,
    x: (&'static str, Q),
    y: (&'static str, Q),
) -> ChartForm {
    ChartForm {
        id,
        name,
        x,
        y,
        logarithmic: [false; 2],
    }
}

const TIME: (&str, Q) = ("ana_axis_battery_time", Q::Time);

#[cfg(test)]
mod tests {
    use super::super::{Filled, StudyForm};
    use super::*;

    fn asked_of(f: &Filled<StudyForm>) -> Vec<&'static str> {
        f.settings.asked().map(|(s, _)| s.id).collect()
    }

    #[test]
    fn rows_come_with_what_they_belong_to() {
        let usual = Filled::usual(&BATTERY_PACK);
        let rows = asked_of(&usual);
        assert!(rows.contains(&"rate") && rows.contains(&"film"));
        assert!(!rows.contains(&"table") && !rows.contains(&"contact"));
        let table = usual
            .with("draw", 3.0)
            .unwrap()
            .with("cooling", 1.0)
            .unwrap();
        let rows = asked_of(&table);
        assert!(rows.contains(&"table") && rows.contains(&"again") && rows.contains(&"contact"));
        assert!(table.settings.table().is_some());
        let oven = Filled::usual(&BATTERY_SAFETY).with("begins", 1.0).unwrap();
        assert!(!asked_of(&oven).contains(&"power"));
    }

    #[test]
    fn a_cell_asks_for_the_table_it_is_known_by() {
        let own = Filled::usual(&BATTERY_CELLS);
        let of = |kind: &str| {
            let i = CELL_KINDS.iter().position(|k| *k == kind).unwrap();
            let load = crate::analysis::Load::Form(own.with("cell", i as f64).unwrap());
            load.rows_form().map(|r| r.columns)
        };
        assert_eq!(of("power_18650"), None);
        assert_eq!((of("table"), of("measured")), (Some(7), Some(3)));
    }
}
