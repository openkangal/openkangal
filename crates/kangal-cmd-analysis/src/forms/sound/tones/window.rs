// SPDX-License-Identifier: AGPL-3.0-or-later
//! Room Sound study in the window: its commands, words and icons. The help is
//! in `help.rs`.

use super::RoomSoundEngine;
use crate::analysis::ROOM_SOUND;
use crate::engines::Engine;
use crate::forms::{load, study, Window};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &ROOM_SOUND,
    engine: Engine::Own(&RoomSoundEngine),
    entries: None,
    create: |_| study(&ROOM_SOUND),
    // Room Opening is made by the Room Resonances study.
    loads: &[
        |_| load(ROOM_SOUND.loads[0]),
        |_| load(ROOM_SOUND.loads[1]),
        |_| load(ROOM_SOUND.loads[2]),
        |_| load(ROOM_SOUND.loads[3]),
        |_| load(ROOM_SOUND.loads[4]),
    ],
    group: "tb_ana_room_sound",
    texts: TEXT,
    help: super::help::HELP,
    icons: &[
        ("ana_case_room_sound", CASE),
        ("ana_room_source", SOURCE),
        ("ana_room_absorber", ABSORBER),
        ("ana_room_endless", ENDLESS),
        ("ana_room_point_source", POINT),
        ("ana_sound_microphone", MICROPHONE),
    ],
};

/// A quarter of a circle about `(0.3, 0.5)`, right of it.
const NEAR: &[(f32, f32)] = &[
    (0.48, 0.32),
    (0.54, 0.41),
    (0.56, 0.5),
    (0.54, 0.59),
    (0.48, 0.68),
];
const MIDDLE: &[(f32, f32)] = &[
    (0.6, 0.2),
    (0.7, 0.35),
    (0.73, 0.5),
    (0.7, 0.65),
    (0.6, 0.8),
];
const WIDE: &[(f32, f32)] = &[
    (0.72, 0.08),
    (0.85, 0.28),
    (0.9, 0.5),
    (0.85, 0.72),
    (0.72, 0.92),
];

/// A loudspeaker with its waves.
const CASE: &[Stroke] = &[
    Stroke::Closed(
        Plain,
        &[
            (0.08, 0.38),
            (0.2, 0.38),
            (0.36, 0.22),
            (0.36, 0.78),
            (0.2, 0.62),
            (0.08, 0.62),
        ],
    ),
    Stroke::Line(Accent, NEAR),
    Stroke::Line(Accent, MIDDLE),
    Stroke::Line(Accent, WIDE),
];

/// A wall that sends waves.
const SOURCE: &[Stroke] = &[
    Stroke::Closed(
        Plain,
        &[(0.14, 0.12), (0.26, 0.12), (0.26, 0.88), (0.14, 0.88)],
    ),
    Stroke::Line(Accent, NEAR),
    Stroke::Line(Accent, MIDDLE),
];

/// A wave that comes back small from a soft wall.
const ABSORBER: &[Stroke] = &[
    Stroke::Closed(Plain, &[(0.7, 0.1), (0.9, 0.1), (0.9, 0.9), (0.7, 0.9)]),
    Stroke::Line(Plain, &[(0.7, 0.3), (0.9, 0.2)]),
    Stroke::Line(Plain, &[(0.7, 0.55), (0.9, 0.45)]),
    Stroke::Line(Plain, &[(0.7, 0.8), (0.9, 0.7)]),
    Stroke::Arrow(Accent, (0.08, 0.35), (0.64, 0.35)),
    Stroke::Arrow(Accent, (0.64, 0.65), (0.42, 0.65)),
];

/// A pipe with an open end and a way that goes on.
const ENDLESS: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.08, 0.3), (0.6, 0.3)]),
    Stroke::Line(Plain, &[(0.08, 0.7), (0.6, 0.7)]),
    Stroke::Line(Plain, &[(0.7, 0.3), (0.76, 0.3)]),
    Stroke::Line(Plain, &[(0.7, 0.7), (0.76, 0.7)]),
    Stroke::Line(Plain, &[(0.86, 0.3), (0.92, 0.3)]),
    Stroke::Line(Plain, &[(0.86, 0.7), (0.92, 0.7)]),
    Stroke::Arrow(Accent, (0.16, 0.5), (0.92, 0.5)),
];

const POINT: &[Stroke] = &[
    Stroke::Dot(Plain, (0.5, 0.5), 0.07),
    Stroke::Circle(Accent, (0.5, 0.5), 0.22),
    Stroke::Circle(Accent, (0.5, 0.5), 0.4),
];

const MICROPHONE: &[Stroke] = &[
    Stroke::Closed(
        Accent,
        &[
            (0.4, 0.14),
            (0.6, 0.14),
            (0.66, 0.24),
            (0.66, 0.44),
            (0.6, 0.54),
            (0.4, 0.54),
            (0.34, 0.44),
            (0.34, 0.24),
        ],
    ),
    Stroke::Line(
        Plain,
        &[
            (0.22, 0.42),
            (0.28, 0.62),
            (0.5, 0.7),
            (0.72, 0.62),
            (0.78, 0.42),
        ],
    ),
    Stroke::Line(Plain, &[(0.5, 0.7), (0.5, 0.88)]),
    Stroke::Line(Plain, &[(0.34, 0.88), (0.66, 0.88)]),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_room_sound", "Room Sound", ""),
    (
        "prompt_ana_case_room_sound",
        "Say where the space is, what fills it and which frequencies you ask for, then OK",
        "",
    ),
    (
        "map_ask_room_sound",
        "How loud is it inside, and what does a silencer keep back?",
        "",
    ),
    (
        "ana_missing_sound_source",
        "something that makes the sound (Sound Source or Point Source)",
        "",
    ),
    ("err_ana_no_room_sound", "Add a Room Sound study first", ""),
    ("tb_ana_room_sound", "SOUND IN A SPACE", ""),
    (
        "f_ana_sound_loss",
        "Loss of the gas or liquid (0 to 0.5)",
        "",
    ),
    ("f_ana_sound_from", "Lowest frequency", ""),
    ("f_ana_sound_to", "Highest frequency", ""),
    ("f_ana_sound_spacing", "Frequencies", ""),
    ("ana_sound_even", "evenly spread", ""),
    ("ana_sound_thirds", "middles of thirds of an octave", ""),
    ("f_ana_sound_steps", "Number of frequencies", ""),
    (
        "f_ana_sound_weighted",
        "Levels as the ear hears them, dB(A)",
        "",
    ),
    (
        "f_ana_sound_pictures",
        "Pictures, at the loudest frequencies",
        "",
    ),
    ("ana_room_source", "Sound Source", ""),
    ("f_ana_room_source_moving", "The sound comes", ""),
    ("ana_room_moving_wall", "from a wall that swings", ""),
    ("ana_room_wave", "as a wave through a hole", ""),
    ("f_ana_room_velocity", "Velocity of the wall, peak", ""),
    ("f_ana_room_wave_pressure", "Pressure of the wave, peak", ""),
    ("f_ana_sound_phase", "Ahead by", ""),
    ("ana_room_absorber", "Sound Absorber", ""),
    ("f_ana_room_absorber_given", "Given by", ""),
    ("ana_room_by_share", "the part it swallows", ""),
    ("ana_room_by_layer", "a layer of fibres or foam", ""),
    ("ana_room_by_impedance", "its impedance", ""),
    (
        "f_ana_room_share",
        "Part of the sound swallowed (0 to 1)",
        "",
    ),
    ("f_ana_room_thickness", "Thickness of the layer", ""),
    (
        "f_ana_room_resistivity",
        "Flow resistivity, Pa\u{b7}s/m\u{b2}",
        "",
    ),
    (
        "f_ana_room_resistance",
        "Resistance over that of the medium",
        "",
    ),
    (
        "f_ana_room_reactance",
        "Reactance over that of the medium",
        "",
    ),
    ("ana_room_endless", "Endless Pipe", ""),
    ("ana_room_point_source", "Point Source", ""),
    ("f_ana_sound_x", "X", ""),
    ("f_ana_sound_y", "Y", ""),
    ("f_ana_sound_z", "Z", ""),
    ("f_ana_room_flow", "Volume moved, peak, cm\u{b3}/s", ""),
    ("ana_sound_microphone", "Microphone", ""),
    ("ana_sound_level", "Sound level", ""),
    ("ana_sound_size", "Sound pressure, peak", ""),
    ("ana_sound_moment", "Sound pressure at one moment", ""),
    ("ana_sound_at", "Frequency", ""),
    ("ana_sound_loudest", "Loudest mean level", ""),
    ("ana_sound_loudest_at", "Loudest at", ""),
    ("ana_sound_least_loss", "Least transmission loss", ""),
    ("ana_sound_least_loss_at", "Least loss at", ""),
    ("ana_sound_loss", "Transmission loss", ""),
    ("f_ana_room_sound_pictures", "Pictures", ""),
    ("f_ana_room_sound_microphones", "Microphones", ""),
    ("f_ana_room_sound_ends", "Where the sound goes", ""),
    ("f_ana_room_sound_chart", "Level over the frequency", ""),
    (
        "f_ana_room_loss_chart",
        "Transmission loss over the frequency",
        "",
    ),
    ("ana_col_mean_level", "Mean level", ""),
    ("ana_col_highest_level", "Highest level", ""),
    ("ana_col_loudest_at", "At", ""),
    ("ana_col_taken", "Part of all taken, %", ""),
    ("ana_col_most_power", "Most power", ""),
];
