// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of the studies of waves and of what stands in them.

use crate::registry::icon::{Ink::*, Stroke};

/// A closed box with half a wave in it.
pub(super) const RESONATOR: &[Stroke] = &[
    Stroke::Closed(Plain, &[(0.1, 0.2), (0.9, 0.2), (0.9, 0.8), (0.1, 0.8)]),
    Stroke::Line(
        Accent,
        &[
            (0.1, 0.5),
            (0.2, 0.36),
            (0.3, 0.3),
            (0.4, 0.36),
            (0.5, 0.5),
            (0.6, 0.64),
            (0.7, 0.7),
            (0.8, 0.64),
            (0.9, 0.5),
        ],
    ),
];

/// A guide that is open at both ends, with a wave going through.
pub(super) const PORTS: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.08, 0.25), (0.92, 0.25)]),
    Stroke::Line(Plain, &[(0.08, 0.75), (0.92, 0.75)]),
    Stroke::Line(
        Accent,
        &[
            (0.12, 0.5),
            (0.22, 0.36),
            (0.36, 0.64),
            (0.5, 0.36),
            (0.6, 0.5),
        ],
    ),
    Stroke::Arrow(Accent, (0.6, 0.5), (0.9, 0.5)),
];

/// A dipole with waves to both sides.
pub(super) const ANTENNA: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.5, 0.1), (0.5, 0.45)]),
    Stroke::Line(Plain, &[(0.5, 0.55), (0.5, 0.9)]),
    Stroke::Line(Accent, &[(0.66, 0.3), (0.72, 0.5), (0.66, 0.7)]),
    Stroke::Line(Accent, &[(0.8, 0.2), (0.9, 0.5), (0.8, 0.8)]),
    Stroke::Line(Accent, &[(0.34, 0.3), (0.28, 0.5), (0.34, 0.7)]),
    Stroke::Line(Accent, &[(0.2, 0.2), (0.1, 0.5), (0.2, 0.8)]),
];

/// Two wires with a capacitor between them.
pub(super) const CONDUCTORS: &[Stroke] = &[
    Stroke::Circle(Plain, (0.22, 0.5), 0.14),
    Stroke::Circle(Plain, (0.78, 0.5), 0.14),
    Stroke::Line(Accent, &[(0.36, 0.5), (0.46, 0.5)]),
    Stroke::Line(Accent, &[(0.46, 0.34), (0.46, 0.66)]),
    Stroke::Line(Accent, &[(0.54, 0.34), (0.54, 0.66)]),
    Stroke::Line(Accent, &[(0.54, 0.5), (0.64, 0.5)]),
];

/// A wave into the open end of a guide.
pub(super) const PORT: &[Stroke] = &[
    Stroke::Closed(Plain, &[(0.5, 0.2), (0.62, 0.12), (0.62, 0.72), (0.5, 0.8)]),
    Stroke::Line(Plain, &[(0.62, 0.12), (0.94, 0.12)]),
    Stroke::Line(Plain, &[(0.62, 0.72), (0.94, 0.72)]),
    Stroke::Arrow(Accent, (0.08, 0.46), (0.48, 0.46)),
];

/// A source between two pieces of metal.
pub(super) const GAP: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.1, 0.18), (0.9, 0.18)]),
    Stroke::Line(Plain, &[(0.1, 0.82), (0.9, 0.82)]),
    Stroke::Line(Accent, &[(0.5, 0.18), (0.5, 0.34)]),
    Stroke::Circle(Accent, (0.5, 0.5), 0.16),
    Stroke::Line(Accent, &[(0.5, 0.66), (0.5, 0.82)]),
];

/// A wave thrown back by a wall.
pub(super) const WALL: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.8, 0.1), (0.8, 0.9)]),
    Stroke::Line(Plain, &[(0.8, 0.3), (0.92, 0.18)]),
    Stroke::Line(Plain, &[(0.8, 0.56), (0.92, 0.44)]),
    Stroke::Line(Plain, &[(0.8, 0.82), (0.92, 0.7)]),
    Stroke::Line(Accent, &[(0.14, 0.2), (0.78, 0.5)]),
    Stroke::Arrow(Accent, (0.78, 0.5), (0.14, 0.8)),
];

/// A slab of layers a wave goes through and gets shorter in.
pub(super) const MATERIAL: &[Stroke] = &[
    Stroke::Closed(Plain, &[(0.3, 0.14), (0.7, 0.14), (0.7, 0.86), (0.3, 0.86)]),
    Stroke::Line(Accent, &[(0.06, 0.5), (0.18, 0.34), (0.3, 0.5)]),
    Stroke::Line(
        Accent,
        &[
            (0.3, 0.5),
            (0.37, 0.64),
            (0.44, 0.38),
            (0.51, 0.62),
            (0.58, 0.4),
            (0.7, 0.5),
        ],
    ),
    Stroke::Line(Accent, &[(0.7, 0.5), (0.82, 0.62), (0.94, 0.5)]),
];

/// A wave from one side that goes off a ball to all others.
pub(super) const BODY: &[Stroke] = &[
    Stroke::Circle(Plain, (0.56, 0.5), 0.16),
    Stroke::Arrow(Accent, (0.06, 0.5), (0.36, 0.5)),
    Stroke::Line(Accent, &[(0.14, 0.36), (0.14, 0.64)]),
    Stroke::Line(Accent, &[(0.74, 0.28), (0.82, 0.5), (0.74, 0.72)]),
    Stroke::Line(Accent, &[(0.84, 0.18), (0.94, 0.5), (0.84, 0.82)]),
];

/// Equal pieces in a row; of a wave a part goes back and a part through.
pub(super) const PATTERN: &[Stroke] = &[
    Stroke::Closed(
        Plain,
        &[(0.06, 0.46), (0.22, 0.46), (0.22, 0.56), (0.06, 0.56)],
    ),
    Stroke::Closed(
        Plain,
        &[(0.42, 0.46), (0.58, 0.46), (0.58, 0.56), (0.42, 0.56)],
    ),
    Stroke::Closed(
        Plain,
        &[(0.78, 0.46), (0.94, 0.46), (0.94, 0.56), (0.78, 0.56)],
    ),
    Stroke::Arrow(Accent, (0.14, 0.08), (0.32, 0.42)),
    Stroke::Arrow(Accent, (0.34, 0.42), (0.52, 0.08)),
    Stroke::Arrow(Accent, (0.34, 0.6), (0.52, 0.94)),
];

/// A wire with an arrow into its one end, and out of the other.
pub(super) const START: &[Stroke] = &[
    Stroke::Line(
        Plain,
        &[(0.94, 0.36), (0.44, 0.36), (0.44, 0.64), (0.94, 0.64)],
    ),
    Stroke::Dot(Accent, (0.44, 0.5), 0.05),
    Stroke::Arrow(Accent, (0.06, 0.5), (0.4, 0.5)),
];
pub(super) const END: &[Stroke] = &[
    Stroke::Line(
        Plain,
        &[(0.06, 0.36), (0.56, 0.36), (0.56, 0.64), (0.06, 0.64)],
    ),
    Stroke::Dot(Accent, (0.56, 0.5), 0.05),
    Stroke::Arrow(Accent, (0.6, 0.5), (0.94, 0.5)),
];

/// A pulse before a wall, and a smaller one behind it.
pub(super) const PULSE: &[Stroke] = &[
    Stroke::Closed(
        Plain,
        &[(0.48, 0.12), (0.6, 0.12), (0.6, 0.88), (0.48, 0.88)],
    ),
    Stroke::Line(
        Accent,
        &[
            (0.04, 0.5),
            (0.14, 0.5),
            (0.22, 0.2),
            (0.3, 0.8),
            (0.36, 0.5),
            (0.44, 0.5),
        ],
    ),
    Stroke::Line(
        Accent,
        &[
            (0.64, 0.5),
            (0.72, 0.5),
            (0.78, 0.38),
            (0.84, 0.62),
            (0.88, 0.5),
            (0.96, 0.5),
        ],
    ),
];

/// Two wires over metal, one heard in the other.
pub(super) const CABLES: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.06, 0.24), (0.94, 0.24)]),
    Stroke::Line(Plain, &[(0.06, 0.52), (0.94, 0.52)]),
    Stroke::Line(Plain, &[(0.06, 0.84), (0.94, 0.84)]),
    Stroke::Arrow(Accent, (0.36, 0.26), (0.36, 0.5)),
    Stroke::Arrow(Accent, (0.64, 0.26), (0.64, 0.5)),
];
