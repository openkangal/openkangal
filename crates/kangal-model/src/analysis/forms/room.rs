// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the kinds with a field in the space around the bodies ask of that
//! space (docs/design/electro.md, "What the user says").

use super::{always, Setting, Settings, Takes};
use crate::units::Quantity;

/// A number: its usual value, the least and the most.
pub(super) const fn number(
    id: &'static str,
    key: &'static str,
    quantity: Quantity,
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

/// One of a few; the first is the usual one.
pub(super) const fn choice(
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

const CUTS: &[&str] = &["not", "low", "high", "both"];
const CUT_KEYS: &[&str] = &[
    "ana_room_not_cut",
    "ana_room_cut_low",
    "ana_room_cut_high",
    "ana_room_cut_both",
];

pub(super) const SIZE: Setting =
    number("room", "f_ana_room_size", Quantity::Real, [2.0, 1.2, 20.0]);
pub(super) const CUT_X: Setting = choice("cut_x", "f_ana_room_cut_x", CUTS, CUT_KEYS);
pub(super) const CUT_Y: Setting = choice("cut_y", "f_ana_room_cut_y", CUTS, CUT_KEYS);
pub(super) const CUT_Z: Setting = choice("cut_z", "f_ana_room_cut_z", CUTS, CUT_KEYS);

/// What the field does at the flat ends, once there is one.
pub(super) const fn flat(keys: &'static [&'static str]) -> Setting {
    Setting {
        when: is_cut,
        ..choice("flat", "f_ana_room_flat", &["along", "across"], keys)
    }
}

/// What it does at the round outside, while there is one.
pub(super) const fn outside(keys: &'static [&'static str]) -> Setting {
    Setting {
        when: is_round,
        ..choice(
            "outside",
            "f_ana_room_outside",
            &["open", "along", "across"],
            keys,
        )
    }
}

const ALL: [&str; 3] = ["cut_x", "cut_y", "cut_z"];

fn is_cut(s: &Settings) -> bool {
    ALL.iter().any(|id| s.count(id) > 0)
}

fn is_round(s: &Settings) -> bool {
    ALL.iter().any(|id| s.count(id) < CUTS.len() - 1)
}

#[cfg(test)]
mod tests {
    use super::super::{Filled, ELECTRIC};
    use super::*;

    #[test]
    fn a_side_that_is_not_there_is_not_asked_about() {
        let usual = Filled::usual(&ELECTRIC);
        assert!(!is_cut(&usual.settings) && is_round(&usual.settings));
        let flat = ALL.iter().fold(usual, |f, id| f.with(id, 3.0).unwrap());
        assert!(is_cut(&flat.settings) && !is_round(&flat.settings));
    }
}
