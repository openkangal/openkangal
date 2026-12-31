// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of the studies of batteries.

use crate::registry::icon::{Icon, Ink::*, Stroke};

pub(super) const PACK: &[Icon] = &[("ana_case_battery_pack", RACK), ("ana_battery_cells", CELL)];

pub(super) const SAFETY: &[Icon] = &[("ana_case_battery_safety", SPREAD)];

pub(super) const LAYERS: &[Icon] = &[("ana_case_cell_layers", STACK)];

pub(super) const AGEING: &[Icon] = &[("ana_case_cell_ageing", FADE)];

/// Three cells side by side with a rail over them.
const RACK: &[Stroke] = &[
    Stroke::Closed(Plain, &[(0.08, 0.3), (0.3, 0.3), (0.3, 0.88), (0.08, 0.88)]),
    Stroke::Closed(
        Plain,
        &[(0.39, 0.3), (0.61, 0.3), (0.61, 0.88), (0.39, 0.88)],
    ),
    Stroke::Closed(Plain, &[(0.7, 0.3), (0.92, 0.3), (0.92, 0.88), (0.7, 0.88)]),
    Stroke::Line(
        Accent,
        &[(0.19, 0.3), (0.19, 0.16), (0.81, 0.16), (0.81, 0.3)],
    ),
    Stroke::Line(Accent, &[(0.5, 0.16), (0.5, 0.3)]),
];

/// One cell with its pole and a plus.
const CELL: &[Stroke] = &[
    Stroke::Closed(Plain, &[(0.3, 0.22), (0.7, 0.22), (0.7, 0.92), (0.3, 0.92)]),
    Stroke::Closed(
        Plain,
        &[(0.42, 0.12), (0.58, 0.12), (0.58, 0.22), (0.42, 0.22)],
    ),
    Stroke::Line(Accent, &[(0.5, 0.36), (0.5, 0.6)]),
    Stroke::Line(Accent, &[(0.38, 0.48), (0.62, 0.48)]),
];

/// A flame in one cell, a barrier, and the cell behind it.
const SPREAD: &[Stroke] = &[
    Stroke::Closed(
        Plain,
        &[(0.06, 0.2), (0.36, 0.2), (0.36, 0.88), (0.06, 0.88)],
    ),
    Stroke::Closed(
        Plain,
        &[(0.64, 0.2), (0.94, 0.2), (0.94, 0.88), (0.64, 0.88)],
    ),
    Stroke::Line(Plain, &[(0.5, 0.1), (0.5, 0.94)]),
    Stroke::Closed(
        Accent,
        &[
            (0.21, 0.36),
            (0.3, 0.58),
            (0.25, 0.74),
            (0.17, 0.74),
            (0.12, 0.58),
        ],
    ),
];

/// Two electrodes with a separator between them.
const STACK: &[Stroke] = &[
    Stroke::Closed(
        Plain,
        &[(0.08, 0.14), (0.4, 0.14), (0.4, 0.86), (0.08, 0.86)],
    ),
    Stroke::Closed(
        Plain,
        &[(0.6, 0.14), (0.92, 0.14), (0.92, 0.86), (0.6, 0.86)],
    ),
    Stroke::Line(Accent, &[(0.5, 0.08), (0.5, 0.92)]),
    Stroke::Dot(Plain, (0.18, 0.3), 0.04),
    Stroke::Dot(Plain, (0.24, 0.62), 0.04),
    Stroke::Dot(Plain, (0.7, 0.36), 0.04),
    Stroke::Dot(Plain, (0.76, 0.68), 0.04),
];

/// The capacity goes down over the years.
const FADE: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.12, 0.08), (0.12, 0.88), (0.94, 0.88)]),
    Stroke::Line(
        Accent,
        &[
            (0.12, 0.2),
            (0.28, 0.36),
            (0.5, 0.48),
            (0.72, 0.56),
            (0.92, 0.62),
        ],
    ),
];
