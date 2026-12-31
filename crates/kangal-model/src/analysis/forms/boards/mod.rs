// SPDX-License-Identifier: AGPL-3.0-or-later
//! The studies of circuit boards (docs/design/boards.md), and what they have
//! in common: the parts on the board, and which body is the board.

mod cooling;
mod events;
mod loads;
mod pressing;
mod shaking;

pub use cooling::{BOARD, BOARD_ALLOYS};
pub use events::BOARD_EVENT;
pub(super) use loads::PART_LATER;
pub use loads::{BOARD_BODY, BOARD_COPPER, BOARD_PART, BOARD_VIAS};
pub use pressing::{BOARD_NEEDLE, BOARD_PRESSED, BOARD_SAG, BOARD_SKIN};
pub use shaking::{BOARD_BOW, BOARD_SHAKEN};

pub(super) use super::sound::number;
use super::{always, Setting, Takes};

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

const fn switch(id: &'static str, key: &'static str, on: bool) -> Setting {
    Setting {
        id,
        key,
        takes: Takes::Switch(on),
        when: always,
    }
}
