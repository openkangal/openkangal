// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sent Sound study in the window: its commands, words and icons. The help is
//! in `help.rs`.

use super::SentSoundEngine;
use crate::analysis::SENT_SOUND;
use crate::engines::Engine;
use crate::forms::{load, study, Window};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &SENT_SOUND,
    engine: Engine::Mesh(&SentSoundEngine),
    entries: None,
    create: |_| study(&SENT_SOUND),
    // Microphone is made by the Room Sound study.
    loads: &[|_| load(SENT_SOUND.loads[0])],
    group: "tb_ana_sent_sound",
    texts: TEXT,
    help: super::help::HELP,
    icons: &[("ana_case_sent_sound", CASE), ("ana_sounding_faces", FACES)],
};

/// A part with waves going out on both sides.
const CASE: &[Stroke] = &[
    Stroke::Closed(Plain, &[(0.4, 0.3), (0.6, 0.3), (0.6, 0.7), (0.4, 0.7)]),
    Stroke::Line(
        Accent,
        &[
            (0.7, 0.32),
            (0.75, 0.41),
            (0.77, 0.5),
            (0.75, 0.59),
            (0.7, 0.68),
        ],
    ),
    Stroke::Line(
        Accent,
        &[
            (0.82, 0.2),
            (0.89, 0.35),
            (0.92, 0.5),
            (0.89, 0.65),
            (0.82, 0.8),
        ],
    ),
    Stroke::Line(
        Accent,
        &[
            (0.3, 0.32),
            (0.25, 0.41),
            (0.23, 0.5),
            (0.25, 0.59),
            (0.3, 0.68),
        ],
    ),
    Stroke::Line(
        Accent,
        &[
            (0.18, 0.2),
            (0.11, 0.35),
            (0.08, 0.5),
            (0.11, 0.65),
            (0.18, 0.8),
        ],
    ),
];

/// One face of a block sends waves.
const FACES: &[Stroke] = &[
    Stroke::Closed(Plain, &[(0.12, 0.2), (0.44, 0.2), (0.44, 0.8), (0.12, 0.8)]),
    Stroke::Line(Accent, &[(0.44, 0.2), (0.44, 0.8)]),
    Stroke::Line(
        Accent,
        &[
            (0.56, 0.32),
            (0.62, 0.41),
            (0.64, 0.5),
            (0.62, 0.59),
            (0.56, 0.68),
        ],
    ),
    Stroke::Line(
        Accent,
        &[
            (0.7, 0.2),
            (0.78, 0.35),
            (0.81, 0.5),
            (0.78, 0.65),
            (0.7, 0.8),
        ],
    ),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_sent_sound", "Sent Sound", ""),
    (
        "prompt_ana_case_sent_sound",
        "Choose the Harmonic Response study the part swings in and what is around it, then OK",
        "",
    ),
    (
        "map_ask_sent_sound",
        "How loud is a swinging part outside?",
        "",
    ),
    ("err_ana_no_sent_sound", "Add a Sent Sound study first", ""),
    ("tb_ana_sent_sound", "SOUND SENT OUT", ""),
    ("f_ana_sent_around", "Around the part", ""),
    ("ana_sent_free", "free space", ""),
    ("ana_sent_floor", "a hard floor or wall beside it", ""),
    (
        "ana_sent_surface",
        "the surface of a liquid, seen from below",
        "",
    ),
    (
        "ana_sent_wall",
        "a large wall its sounding face lies in",
        "",
    ),
    ("f_ana_sent_axis", "Floor or surface square to", ""),
    ("f_ana_sent_floor_at", "At", ""),
    (
        "f_ana_sent_distance",
        "Radius of the ball it is shown on",
        "",
    ),
    ("ana_sounding_faces", "Sounding Faces", ""),
    ("ana_sound_velocity", "Velocity of the skin, peak", ""),
    ("ana_col_power", "Sound power", ""),
    ("ana_col_power_level", "Sound power level", ""),
    ("ana_col_ball_level", "Highest level on the ball", ""),
    ("ana_col_efficiency", "Efficiency", ""),
    (
        "f_ana_sent_power_chart",
        "Sound power over the frequency",
        "",
    ),
    (
        "f_ana_sent_level_chart",
        "Microphones over the frequency",
        "",
    ),
    (
        "f_ana_sent_direction_chart",
        "Level around the part, at the loudest",
        "",
    ),
    ("f_ana_sent_pushed", "The sound pushes back on the part", ""),
    ("ana_sent_lowest", "Lowest natural frequency, alone", ""),
    (
        "ana_sent_lowest_pushed",
        "Lowest natural frequency, pushed by the sound",
        "",
    ),
    ("ana_sent_angle", "Angle", ""),
    ("ana_sent_loudest_power", "Highest sound power level", ""),
    ("ana_sent_most_power", "Sound power there", ""),
];
