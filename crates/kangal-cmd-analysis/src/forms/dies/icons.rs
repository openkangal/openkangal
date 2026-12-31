// SPDX-License-Identifier: AGPL-3.0-or-later
//! Icons of Dies and Screws and of Blown Sheet.

use crate::registry::icon::{Icon, Ink::*, Stroke};

pub(super) const DIES: &[Icon] = &[
    ("ana_case_dies", DIE),
    ("ana_die_outlets", OUTLETS),
    ("ana_measured_flow", CURVE),
];
pub(super) const BLOWN: &[Icon] = &[("ana_case_blown_sheet", SHEET)];

/// A room that narrows to a slot, and the strand out of it.
const DIE: &[Stroke] = &[
    Stroke::Line(
        Plain,
        &[(0.06, 0.14), (0.3, 0.14), (0.46, 0.42), (0.68, 0.42)],
    ),
    Stroke::Line(
        Plain,
        &[(0.06, 0.86), (0.3, 0.86), (0.46, 0.58), (0.68, 0.58)],
    ),
    Stroke::Line(Accent, &[(0.12, 0.5), (0.7, 0.5)]),
    Stroke::Arrow(Accent, (0.7, 0.5), (0.95, 0.5)),
];

/// One room and three ways out of it.
const OUTLETS: &[Stroke] = &[
    Stroke::Closed(Plain, &[(0.1, 0.12), (0.4, 0.12), (0.4, 0.88), (0.1, 0.88)]),
    Stroke::Arrow(Accent, (0.4, 0.26), (0.7, 0.26)),
    Stroke::Arrow(Accent, (0.4, 0.5), (0.92, 0.5)),
    Stroke::Arrow(Accent, (0.4, 0.74), (0.8, 0.74)),
];

/// Points of a curve that bends over.
const CURVE: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.12, 0.08), (0.12, 0.88), (0.94, 0.88)]),
    Stroke::Line(
        Accent,
        &[(0.16, 0.82), (0.3, 0.54), (0.52, 0.34), (0.88, 0.2)],
    ),
];

/// A sheet that hangs in a mould.
const SHEET: &[Stroke] = &[
    Stroke::Line(
        Plain,
        &[
            (0.06, 0.2),
            (0.22, 0.2),
            (0.22, 0.9),
            (0.78, 0.9),
            (0.78, 0.2),
            (0.94, 0.2),
        ],
    ),
    Stroke::Line(
        Accent,
        &[
            (0.22, 0.2),
            (0.27, 0.5),
            (0.5, 0.72),
            (0.73, 0.5),
            (0.78, 0.2),
        ],
    ),
    Stroke::Arrow(Accent, (0.5, 0.12), (0.5, 0.56)),
];
