// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a study of sound asks for where the air rubs: narrow passages, wool
//! by its five numbers (docs/design/sound.md, "Narrow passages").

use super::{is, number};
use crate::analysis::forms::{Setting, Settings, Takes};
use crate::units::Quantity as Q;

/// Is the whole space filled with, or divided into, `what`?
fn filled(s: &Settings, what: &str) -> bool {
    is(s, "air") && s.chosen("filled") == what
}

/// What the air of the space swings in, everywhere.
pub(super) const FILLED: Setting = Setting {
    id: "filled",
    key: "f_ana_sound_filled",
    takes: Takes::Choice {
        ids: &["free", "tubes", "slits", "wool"],
        keys: &[
            "ana_sound_free",
            "ana_sound_tubes",
            "ana_sound_slits",
            "ana_sound_wool",
        ],
        usual: 0,
    },
    when: |s| is(s, "air"),
};

pub(super) const BORE: Setting = Setting {
    when: |s| filled(s, "tubes"),
    ..number("bore", "f_ana_sound_bore", Q::Length, [1.0, 1e-3, 100.0])
};

pub(super) const SLIT: Setting = Setting {
    when: |s| filled(s, "slits"),
    ..number("slit", "f_ana_sound_slit", Q::Length, [0.5, 1e-3, 100.0])
};

const fn wool(
    id: &'static str,
    key: &'static str,
    quantity: Q,
    limits: [f64; 3],
    when: fn(&Settings) -> bool,
) -> Setting {
    Setting {
        when,
        ..number(id, key, quantity, limits)
    }
}

/// When a wool is asked for: the one that fills the space, or that on a wall.
pub(super) const INSIDE: fn(&Settings) -> bool = |s| filled(s, "wool");
pub(super) const ON_WALL: fn(&Settings) -> bool = |s| s.chosen("given") == "wool";

// The five numbers of a wool or an open foam.

pub(super) const fn resistivity(when: fn(&Settings) -> bool) -> Setting {
    let (id, key) = ("wool_resistivity", "f_ana_room_resistivity");
    wool(id, key, Q::Real, [10_000.0, 100.0, 1e6], when)
}

pub(super) const fn open(when: fn(&Settings) -> bool) -> Setting {
    let (id, key) = ("wool_open", "f_ana_wool_open");
    wool(id, key, Q::Real, [0.98, 0.05, 1.0], when)
}

pub(super) const fn winding(when: fn(&Settings) -> bool) -> Setting {
    let (id, key) = ("wool_winding", "f_ana_wool_winding");
    wool(id, key, Q::Real, [1.05, 1.0, 20.0], when)
}

pub(super) const fn rubbing(when: fn(&Settings) -> bool) -> Setting {
    let (id, key) = ("wool_rubbing", "f_ana_wool_rubbing");
    wool(id, key, Q::Length, [0.1, 1e-3, 10.0], when)
}

pub(super) const fn warming(when: fn(&Settings) -> bool) -> Setting {
    let (id, key) = ("wool_warming", "f_ana_wool_warming");
    wool(id, key, Q::Length, [0.2, 1e-3, 10.0], when)
}
