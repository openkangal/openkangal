// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of the bearing cases.

use crate::registry::icon::{Icon, Ink::*, Stroke};

pub(super) const ROLLING: &[Icon] = &[
    ("ana_case_rolling", BALLS),
    ("ana_bearing_support", SUPPORT),
    ("ana_bearing_life", LIFE),
];

pub(super) const PLAIN: &[Icon] = &[("ana_case_plain_bearing", FILM)];

/// Two rings with balls between them.
const BALLS: &[Stroke] = &[
    Stroke::Circle(Plain, (0.5, 0.5), 0.42),
    Stroke::Circle(Plain, (0.5, 0.5), 0.18),
    Stroke::Circle(Accent, (0.5, 0.2), 0.09),
    Stroke::Circle(Accent, (0.76, 0.35), 0.09),
    Stroke::Circle(Accent, (0.76, 0.65), 0.09),
    Stroke::Circle(Accent, (0.5, 0.8), 0.09),
    Stroke::Circle(Accent, (0.24, 0.65), 0.09),
    Stroke::Circle(Accent, (0.24, 0.35), 0.09),
];

/// A ring on a spring above the ground.
const SUPPORT: &[Stroke] = &[
    Stroke::Circle(Plain, (0.5, 0.3), 0.22),
    Stroke::Circle(Plain, (0.5, 0.3), 0.1),
    Stroke::Line(
        Accent,
        &[
            (0.5, 0.52),
            (0.36, 0.58),
            (0.64, 0.66),
            (0.36, 0.74),
            (0.64, 0.82),
            (0.5, 0.88),
        ],
    ),
    Stroke::Line(Plain, &[(0.2, 0.9), (0.8, 0.9)]),
];

/// A ball and a clock hand going round it.
const LIFE: &[Stroke] = &[
    Stroke::Circle(Plain, (0.5, 0.5), 0.4),
    Stroke::Line(Accent, &[(0.5, 0.22), (0.5, 0.5), (0.7, 0.6)]),
    Stroke::Dot(Accent, (0.5, 0.5), 0.05),
];

/// A shaft that floats off the middle of its bush.
const FILM: &[Stroke] = &[
    Stroke::Circle(Plain, (0.5, 0.5), 0.42),
    Stroke::Circle(Accent, (0.54, 0.58), 0.28),
    Stroke::Arrow(Plain, (0.54, 0.42), (0.54, 0.74)),
];
