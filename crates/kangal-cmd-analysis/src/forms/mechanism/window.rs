// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mechanism study in the window: its commands and icons. The words are in
//! `texts.rs`, the help in `help.rs`.

use super::{help::HELP, lines::joints, texts::TEXT, MechanismEngine};
use crate::analysis::{BELT, CAM, CONTACT, MECHANISM, SPRING, TABLE_FORCE, TEETH};
use crate::engines::Engine;
use crate::forms::{load, study, Window};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &MECHANISM,
    engine: Engine::Own(&MechanismEngine),
    entries: Some(joints),
    create: |_| study(&MECHANISM),
    loads: &[
        |_| load(&CONTACT),
        |_| load(&SPRING),
        |_| load(&TABLE_FORCE),
        |_| load(&TEETH),
        |_| load(&BELT),
        |_| load(&CAM),
    ],
    group: "tb_ana_mechanism",
    texts: TEXT,
    help: HELP,
    icons: &[
        ("ana_case_mechanism", CASE),
        ("ana_mechanism_contact", TOUCH),
        ("ana_mechanism_spring", COIL),
        ("ana_mechanism_force", COURSE),
        ("ana_mechanism_teeth", WHEELS),
        ("ana_mechanism_belt", LOOP),
        ("ana_mechanism_cam", LIFTED),
    ],
};

/// A crank that turns, its rod and the slider on its way.
const CASE: &[Stroke] = &[
    Stroke::Circle(Accent, (0.26, 0.54), 0.18),
    Stroke::Line(Plain, &[(0.26, 0.54), (0.36, 0.39), (0.76, 0.54)]),
    Stroke::Dot(Plain, (0.26, 0.54), 0.035),
    Stroke::Dot(Plain, (0.36, 0.39), 0.035),
    Stroke::Closed(
        Plain,
        &[(0.68, 0.46), (0.86, 0.46), (0.86, 0.62), (0.68, 0.62)],
    ),
    Stroke::Line(Accent, &[(0.56, 0.7), (0.94, 0.7)]),
];

/// A ball on a plate.
const TOUCH: &[Stroke] = &[
    Stroke::Circle(Plain, (0.5, 0.4), 0.24),
    Stroke::Line(Plain, &[(0.12, 0.66), (0.88, 0.66)]),
    Stroke::Line(Accent, &[(0.38, 0.72), (0.38, 0.86)]),
    Stroke::Line(Accent, &[(0.5, 0.72), (0.5, 0.92)]),
    Stroke::Line(Accent, &[(0.62, 0.72), (0.62, 0.86)]),
];

/// A push on a part, and its size as a curve.
const COURSE: &[Stroke] = &[
    Stroke::Closed(Plain, &[(0.1, 0.62), (0.9, 0.62), (0.9, 0.86), (0.1, 0.86)]),
    Stroke::Arrow(Accent, (0.24, 0.2), (0.24, 0.58)),
    Stroke::Line(
        Accent,
        &[
            (0.42, 0.5),
            (0.52, 0.46),
            (0.6, 0.18),
            (0.7, 0.34),
            (0.88, 0.48),
        ],
    ),
];

/// A spring between two plates.
const COIL: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.2, 0.14), (0.8, 0.14)]),
    Stroke::Line(Plain, &[(0.2, 0.86), (0.8, 0.86)]),
    Stroke::Line(
        Accent,
        &[
            (0.5, 0.14),
            (0.5, 0.24),
            (0.34, 0.31),
            (0.66, 0.43),
            (0.34, 0.55),
            (0.66, 0.67),
            (0.5, 0.75),
            (0.5, 0.86),
        ],
    ),
];

/// Two wheels and the push between their teeth.
const WHEELS: &[Stroke] = &[
    Stroke::Circle(Plain, (0.28, 0.5), 0.18),
    Stroke::Circle(Plain, (0.7, 0.5), 0.24),
    Stroke::Dot(Plain, (0.28, 0.5), 0.03),
    Stroke::Dot(Plain, (0.7, 0.5), 0.03),
    Stroke::Arrow(Accent, (0.4, 0.84), (0.52, 0.16)),
];

/// A belt around two wheels.
const LOOP: &[Stroke] = &[
    Stroke::Circle(Plain, (0.24, 0.5), 0.12),
    Stroke::Circle(Plain, (0.72, 0.5), 0.2),
    Stroke::Line(Accent, &[(0.22, 0.36), (0.7, 0.28)]),
    Stroke::Line(Accent, &[(0.22, 0.64), (0.7, 0.72)]),
];

/// A cam under a roller that goes up and down.
const LIFTED: &[Stroke] = &[
    Stroke::Closed(
        Plain,
        &[
            (0.5, 0.44),
            (0.64, 0.6),
            (0.66, 0.74),
            (0.5, 0.88),
            (0.34, 0.74),
            (0.36, 0.6),
        ],
    ),
    Stroke::Dot(Plain, (0.5, 0.72), 0.03),
    Stroke::Circle(Accent, (0.5, 0.35), 0.09),
    Stroke::Arrow(Accent, (0.5, 0.26), (0.5, 0.08)),
];
