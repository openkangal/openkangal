// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mould Filling study in the window: its commands and icons.

use super::help::HELP;
use super::words::TEXT;
use super::MouldingEngine;
use crate::analysis::MOULDING;
use crate::engines::Engine;
use crate::forms::{load, study, Window};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &MOULDING,
    engine: Engine::Mesh(&MouldingEngine),
    entries: None,
    create: |_| study(&MOULDING),
    loads: &[|_| load(MOULDING.loads[0]), |_| load(MOULDING.loads[1])],
    group: "tb_ana_moulding",
    texts: TEXT,
    help: HELP,
    icons: &[
        ("ana_case_moulding", CASE),
        ("ana_mould_gate", GATE),
        ("ana_mould_runner", RUNNER),
    ],
};

/// Two halves of a mould and the melt that is on its way between them.
const CASE: &[Stroke] = &[
    Stroke::Line(
        Plain,
        &[(0.06, 0.1), (0.06, 0.36), (0.94, 0.36), (0.94, 0.1)],
    ),
    Stroke::Line(
        Plain,
        &[(0.06, 0.9), (0.06, 0.62), (0.94, 0.62), (0.94, 0.9)],
    ),
    Stroke::Arrow(Accent, (0.5, 0.04), (0.5, 0.34)),
    Stroke::Line(
        Accent,
        &[
            (0.3, 0.4),
            (0.22, 0.49),
            (0.3, 0.58),
            (0.7, 0.58),
            (0.78, 0.49),
            (0.7, 0.4),
        ],
    ),
];

/// A channel that forks to two parts.
const RUNNER: &[Stroke] = &[
    Stroke::Line(Accent, &[(0.5, 0.06), (0.5, 0.42)]),
    Stroke::Line(
        Accent,
        &[(0.24, 0.58), (0.24, 0.42), (0.76, 0.42), (0.76, 0.58)],
    ),
    Stroke::Closed(
        Plain,
        &[(0.08, 0.58), (0.4, 0.58), (0.4, 0.92), (0.08, 0.92)],
    ),
    Stroke::Closed(
        Plain,
        &[(0.6, 0.58), (0.92, 0.58), (0.92, 0.92), (0.6, 0.92)],
    ),
];

/// A nozzle that stands on a wall.
const GATE: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.08, 0.7), (0.92, 0.7)]),
    Stroke::Line(Plain, &[(0.08, 0.88), (0.92, 0.88)]),
    Stroke::Line(Plain, &[(0.24, 0.08), (0.24, 0.3), (0.42, 0.68)]),
    Stroke::Line(Plain, &[(0.76, 0.08), (0.76, 0.3), (0.58, 0.68)]),
    Stroke::Arrow(Accent, (0.5, 0.1), (0.5, 0.78)),
];
