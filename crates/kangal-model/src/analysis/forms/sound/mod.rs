// SPDX-License-Identifier: AGPL-3.0-or-later
//! The studies of sound (docs/design/sound.md), and what they have in common:
//! the space the sound is in, what fills it, and how the space ends.

mod filled;
mod flow_noise;
mod inside;
mod judged;
mod loads;
mod met;
mod modes;
mod panel;
mod range;
mod sent;
mod tones;

pub use filled::FILLED_PART;
pub use flow_noise::FLOW_NOISE;
pub use judged::JUDGED_SOUND;
pub use loads::{
    ROOM_ABSORBER, ROOM_ENDLESS, ROOM_MICROPHONE, ROOM_OPENING, ROOM_POINT_SOURCE, ROOM_SOURCE,
    SOUNDING_FACES,
};
pub use met::SOUND_ON_BODY;
pub use modes::{ROOM_MODES, SHAPE as SOUND_SHAPE};
pub use panel::SOUND_THROUGH;
pub use sent::{SENT_SOUND, SOUND_VELOCITY};
pub use tones::{ROOM_SOUND, SOUND_LEVEL, SOUND_MOMENT, SOUND_SIZE};

use super::{always, Setting, Settings, Takes};
use crate::units::Quantity as Q;

/// 0 °C in K.
const ZERO: f64 = 273.15;

pub(super) const fn number(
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

/// Where the space is.
pub(super) const SPACE: Setting = Setting {
    id: "space",
    key: "f_ana_sound_space",
    takes: Takes::Choice {
        ids: &["inside", "body"],
        keys: &["ana_sound_inside", "ana_sound_body"],
        usual: 0,
    },
    when: always,
};

/// What the sound runs through.
pub(super) const MEDIUM: Setting = Setting {
    id: "medium",
    key: "f_ana_sound_medium",
    takes: Takes::Choice {
        ids: &["air", "water", "own"],
        keys: &["ana_sound_air", "ana_sound_water", "ana_sound_own"],
        usual: 0,
    },
    when: always,
};

fn is(s: &Settings, medium: &str) -> bool {
    s.chosen("medium") == medium
}

pub(super) const AIR_WARMTH: Setting = Setting {
    when: |s| is(s, "air"),
    ..number(
        "air_temperature",
        "f_ana_sound_air_temperature",
        Q::Temperature,
        [ZERO + 20.0, 150.0, 2000.0],
    )
};

pub(super) const AIR_PRESSURE: Setting = Setting {
    when: |s| is(s, "air"),
    ..number(
        "air_pressure",
        "f_ana_sound_air_pressure",
        Q::Pressure,
        [0.101_325, 1e-6, 10.0],
    )
};

/// The laws of the density and the speed of sound hold from 0 to 95 °C.
pub(super) const WATER_WARMTH: Setting = Setting {
    when: |s| is(s, "water"),
    ..number(
        "water_temperature",
        "f_ana_sound_water_temperature",
        Q::Temperature,
        [ZERO + 20.0, ZERO, ZERO + 95.0],
    )
};

pub(super) const DENSITY: Setting = Setting {
    when: |s| is(s, "own"),
    ..number(
        "density",
        "f_ana_sound_density",
        Q::Density,
        [1.2, 1e-6, 30_000.0],
    )
};

pub(super) const SPEED: Setting = Setting {
    when: |s| is(s, "own"),
    ..number(
        "speed",
        "f_ana_sound_speed",
        Q::Velocity,
        [343_000.0, 1e3, 2e7],
    )
};

/// Of the elements of the space; 0: chosen by the shortest wave.
pub(super) const ELEMENTS: Setting = number(
    "elements",
    "f_ana_sound_elements",
    Q::Length,
    [0.0, 0.0, 1e5],
);
