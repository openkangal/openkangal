// SPDX-License-Identifier: AGPL-3.0-or-later
//! Electric Machine study in the window: its commands and icons.

use super::help::HELP;
use super::words::TEXT;
use super::MachineEngine;
use crate::analysis::MACHINE;
use crate::engines::Engine;
use crate::forms::{load, study, Window};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &MACHINE,
    engine: Engine::Own(&MachineEngine),
    entries: None,
    create: |_| study(&MACHINE),
    // The magnets are those of Magnetic Field.
    loads: &[|_| load(MACHINE.loads[0])],
    group: "tb_ana_machine",
    texts: TEXT,
    help: HELP,
    icons: &[("ana_case_machine", CASE), ("ana_machine_phase", PHASE)],
};

/// A rotor of four poles in a stator with teeth.
const CASE: &[Stroke] = &[
    Stroke::Circle(Plain, (0.5, 0.5), 0.44),
    Stroke::Circle(Accent, (0.5, 0.5), 0.2),
    Stroke::Line(Accent, &[(0.36, 0.36), (0.64, 0.64)]),
    Stroke::Line(Accent, &[(0.64, 0.36), (0.36, 0.64)]),
    Stroke::Line(Plain, &[(0.5, 0.06), (0.5, 0.24)]),
    Stroke::Line(Plain, &[(0.5, 0.76), (0.5, 0.94)]),
    Stroke::Line(Plain, &[(0.06, 0.5), (0.24, 0.5)]),
    Stroke::Line(Plain, &[(0.76, 0.5), (0.94, 0.5)]),
];

/// Two sides of a coil in their slots, one towards the eye and one away.
const PHASE: &[Stroke] = &[
    Stroke::Line(
        Plain,
        &[
            (0.08, 0.2),
            (0.08, 0.84),
            (0.44, 0.84),
            (0.44, 0.2),
            (0.56, 0.2),
            (0.56, 0.84),
            (0.92, 0.84),
            (0.92, 0.2),
        ],
    ),
    Stroke::Circle(Accent, (0.26, 0.54), 0.14),
    Stroke::Dot(Accent, (0.26, 0.54), 0.04),
    Stroke::Circle(Accent, (0.74, 0.54), 0.14),
    Stroke::Line(Accent, &[(0.64, 0.44), (0.84, 0.64)]),
    Stroke::Line(Accent, &[(0.84, 0.44), (0.64, 0.64)]),
];
