// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of the studies of circuit boards.

use crate::registry::icon::{Icon, Ink::*, Stroke};

pub(super) const COOLED: &[Icon] = &[
    ("ana_case_board", CASE),
    ("ana_board_part", PART),
    ("ana_board_copper", COPPER),
    ("ana_board_vias", VIAS),
    ("ana_board_body", BODY),
    ("ana_board_event", EVENT),
];

pub(super) const SHAKEN: &[Icon] = &[("ana_case_board_shaken", SHAKING)];

pub(super) const PRESSED: &[Icon] = &[
    ("ana_case_board_pressed", BENDING),
    ("ana_board_needle", NEEDLE),
];

pub(super) const TABLE: &[Icon] = &[("ana_board_parts", PARTS)];

/// Rows of a table, a chip at the head of each.
const PARTS: &[Stroke] = &[
    Stroke::Closed(
        Plain,
        &[(0.08, 0.12), (0.92, 0.12), (0.92, 0.88), (0.08, 0.88)],
    ),
    Stroke::Line(Plain, &[(0.08, 0.38), (0.92, 0.38)]),
    Stroke::Line(Plain, &[(0.08, 0.62), (0.92, 0.62)]),
    Stroke::Line(Plain, &[(0.4, 0.12), (0.4, 0.88)]),
    Stroke::Closed(
        Accent,
        &[(0.17, 0.2), (0.31, 0.2), (0.31, 0.3), (0.17, 0.3)],
    ),
    Stroke::Closed(
        Accent,
        &[(0.17, 0.45), (0.31, 0.45), (0.31, 0.55), (0.17, 0.55)],
    ),
    Stroke::Closed(
        Accent,
        &[(0.17, 0.7), (0.31, 0.7), (0.31, 0.8), (0.17, 0.8)],
    ),
];

/// The board seen from above.
const EDGE: Stroke = Stroke::Closed(Plain, &[(0.08, 0.2), (0.92, 0.2), (0.92, 0.8), (0.08, 0.8)]);

/// A chip on a board with heat that rises from it.
const CASE: &[Stroke] = &[
    Stroke::Closed(
        Plain,
        &[(0.06, 0.72), (0.94, 0.72), (0.94, 0.84), (0.06, 0.84)],
    ),
    Stroke::Closed(
        Plain,
        &[(0.28, 0.54), (0.72, 0.54), (0.72, 0.72), (0.28, 0.72)],
    ),
    Stroke::Line(
        Accent,
        &[(0.36, 0.46), (0.3, 0.36), (0.42, 0.26), (0.36, 0.14)],
    ),
    Stroke::Line(
        Accent,
        &[(0.62, 0.46), (0.56, 0.36), (0.68, 0.26), (0.62, 0.14)],
    ),
];

/// A chip with its leads.
const PART: &[Stroke] = &[
    Stroke::Closed(
        Accent,
        &[(0.28, 0.24), (0.72, 0.24), (0.72, 0.76), (0.28, 0.76)],
    ),
    Stroke::Line(Plain, &[(0.12, 0.34), (0.28, 0.34)]),
    Stroke::Line(Plain, &[(0.12, 0.5), (0.28, 0.5)]),
    Stroke::Line(Plain, &[(0.12, 0.66), (0.28, 0.66)]),
    Stroke::Line(Plain, &[(0.72, 0.34), (0.88, 0.34)]),
    Stroke::Line(Plain, &[(0.72, 0.5), (0.88, 0.5)]),
    Stroke::Line(Plain, &[(0.72, 0.66), (0.88, 0.66)]),
    Stroke::Dot(Plain, (0.37, 0.33), 0.04),
];

/// Two tracks that end in pads.
const COPPER: &[Stroke] = &[
    EDGE,
    Stroke::Line(Accent, &[(0.24, 0.36), (0.5, 0.36), (0.72, 0.58)]),
    Stroke::Dot(Accent, (0.24, 0.36), 0.06),
    Stroke::Dot(Accent, (0.74, 0.6), 0.06),
    Stroke::Line(Accent, &[(0.24, 0.62), (0.46, 0.62)]),
    Stroke::Dot(Accent, (0.24, 0.62), 0.06),
];

/// Rings in a row.
const VIAS: &[Stroke] = &[
    EDGE,
    Stroke::Circle(Accent, (0.3, 0.38), 0.07),
    Stroke::Circle(Accent, (0.5, 0.38), 0.07),
    Stroke::Circle(Accent, (0.7, 0.38), 0.07),
    Stroke::Circle(Accent, (0.3, 0.62), 0.07),
    Stroke::Circle(Accent, (0.5, 0.62), 0.07),
    Stroke::Circle(Accent, (0.7, 0.62), 0.07),
];

/// The board with holes in its corners.
const BODY: &[Stroke] = &[
    Stroke::Closed(
        Accent,
        &[(0.08, 0.2), (0.92, 0.2), (0.92, 0.8), (0.08, 0.8)],
    ),
    Stroke::Circle(Plain, (0.2, 0.32), 0.05),
    Stroke::Circle(Plain, (0.8, 0.32), 0.05),
    Stroke::Circle(Plain, (0.2, 0.68), 0.05),
    Stroke::Circle(Plain, (0.8, 0.68), 0.05),
];

/// A bowed board between two posts, with a chip on it.
const SHAKING: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.1, 0.5), (0.1, 0.86)]),
    Stroke::Line(Plain, &[(0.9, 0.5), (0.9, 0.86)]),
    Stroke::Line(
        Accent,
        &[
            (0.1, 0.5),
            (0.3, 0.38),
            (0.5, 0.34),
            (0.7, 0.38),
            (0.9, 0.5),
        ],
    ),
    Stroke::Line(Plain, &[(0.1, 0.5), (0.9, 0.5)]),
    Stroke::Closed(
        Plain,
        &[(0.38, 0.2), (0.62, 0.2), (0.62, 0.34), (0.38, 0.34)],
    ),
    Stroke::Arrow(Accent, (0.5, 0.56), (0.5, 0.84)),
];

/// Warm and cold in turn over a board.
const EVENT: &[Stroke] = &[
    Stroke::Closed(
        Plain,
        &[(0.08, 0.76), (0.92, 0.76), (0.92, 0.88), (0.08, 0.88)],
    ),
    Stroke::Line(
        Accent,
        &[
            (0.1, 0.6),
            (0.24, 0.6),
            (0.24, 0.18),
            (0.44, 0.18),
            (0.44, 0.6),
            (0.62, 0.6),
            (0.62, 0.32),
            (0.78, 0.32),
            (0.78, 0.6),
            (0.9, 0.6),
        ],
    ),
];

/// A board between two posts, bent by a needle.
const BENDING: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.12, 0.44), (0.12, 0.86)]),
    Stroke::Line(Plain, &[(0.88, 0.44), (0.88, 0.86)]),
    Stroke::Line(
        Accent,
        &[
            (0.12, 0.44),
            (0.32, 0.58),
            (0.5, 0.64),
            (0.68, 0.58),
            (0.88, 0.44),
        ],
    ),
    Stroke::Arrow(Plain, (0.5, 0.12), (0.5, 0.58)),
];

/// A needle on a board.
const NEEDLE: &[Stroke] = &[
    Stroke::Closed(
        Plain,
        &[(0.08, 0.66), (0.92, 0.66), (0.92, 0.8), (0.08, 0.8)],
    ),
    Stroke::Arrow(Accent, (0.5, 0.12), (0.5, 0.64)),
];
