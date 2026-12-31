// SPDX-License-Identifier: AGPL-3.0-or-later
//! Vehicle over a Course in the window: its command, words, help and icon.

use super::VehicleEngine;
use crate::analysis::VEHICLE;
use crate::engines::Engine;
use crate::forms::{study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &VEHICLE,
    engine: Engine::Own(&VehicleEngine),
    entries: None,
    create: |_| study(&VEHICLE),
    loads: &[],
    group: "",
    texts: TEXT,
    help: HELP,
    icons: &[("ana_case_vehicle", CASE)],
};

/// Two wheels under a body, and the course of its speed.
const CASE: &[Stroke] = &[
    Stroke::Line(
        Accent,
        &[
            (0.08, 0.4),
            (0.26, 0.14),
            (0.56, 0.14),
            (0.7, 0.28),
            (0.92, 0.4),
        ],
    ),
    Stroke::Closed(
        Plain,
        &[(0.08, 0.5), (0.92, 0.5), (0.92, 0.74), (0.08, 0.74)],
    ),
    Stroke::Circle(Plain, (0.28, 0.78), 0.12),
    Stroke::Circle(Plain, (0.72, 0.78), 0.12),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_vehicle", "Vehicle over a Course", ""),
    (
        "prompt_ana_case_vehicle",
        "Give the speed over time and the vehicle, then OK",
        "",
    ),
    (
        "map_ask_vehicle",
        "How much energy does a car, truck or train take over a course of speed?",
        "",
    ),
    ("f_ana_veh_course", "s and speed, in pairs", ""),
    ("ana_axis_veh_speed", "Speed", ""),
    ("f_ana_veh_unit", "Speeds of the course are in", ""),
    ("ana_veh_km_h", "km/h", ""),
    ("ana_veh_m_s", "m/s", ""),
    ("f_ana_veh_mass", "Mass, loaded", ""),
    (
        "f_ana_veh_turning",
        "What wheels and gears add by turning",
        "",
    ),
    ("f_ana_veh_road", "What holds it back", ""),
    ("ana_veh_parts", "by rolling and air", ""),
    ("ana_veh_coasted", "from a coasting test", ""),
    ("f_ana_veh_rolling", "Rolling number", ""),
    (
        "f_ana_veh_area",
        "Area from ahead times the drag number",
        "",
    ),
    ("f_ana_veh_air", "Density of the air", ""),
    ("f_ana_veh_wind", "Wind from ahead", ""),
    ("f_ana_veh_held", "Force at standstill", ""),
    ("f_ana_veh_by_speed", "Times the speed, N s/m", ""),
    (
        "f_ana_veh_by_square",
        "Times the square of the speed, N s\u{b2}/m\u{b2}",
        "",
    ),
    ("f_ana_veh_slope", "Slope, uphill above 0", ""),
    (
        "f_ana_veh_through",
        "Part of the work that comes through to the wheels",
        "",
    ),
    (
        "f_ana_veh_back",
        "Part of the braking work that comes back",
        "",
    ),
    ("f_ana_veh_others", "Power for all else", ""),
    (
        "f_ana_veh_most_power",
        "Largest power at the wheels (0: no limit)",
        "",
    ),
    (
        "f_ana_veh_most_force",
        "Largest force at the wheels (0: no limit)",
        "",
    ),
    ("f_ana_veh_source", "It is driven by", ""),
    ("ana_veh_battery", "a battery", ""),
    ("ana_veh_engine", "an engine", ""),
    ("ana_veh_both", "both", ""),
    (
        "f_ana_veh_voltage",
        "Voltage of the battery without load",
        "",
    ),
    ("f_ana_veh_resistance", "Resistance of the battery", ""),
    ("f_ana_veh_idle", "Fuel of the engine at no load", ""),
    ("f_ana_veh_by_power", "More fuel for each W it gives, W", ""),
    ("f_ana_veh_bent", "And for each kW\u{b2}, W", ""),
    ("f_ana_veh_rests", "It is off where nothing is asked", ""),
    ("f_ana_veh_coast_from", "Coasting begins at", ""),
    ("ana_veh_way", "Way", ""),
    ("ana_veh_wheels_each", "At the wheels, kWh on 100 km", ""),
    (
        "ana_veh_battery_each",
        "From the battery, kWh on 100 km",
        "",
    ),
    ("ana_veh_fuel_each", "In the fuel, MJ on 100 km", ""),
    ("ana_veh_alone_each", "Had the engine done it alone", ""),
    (
        "ana_veh_worth",
        "A J of the battery counts so many of fuel",
        "",
    ),
    ("ana_veh_most_power", "Largest power at the wheels", ""),
    ("ana_veh_most_force", "Largest force at the wheels", ""),
    ("ana_veh_coasts", "It coasts for", ""),
    ("ana_veh_coasts_time", "and for a time of", ""),
    ("ana_veh_table_goes", "Where it goes", ""),
    ("ana_veh_col_where", "Where", ""),
    ("ana_veh_col_energy", "Energy, kJ", ""),
    ("ana_veh_col_share", "Of all, %", ""),
    ("ana_veh_chart_speed", "Speed over the course", ""),
    ("ana_veh_chart_power", "Power at the wheels", ""),
    ("ana_axis_veh_power", "Power", ""),
    ("ana_veh_chart_battery", "What the battery gave", ""),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/vehicle.rs",
    "crates/kangal-cmd-analysis/src/forms/vehicle/mod.rs",
    "crates/kangal-vehicle/src/run.rs",
    "crates/kangal-vehicle/src/road.rs",
];

const HELP: &[ToolHelp] = &[ToolHelp {
    id: "ana_case_vehicle",
    summary: en("Adds a study that takes a road or rail vehicle over a course of speed: energy on 100 km, where it goes, the largest power and force, and how far it coasts."),
    when: en("To size a battery, a motor or an engine, or to see what mass, air and rolling cost over a test course or a line."),
    steps: &[
        en("Click Vehicle over a Course and give the speed over time: type, paste or read a file with time in s and speed in two columns. Agencies publish such courses as text."),
        en("Type mass, rolling and air, or the three numbers of a coasting test, then what drives it, and click OK."),
        en("Click Compute and read the energies, the table of where they go and the curves in Results."),
    ],
    inputs: &[
        en("What wheels and gears add: their inertia over the square of the rolling radius. A first guess for a car is 0.04 of the mass, and more in low gears."),
        en("Work that comes through: gears times motor, for an engine the gears alone. Braking work that comes back: 0 without a motor."),
        en("Largest power and force: a course that asks for more is refused with the time, the speed and what is missing."),
        en("Fuel of the engine: a line that bends, W of fuel over W at its shaft. For 100 kW at 2.2 and 15 it takes 5 + 220 + 150 kW."),
        en("Both: the battery helps where that saves most fuel and ends as it began."),
    ],
    creates: en("Vehicle over a Course.n with its solution and sensors; one undo step."),
    shortcuts: NONE,
    tips: en("The course is met exactly and all is worked out backward from the wheels. For slip, a driver, gears and clutches draw the vehicle in Blocks over Time with Mass, Dry Friction, Air and Slope and a motor. The shape of the document does not count."),
    dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, VEHICLE); forms::vehicle -> kangal_vehicle::over", FILES, "Study::curve, Analysis::studies"),
}];
