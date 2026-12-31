// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fuel Cell in the window: its command, words, help and icon.

use super::GasCellEngine;
use crate::analysis::GAS_CELL;
use crate::engines::Engine;
use crate::forms::{study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &GAS_CELL,
    engine: Engine::Own(&GasCellEngine),
    entries: None,
    create: |_| study(&GAS_CELL),
    loads: &[],
    group: "",
    texts: TEXT,
    help: HELP,
    icons: &[("ana_case_gas_cell", CASE)],
};

/// Two plates with a membrane between them, gas on both sides, and the current over them.
const CASE: &[Stroke] = &[
    Stroke::Closed(
        Plain,
        &[(0.2, 0.34), (0.38, 0.34), (0.38, 0.92), (0.2, 0.92)],
    ),
    Stroke::Closed(
        Plain,
        &[(0.62, 0.34), (0.8, 0.34), (0.8, 0.92), (0.62, 0.92)],
    ),
    Stroke::Line(Accent, &[(0.5, 0.3), (0.5, 0.96)]),
    Stroke::Line(
        Plain,
        &[(0.29, 0.34), (0.29, 0.12), (0.71, 0.12), (0.71, 0.34)],
    ),
    Stroke::Arrow(Accent, (0.04, 0.63), (0.18, 0.63)),
    Stroke::Arrow(Accent, (0.96, 0.63), (0.82, 0.63)),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_gas_cell", "Fuel Cell", ""),
    (
        "prompt_ana_case_gas_cell",
        "Give the cell, its gases and the current, then OK",
        "",
    ),
    (
        "map_ask_gas_cell",
        "What voltage, power and heat does a fuel cell or an electrolyser have, and how much gas?",
        "",
    ),
    ("f_ana_gcell_works", "It is a", ""),
    ("ana_gcell_cell", "Fuel cell, gives a current", ""),
    ("ana_gcell_electrolyser", "Electrolyser, makes hydrogen", ""),
    ("f_ana_gcell_cells", "Cells behind each other", ""),
    ("f_ana_gcell_area", "Area of a cell", ""),
    ("f_ana_gcell_current", "Current", ""),
    ("f_ana_gcell_temperature", "Temperature", ""),
    (
        "f_ana_gcell_hydrogen_side",
        "Pressure of the hydrogen side, absolute",
        "",
    ),
    (
        "f_ana_gcell_oxygen_side",
        "Pressure of the oxygen side, absolute",
        "",
    ),
    ("f_ana_gcell_oxygen", "Oxygen in the air, dry, %", ""),
    ("f_ana_gcell_moist", "Moisture of the gases, %", ""),
    (
        "f_ana_gcell_platinum",
        "Platinum, cm\u{b2} on a cm\u{b2}",
        "",
    ),
    ("f_ana_gcell_rest", "Current at rest, A/cm\u{b2}", ""),
    ("f_ana_gcell_helps", "Part of the voltage that helps", ""),
    ("f_ana_gcell_membrane", "Membrane, thickness", ""),
    ("f_ana_gcell_contact", "Contacts, ohm cm\u{b2}", ""),
    ("f_ana_gcell_limited", "The oxygen follows only so far", ""),
    ("f_ana_gcell_most", "Largest current, A/cm\u{b2}", ""),
    ("f_ana_gcell_along", "Along the channels", ""),
    (
        "f_ana_gcell_much_hydrogen",
        "Hydrogen fed over what is used",
        "",
    ),
    ("f_ana_gcell_much_air", "Air fed over what is used", ""),
    (
        "f_ana_gcell_makes",
        "Part of the current that makes gas, %",
        "",
    ),
    ("ana_gcell_each", "Voltage of a cell", ""),
    ("ana_gcell_all", "Voltage of all", ""),
    ("ana_gcell_without_loss", "Voltage without loss", ""),
    ("ana_gcell_density", "Current on a cm\u{b2}, A", ""),
    ("ana_gcell_power", "Electric power", ""),
    ("ana_gcell_heat", "Heat to take away", ""),
    ("ana_gcell_efficiency", "Over the upper heat, %", ""),
    ("ana_gcell_hydrogen", "Hydrogen, g/h", ""),
    ("ana_gcell_water", "Water, g/h", ""),
    ("ana_gcell_work", "Work for hydrogen, kWh/kg", ""),
    ("ana_gcell_uneven", "Largest current over the mean", ""),
    ("ana_gcell_table_parts", "What the voltage is made of", ""),
    ("ana_gcell_col_part", "Part", ""),
    ("ana_gcell_col_voltage", "Voltage", ""),
    ("ana_gcell_table_gases", "Gases and water, all cells", ""),
    ("ana_gcell_col_mass", "mg/s", ""),
    ("ana_gcell_col_litres", "l/min as gas, 0 \u{b0}C, 1 atm", ""),
    ("ana_axis_gcell_current", "Current, A/cm\u{b2}", ""),
    ("ana_axis_gcell_power", "Power, W/cm\u{b2}", ""),
    ("ana_axis_gcell_way", "Way along the channel, 0 to 1", ""),
    ("ana_gcell_chart_curve", "Voltage over the current", ""),
    ("ana_gcell_chart_power", "Power over the current", ""),
    ("ana_gcell_chart_along", "Current along the channels", ""),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/gas_cell.rs",
    "crates/kangal-cmd-analysis/src/forms/gas_cell/mod.rs",
    "crates/kangal-battery/src/gas_cell.rs",
    "crates/kangal-battery/src/gas_cell/along.rs",
    "docs/design/gas-cells.md",
];

const HELP: &[ToolHelp] = &[ToolHelp {
    id: "ana_case_gas_cell",
    summary: en("Adds a study of a fuel cell with a membrane, or of an electrolyser: voltage, power, heat to take away, and the gases and water that go in and out."),
    when: en("To size a stack: how many cells of which area, how much cooling, and how much hydrogen and air. It needs no mesh."),
    steps: &[
        en("Click Fuel Cell, choose whether it gives a current or makes hydrogen, and type cells, area and current."),
        en("Type temperature, pressures and moisture, then the platinum and the membrane."),
        en("Click OK, then Compute, and look at the parts of the voltage, the gases and the curve in Results."),
    ],
    inputs: &[
        en("Platinum: cm\u{b2} of its surface on each cm\u{b2} of the cell, often 50 to 300. It is fitted to a measured curve."),
        en("The oxygen follows only so far: the current at which none is left at the platinum. Without it the curve bends down nowhere."),
        en("Along the channels: air loses its oxygen on the way, so that the current is largest at the inlet. The voltage is then that of the whole plate."),
        en("Current at rest and the part of the voltage that helps, of an electrolyser: from its measured curve; there is no usual number."),
        en("Moisture: 100 % is saturated. Dry gases make the membrane a bad conductor."),
    ],
    creates: en("Fuel Cell.n with its solution and sensors; one undo step."),
    shortcuts: NONE,
    tips: en("Heat to Take Away goes into a study of heat or a network with the cooling. It holds from 50 to 100 \u{b0}C, for a membrane of the usual kind. Not computed: hot cells with a ceramic or a melt, water that floods the pores, ageing, and the cell in a mesh. Batteries, which hold their charge inside, are Battery Pack."),
    dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, GAS_CELL); forms::gas_cell -> kangal_battery::gas_cell", FILES, "Analysis::studies (analysis::Study)"),
}];
