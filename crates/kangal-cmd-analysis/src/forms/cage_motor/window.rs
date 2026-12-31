// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cage Motor study in the window: its command, words, help and icon.

use super::CageEngine;
use crate::analysis::CAGE_MOTOR;
use crate::engines::Engine;
use crate::forms::{study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &CAGE_MOTOR,
    engine: Engine::Own(&CageEngine),
    entries: None,
    create: |_| study(&CAGE_MOTOR),
    // Phase is that of Electric Machine.
    loads: &[],
    group: "",
    texts: TEXT,
    help: HELP,
    icons: &[("ana_case_cage", CASE)],
};

/// Bars round a shaft, in a stator.
const CASE: &[Stroke] = &[
    Stroke::Circle(Plain, (0.5, 0.5), 0.44),
    Stroke::Circle(Plain, (0.5, 0.5), 0.3),
    Stroke::Dot(Accent, (0.72, 0.5), 0.05),
    Stroke::Dot(Accent, (0.61, 0.69), 0.05),
    Stroke::Dot(Accent, (0.39, 0.69), 0.05),
    Stroke::Dot(Accent, (0.28, 0.5), 0.05),
    Stroke::Dot(Accent, (0.39, 0.31), 0.05),
    Stroke::Dot(Accent, (0.61, 0.31), 0.05),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_cage", "Cage Motor", ""),
    (
        "prompt_ana_case_cage",
        "Type the pairs of poles, the winding, the rings and the voltage, then OK",
        "",
    ),
    (
        "map_ask_cage",
        "What torque and current has a motor with a cage, from the start to its speed?",
        "",
    ),
    (
        "f_ana_cage_off",
        "Section away from the middle of the iron",
        "",
    ),
    ("f_ana_cage_place", "The rotor turns", ""),
    ("ana_cage_inside", "inside", ""),
    ("ana_cage_outside", "outside", ""),
    ("f_ana_cage_ring", "Area of a ring across its current", ""),
    (
        "f_ana_cage_ring_radius",
        "Radius of the rings (0: that of the bars)",
        "",
    ),
    ("f_ana_cage_voltage", "Voltage between lines, effective", ""),
    ("f_ana_cage_frequency", "Frequency", ""),
    ("ana_cage_slip", "Slip, %", ""),
    ("ana_cage_current", "Current of a line, effective", ""),
    ("ana_cage_cosine", "Power factor", ""),
    ("ana_cage_idle_current", "Current without load", ""),
    ("ana_cage_start_current", "Current at the start", ""),
    ("ana_cage_start_torque", "Torque at the start", ""),
    ("ana_cage_most_slip", "Slip of the largest torque, %", ""),
    ("ana_cage_heat", "Heat of bars and rings", ""),
    ("ana_cage_bar_current", "Current of a bar, effective", ""),
    ("ana_cage_ring_current", "Current of a ring, effective", ""),
    ("f_ana_cage_speed_table", "From speed to standing still", ""),
    ("ana_col_cage_slip", "Slip, %", ""),
    ("ana_col_cage_heat", "Heat of the cage", ""),
    ("ana_col_cage_bar", "Current of a bar", ""),
    ("f_ana_cage_torque_chart", "Torque over the speed", ""),
    ("f_ana_cage_current_chart", "Current over the speed", ""),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/cage_motor.rs",
    "crates/kangal-cmd-analysis/src/forms/cage_motor/mod.rs",
    "crates/kangal-analysis/src/machine/cage.rs",
    "crates/kangal-machine/src/cage/mod.rs",
];

const HELP: &[ToolHelp] = &[ToolHelp {
    id: "ana_case_cage",
    summary: en("Adds a case that computes a motor whose rotor carries a cage of bars and rings: torque, current and heat from standing still to the speed of the field."),
    when: en("For the usual motors on the mains or on a drive without magnets: the current and torque at the start, the largest torque, and what it does at its speed."),
    steps: &[
        en("Draw the iron of rotor and stator, the bars of the cage and the conductors in the slots as bodies. Give the iron a material with a B-H curve, bars and conductors a metal with a resistivity, such as aluminium and copper."),
        en("Click Cage Motor, type the pairs of poles, the winding, the area of a ring, voltage, frequency and speed, and click OK."),
        en("Click Compute. Results shows the numbers at the speed, the curves over the speed, and the flux in the section."),
    ],
    inputs: &[
        en("Pairs of poles: the field turns with 60 times the frequency over them, in rpm."),
        en("The drawing is one of so many alike parts: 1 when all of it is drawn. Bars must not be cut by the sides of a part."),
        en("Area of a ring: across the way its current goes round. The rings are not in the section; they are taken to lie on the iron at both ends."),
        en("Conductors in a slot, coil sides, slots from side to side of a coil and branches: as in Electric Machine; Phase gives them body by body."),
        en("Voltage between lines, effective, as a sine; frequency of the supply."),
        en("Speed: from 0 to that of the field. The numbers and the pictures are those at this speed."),
        en("Loss at 1.5 T and 50 Hz and thickness of a sheet: 0 takes them from the name of a steel such as M270-35A."),
    ],
    creates: en("Cage Motor.n with its loads, solution and sensors; one undo step."),
    shortcuts: NONE,
    tips: en("One wave of the gap joins stator and rotor, each at its own frequency: the crowding of the current in deep bars and full iron are in it, the ripple of the slots is not. The result compares the power through the gap with that of the supply. A Steady Heat study can take the heat of the case."),
    dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, CAGE_MOTOR); forms::cage_motor -> kangal_analysis::machine::compute_cage", FILES, "Analysis::studies (analysis::Study)"),
}];
