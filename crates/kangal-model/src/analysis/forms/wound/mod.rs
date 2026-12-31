// SPDX-License-Identifier: AGPL-3.0-or-later
//! Studies of numbers alone about wound and cured laminates
//! (docs/design/winding-and-curing.md).

mod corner;
mod curing;
mod winding;

pub use corner::CURED_CORNER;
pub use curing::CURING;
pub use winding::WINDING;

use super::room::number;
use super::{ChartForm, Setting, Settings};
use crate::units::Quantity as Q;

/// `of`, asked for only with these other settings.
const fn asked(of: Setting, when: fn(&Settings) -> bool) -> Setting {
    Setting { when, ..of }
}

const fn length(id: &'static str, key: &'static str, usual: f64, least: f64) -> Setting {
    number(id, key, Q::Length, [usual, least, 1e6])
}

const fn warmth(id: &'static str, key: &'static str, usual: f64) -> Setting {
    number(id, key, Q::Temperature, [usual, 100.0, 1500.0])
}

const fn chart(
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
