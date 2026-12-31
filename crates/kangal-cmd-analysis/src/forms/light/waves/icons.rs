// SPDX-License-Identifier: AGPL-3.0-or-later
//! Icons of Thin Layers, Light Guide and Grating Orders.

use crate::registry::icon::{Icon, Ink::*, Stroke};

pub(super) const LAYERS: &[Icon] = &[
    ("ana_case_light_layers", LAYERS_CASE),
    ("ana_thin_layers", STACK),
];
pub(super) const GUIDE: &[Icon] = &[("ana_case_light_guide", GUIDE_CASE)];
pub(super) const GRATING: &[Icon] = &[("ana_case_light_grating", GRATING_CASE)];

/// A ray thrown back and let through by two layers.
const LAYERS_CASE: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.08, 0.46), (0.92, 0.46)]),
    Stroke::Line(Plain, &[(0.08, 0.58), (0.92, 0.58)]),
    Stroke::Line(Plain, &[(0.08, 0.7), (0.92, 0.7)]),
    Stroke::Line(Accent, &[(0.12, 0.08), (0.44, 0.46)]),
    Stroke::Arrow(Accent, (0.44, 0.46), (0.76, 0.08)),
    Stroke::Arrow(Accent, (0.44, 0.7), (0.62, 0.94)),
];

/// Layers seen from their side.
const STACK: &[Stroke] = &[
    Stroke::Closed(Plain, &[(0.1, 0.2), (0.9, 0.2), (0.9, 0.36), (0.1, 0.36)]),
    Stroke::Closed(
        Accent,
        &[(0.1, 0.42), (0.9, 0.42), (0.9, 0.58), (0.1, 0.58)],
    ),
    Stroke::Closed(Plain, &[(0.1, 0.64), (0.9, 0.64), (0.9, 0.8), (0.1, 0.8)]),
];

/// Light that runs to and fro between two walls.
const GUIDE_CASE: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.06, 0.32), (0.94, 0.32)]),
    Stroke::Line(Plain, &[(0.06, 0.68), (0.94, 0.68)]),
    Stroke::Line(
        Accent,
        &[(0.06, 0.5), (0.22, 0.32), (0.5, 0.68), (0.78, 0.32)],
    ),
    Stroke::Arrow(Accent, (0.78, 0.32), (0.94, 0.5)),
];

/// Grooves and three orders.
const GRATING_CASE: &[Stroke] = &[
    Stroke::Line(
        Plain,
        &[
            (0.06, 0.62),
            (0.06, 0.5),
            (0.22, 0.5),
            (0.22, 0.62),
            (0.38, 0.62),
            (0.38, 0.5),
            (0.54, 0.5),
            (0.54, 0.62),
            (0.7, 0.62),
            (0.7, 0.5),
            (0.86, 0.5),
            (0.86, 0.62),
            (0.94, 0.62),
        ],
    ),
    Stroke::Line(Accent, &[(0.5, 0.06), (0.5, 0.46)]),
    Stroke::Arrow(Accent, (0.5, 0.66), (0.5, 0.95)),
    Stroke::Arrow(Accent, (0.5, 0.66), (0.2, 0.92)),
    Stroke::Arrow(Accent, (0.5, 0.66), (0.8, 0.92)),
];
