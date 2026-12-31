// SPDX-License-Identifier: AGPL-3.0-or-later
//! The icons of plants whose fluid boils and of oil hydraulics.

use crate::registry::icon::{Ink::*, Stroke};

/// A piston under its valves.
pub(super) const DISPLACER: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.2, 0.92), (0.2, 0.22), (0.8, 0.22), (0.8, 0.92)]),
    Stroke::Closed(Plain, &[(0.2, 0.54), (0.8, 0.54), (0.8, 0.7), (0.2, 0.7)]),
    Stroke::Line(Plain, &[(0.5, 0.7), (0.5, 0.94)]),
    Stroke::Arrow(Accent, (0.36, 0.06), (0.36, 0.44)),
    Stroke::Arrow(Accent, (0.64, 0.44), (0.64, 0.06)),
];

/// The widening body of a turbine with a drop of steam's way.
pub(super) const EXPANDER: &[Stroke] = &[
    Stroke::Closed(
        Plain,
        &[(0.24, 0.36), (0.8, 0.12), (0.8, 0.88), (0.24, 0.64)],
    ),
    Stroke::Line(Accent, &[(0.06, 0.12), (0.34, 0.12), (0.34, 0.32)]),
    Stroke::Line(Accent, &[(0.68, 0.82), (0.68, 0.94), (0.94, 0.94)]),
];

pub(super) const CYLINDER: &[Stroke] = &[
    Stroke::Closed(
        Plain,
        &[(0.06, 0.32), (0.66, 0.32), (0.66, 0.68), (0.06, 0.68)],
    ),
    Stroke::Line(Accent, &[(0.34, 0.32), (0.34, 0.68)]),
    Stroke::Line(Accent, &[(0.34, 0.5), (0.94, 0.5)]),
    Stroke::Line(Plain, &[(0.14, 0.68), (0.14, 0.88)]),
    Stroke::Line(Plain, &[(0.58, 0.68), (0.58, 0.88)]),
];

/// Two of its boxes: straight through and crossed.
pub(super) const FOUR_WAY: &[Stroke] = &[
    Stroke::Closed(
        Plain,
        &[(0.06, 0.28), (0.94, 0.28), (0.94, 0.72), (0.06, 0.72)],
    ),
    Stroke::Line(Plain, &[(0.5, 0.28), (0.5, 0.72)]),
    Stroke::Arrow(Accent, (0.18, 0.7), (0.18, 0.32)),
    Stroke::Arrow(Accent, (0.38, 0.32), (0.38, 0.7)),
    Stroke::Arrow(Accent, (0.6, 0.7), (0.84, 0.32)),
    Stroke::Arrow(Accent, (0.6, 0.32), (0.84, 0.7)),
];

/// The sign of a pump that moves a volume.
pub(super) const OIL_PUMP: &[Stroke] = &[
    Stroke::Circle(Plain, (0.5, 0.52), 0.32),
    Stroke::Closed(Accent, &[(0.38, 0.38), (0.5, 0.2), (0.62, 0.38)]),
    Stroke::Line(Plain, &[(0.5, 0.2), (0.5, 0.04)]),
    Stroke::Line(Plain, &[(0.5, 0.84), (0.5, 0.96)]),
];

/// A throat with the arrow of what is set.
pub(super) const FLOW_VALVE: &[Stroke] = &[
    Stroke::Line(
        Plain,
        &[(0.06, 0.32), (0.4, 0.44), (0.6, 0.44), (0.94, 0.32)],
    ),
    Stroke::Line(
        Plain,
        &[(0.06, 0.68), (0.4, 0.56), (0.6, 0.56), (0.94, 0.68)],
    ),
    Stroke::Arrow(Accent, (0.26, 0.88), (0.74, 0.12)),
];
