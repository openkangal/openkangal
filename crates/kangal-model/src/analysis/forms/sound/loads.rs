// SPDX-License-Identifier: AGPL-3.0-or-later
//! What stands on the walls of a space and in it (docs/design/sound.md): its
//! holes, its soft walls, what makes the sound and where it is listened to.

use super::inside::{self, ON_WALL};
use super::number;
use crate::analysis::forms::{always, LoadForm, Setting, Symbol, Takes};
use crate::analysis::FacesNeeded;
use crate::units::Quantity as Q;

/// A place in the part is no further away than this, mm.
const FAR: f64 = 1e6;

const X: Setting = number("x", "f_ana_sound_x", Q::Length, [0.0, -FAR, FAR]);
const Y: Setting = number("y", "f_ana_sound_y", Q::Length, [0.0, -FAR, FAR]);
const Z: Setting = number("z", "f_ana_sound_z", Q::Length, [0.0, -FAR, FAR]);

/// How far it is ahead of the other sources.
const PHASE: Setting = number("phase", "f_ana_sound_phase", Q::Angle, [0.0, -7.0, 7.0]);

/// A hole through which the space goes on to the outside.
pub static ROOM_OPENING: LoadForm = LoadForm {
    id: "room_opening",
    base: "Room Opening",
    command: "ana_room_opening",
    faces: FacesNeeded::Some,
    settings: &[Setting {
        id: "end",
        key: "f_ana_room_opening_end",
        takes: Takes::Choice {
            ids: &["open", "lid", "wall"],
            keys: &["ana_room_open", "ana_room_lid", "ana_room_wall"],
            usual: 0,
        },
        when: always,
    }],
    idle_without: &[],
    symbol: Symbol::OutOf,
    no_study: "err_ana_no_sound_case",
};

/// A pipe that goes on from a hole: nothing comes back.
pub static ROOM_ENDLESS: LoadForm = LoadForm {
    id: "room_endless",
    base: "Endless Pipe",
    command: "ana_room_endless",
    faces: FacesNeeded::Some,
    settings: &[],
    idle_without: &[],
    symbol: Symbol::OutOf,
    no_study: "err_ana_no_room_sound",
};

/// Of a thin sheet with many holes before air and a hard wall.
const fn of_sheet(id: &'static str, key: &'static str, quantity: Q, limits: [f64; 3]) -> Setting {
    Setting {
        when: |s| s.chosen("given") == "sheet",
        ..number(id, key, quantity, limits)
    }
}

/// A wall that swallows a part of the sound.
pub static ROOM_ABSORBER: LoadForm = LoadForm {
    id: "room_absorber",
    base: "Sound Absorber",
    command: "ana_room_absorber",
    faces: FacesNeeded::Some,
    settings: &[
        Setting {
            id: "given",
            key: "f_ana_room_absorber_given",
            takes: Takes::Choice {
                ids: &["share", "porous", "impedance", "sheet", "wool"],
                keys: &[
                    "ana_room_by_share",
                    "ana_room_by_layer",
                    "ana_room_by_impedance",
                    "ana_room_by_sheet",
                    "ana_room_by_wool",
                ],
                usual: 0,
            },
            when: always,
        },
        Setting {
            when: |s| s.chosen("given") == "share",
            ..number("share", "f_ana_room_share", Q::Real, [0.3, 0.0, 1.0])
        },
        Setting {
            when: |s| matches!(s.chosen("given"), "porous" | "wool"),
            ..number(
                "thickness",
                "f_ana_room_thickness",
                Q::Length,
                [50.0, 0.1, 1e4],
            )
        },
        Setting {
            when: |s| s.chosen("given") == "porous",
            ..number(
                "resistivity",
                "f_ana_room_resistivity",
                Q::Real,
                [10_000.0, 100.0, 1e6],
            )
        },
        Setting {
            when: |s| s.chosen("given") == "impedance",
            ..number(
                "resistance",
                "f_ana_room_resistance",
                Q::Real,
                [2.0, 1e-3, 1e6],
            )
        },
        Setting {
            when: |s| s.chosen("given") == "impedance",
            ..number(
                "reactance",
                "f_ana_room_reactance",
                Q::Real,
                [0.0, -1e6, 1e6],
            )
        },
        of_sheet("hole", "f_ana_room_hole", Q::Length, [0.3, 0.01, 50.0]),
        of_sheet("sheet", "f_ana_room_sheet", Q::Length, [0.5, 0.01, 100.0]),
        of_sheet("open", "f_ana_room_open_part", Q::Real, [0.01, 1e-4, 0.5]),
        of_sheet("behind", "f_ana_room_behind", Q::Length, [50.0, 0.1, 1e4]),
        of_sheet("rims", "f_ana_room_rims", Q::Real, [4.0, 1.0, 4.0]),
        inside::resistivity(ON_WALL),
        inside::open(ON_WALL),
        inside::winding(ON_WALL),
        inside::rubbing(ON_WALL),
        inside::warming(ON_WALL),
    ],
    idle_without: &[],
    symbol: Symbol::Line,
    no_study: "err_ana_no_room_sound",
};

/// A wall that swings or a hole through which sound comes in.
pub static ROOM_SOURCE: LoadForm = LoadForm {
    id: "room_source",
    base: "Sound Source",
    command: "ana_room_source",
    faces: FacesNeeded::Some,
    settings: &[
        Setting {
            id: "moving",
            key: "f_ana_room_source_moving",
            takes: Takes::Choice {
                ids: &["wall", "wave"],
                keys: &["ana_room_moving_wall", "ana_room_wave"],
                usual: 0,
            },
            when: always,
        },
        Setting {
            when: |s| s.chosen("moving") == "wall",
            ..number(
                "velocity",
                "f_ana_room_velocity",
                Q::Velocity,
                [1.0, 0.0, 1e5],
            )
        },
        Setting {
            when: |s| s.chosen("moving") == "wave",
            ..number(
                "pressure",
                "f_ana_room_wave_pressure",
                Q::SoundPressure,
                [1.0, 0.0, 1e5],
            )
        },
        PHASE,
    ],
    idle_without: &["velocity", "pressure"],
    symbol: Symbol::Into,
    no_study: "err_ana_no_room_sound",
};

/// A small loudspeaker somewhere in the space.
pub static ROOM_POINT_SOURCE: LoadForm = LoadForm {
    id: "room_point_source",
    base: "Point Source",
    command: "ana_room_point_source",
    faces: FacesNeeded::None,
    settings: &[
        X,
        Y,
        Z,
        number("flow", "f_ana_room_flow", Q::Real, [10.0, 0.0, 1e9]),
        PHASE,
    ],
    idle_without: &["flow"],
    symbol: Symbol::None,
    no_study: "err_ana_no_room_sound",
};

/// A place where the sound is listened to.
pub static ROOM_MICROPHONE: LoadForm = LoadForm {
    id: "sound_microphone",
    base: "Microphone",
    command: "ana_sound_microphone",
    faces: FacesNeeded::None,
    settings: &[X, Y, Z],
    idle_without: &[],
    symbol: Symbol::None,
    no_study: "err_ana_no_listening",
};

/// Only these faces of a swinging part send out sound.
pub static SOUNDING_FACES: LoadForm = LoadForm {
    id: "sounding_faces",
    base: "Sounding Faces",
    command: "ana_sounding_faces",
    faces: FacesNeeded::Some,
    settings: &[],
    idle_without: &[],
    symbol: Symbol::OutOf,
    no_study: "err_ana_no_sent_sound",
};
