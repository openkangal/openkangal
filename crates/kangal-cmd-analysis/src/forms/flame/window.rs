// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flame study in the window: its command, words, help and icon.

use super::FlameEngine;
use crate::analysis::FLAME;
use crate::engines::Engine;
use crate::forms::{study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &FLAME,
    engine: Engine::Own(&FlameEngine),
    entries: None,
    create: |_| study(&FLAME),
    loads: &[],
    group: "tb_ana_flame",
    texts: TEXT,
    help: HELP,
    icons: &[("ana_case_flame", CASE)],
};

/// A flame on a burner.
const CASE: &[Stroke] = &[
    Stroke::Closed(
        Accent,
        &[
            (0.5, 0.06),
            (0.68, 0.32),
            (0.72, 0.52),
            (0.6, 0.7),
            (0.4, 0.7),
            (0.28, 0.52),
            (0.38, 0.36),
            (0.44, 0.42),
        ],
    ),
    Stroke::Line(Accent, &[(0.5, 0.7), (0.56, 0.56), (0.5, 0.44)]),
    Stroke::Closed(
        Plain,
        &[(0.3, 0.78), (0.7, 0.78), (0.62, 0.94), (0.38, 0.94)],
    ),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_flame", "Flame", ""),
    (
        "prompt_ana_case_flame",
        "Choose the fuel and its air, then OK",
        "",
    ),
    (
        "map_ask_flame",
        "How hot does a gas flame get, what is in its smoke, and does it stay alight?",
        "",
    ),
    ("tb_ana_flame", "FLAME", ""),
    ("f_ana_flame_fuel", "Fuel", ""),
    ("ana_fuel_methane", "Methane (natural gas)", ""),
    ("ana_fuel_propane", "Propane", ""),
    ("ana_fuel_hydrogen", "Hydrogen", ""),
    ("ana_fuel_kerosene", "Kerosene, as vapour", ""),
    ("f_ana_flame_air_ratio", "Air ratio (1: just enough)", ""),
    ("f_ana_flame_oxygen", "Oxygen in the air, %", ""),
    ("f_ana_flame_fuel_temperature", "Fuel arrives at", ""),
    ("f_ana_flame_air_temperature", "Air arrives at", ""),
    ("f_ana_flame_pressure", "Pressure, absolute", ""),
    ("f_ana_flame_lost", "Heat given off by the flame, %", ""),
    ("f_ana_flame_power", "Power of the burner", ""),
    ("f_ana_flame_front", "Speed of a flat flame", ""),
    ("f_ana_flame_stirred", "Does it go out", ""),
    ("f_ana_flame_stay", "Time in the flame's vessel", ""),
    ("f_ana_flame_ignites", "Does it ignite by itself", ""),
    ("f_ana_flame_steps", "Burning told by", ""),
    ("ana_flame_two_steps", "Two steps, by carbon monoxide", ""),
    ("ana_flame_one_step", "One step", ""),
    ("ana_flame_temperature", "Temperature of the flame", ""),
    (
        "ana_flame_whole",
        "The same worked by hand (whole burning)",
        "",
    ),
    (
        "ana_flame_monoxide",
        "Carbon monoxide in dry smoke, ppm",
        "",
    ),
    ("ana_flame_fuel_rate", "Fuel, kg/s", ""),
    ("ana_flame_air_rate", "Air, kg/s", ""),
    ("ana_flame_smoke_rate", "Hot smoke, m\u{b3}/s", ""),
    ("ana_flame_speed", "Speed of a flat flame", ""),
    ("ana_flame_thickness", "Thickness of a flat flame", ""),
    (
        "ana_flame_shortest_stay",
        "Shortest stay before it goes out",
        "",
    ),
    (
        "ana_flame_stirred_temperature",
        "Temperature in the vessel",
        "",
    ),
    ("ana_flame_burnt", "Fuel burnt in the vessel, %", ""),
    ("ana_flame_ignition", "Ignites by itself after", ""),
    ("f_ana_flame_smoke", "Smoke", ""),
    ("ana_col_gas", "Gas", ""),
    ("ana_col_gas_share", "Share, %", ""),
    ("ana_col_gas_dry", "Dry, %", ""),
    ("ana_col_gas_mass", "By mass, %", ""),
    ("f_ana_flame_over_air", "Temperature over the air ratio", ""),
    ("f_ana_flame_gases_over_air", "Smoke over the air ratio", ""),
    (
        "f_ana_flame_through_front",
        "Temperature through a flat flame",
        "",
    ),
    ("ana_axis_through_front", "Way through the flame", ""),
    ("f_ana_flame_igniting", "Temperature until it ignites", ""),
    ("ana_axis_flame_time", "Time", ""),
    ("f_ana_flame_by_scheme", "Reactions from a file", ""),
    ("f_ana_scheme", "Reactions", ""),
    (
        "f_ana_scheme_file",
        "Choose the file of the reactions...",
        "",
    ),
    ("f_ana_scheme_heats", "Heats of the gases, if apart", ""),
    (
        "f_ana_scheme_heats_file",
        "Choose the file of the heats...",
        "",
    ),
    ("f_ana_scheme_problem", "Cannot be read", ""),
    (
        "err_ana_scheme_missing",
        "Choose the file of the reactions, or ask for nothing that needs one",
        "",
    ),
    (
        "err_ana_scheme",
        "The file of the reactions cannot be read: the row Cannot be read says why",
        "",
    ),
    ("f_ana_flame_within", "Followed for, at most", ""),
    ("f_ana_flame_keeps", "While it burns", ""),
    (
        "ana_flame_keeps_pressure",
        "The pressure stays (tube, burner)",
        "",
    ),
    (
        "ana_flame_keeps_volume",
        "The volume stays (shut vessel)",
        "",
    ),
    ("f_ana_flame_soot", "Soot on the way", ""),
    ("f_ana_flame_chain", "Three vessels in a row", ""),
    ("f_ana_flame_first_air", "Air into the hot pocket, %", ""),
    ("f_ana_flame_second_air", "Air into the main zone, %", ""),
    (
        "f_ana_flame_goes_back",
        "Back from there to the pocket, %",
        "",
    ),
    ("f_ana_flame_first_stay", "Time in the hot pocket", ""),
    ("f_ana_flame_second_stay", "Time in the main zone", ""),
    ("f_ana_flame_third_stay", "Time in the zone of more air", ""),
    ("f_ana_flame_drives", "Which reactions drive the answer", ""),
    ("f_ana_flame_nitric", "Nitric oxide made in the heat", ""),
    ("f_ana_flame_hot_stay", "Time as hot as the flame", ""),
    ("ana_flame_nitric", "Nitric oxide in dry smoke, ppm", ""),
    (
        "ana_flame_nitric_most",
        "What it would come to at rest, ppm",
        "",
    ),
    (
        "ana_flame_nitric_vessel",
        "Nitric oxide in the vessel, dry, ppm",
        "",
    ),
    (
        "ana_flame_nitric_chain",
        "Nitric oxide behind the vessels, dry, ppm",
        "",
    ),
    ("ana_flame_soot", "Soot at the end, mg/m\u{b3}", ""),
    ("ana_flame_soot_across", "Size of its particles, nm", ""),
    ("f_ana_flame_vessels", "Vessels in a row", ""),
    ("ana_col_vessel", "Vessel", ""),
    ("ana_col_monoxide", "Carbon monoxide, dry, ppm", ""),
    ("ana_col_nitric", "Nitric oxide, dry, ppm", ""),
    ("ana_col_vessel_room", "Room, l", ""),
    ("f_ana_flame_driving", "Reactions that drive the answer", ""),
    ("ana_col_step", "Reaction", ""),
    ("ana_col_step_went", "Went, mol/kg", ""),
    ("ana_col_step_slope", "Answer grows, % by %", ""),
    ("f_ana_flame_gases_igniting", "Gases until it ignites", ""),
    ("f_ana_flame_soot_igniting", "Soot on the way", ""),
    ("ana_axis_soot", "Soot, mg/m\u{b3}", ""),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/flame.rs",
    "crates/kangal-cmd-analysis/src/forms/flame/mod.rs",
    "crates/kangal-cmd-analysis/src/forms/flame/detailed.rs",
    "crates/kangal-cmd-analysis/src/commands/scheme_rows.rs",
    "crates/kangal-burn/src/lib.rs",
    "crates/kangal-burn/src/scheme/mod.rs",
    "docs/design/reaction-schemes.md",
];

const HELP: &[ToolHelp] = &[ToolHelp {
    id: "ana_case_flame",
    summary: en("Adds a case that works out a gas flame from its fuel and air: temperature, smoke, amounts, speed, and whether it stays alight."),
    when: en("Before a burner, stove, boiler, dryer or engine is drawn: it says how much air and room the flame needs and which temperature the walls have to face. It needs no mesh and takes seconds."),
    steps: &[
        en("Click Flame, choose the fuel and type the air ratio."),
        en("Type how warm fuel and air arrive, the pressure and the power of the burner."),
        en("Switch on what else you want to know, and click OK."),
        en("Click Compute, then look at the verdict, the smoke and the curves in Results."),
    ],
    inputs: &[
        en("Air ratio: air given over the air that just burns all fuel. Gas burners run at 1.1 to 1.3."),
        en("Oxygen in the air: 21 % as it comes; less when smoke is mixed in, 100 % for pure oxygen."),
        en("Heat given off by the flame: what walls and light take from it while it burns, as part of the heat of the fuel. With 0 it is as hot as it can be."),
        en("Power of the burner: heat of the fuel with the water left as steam; it gives the fuel, air and hot smoke per second."),
        en("Speed of a flat flame: gas that leaves a burner more slowly lets the flame run back into it, gas that is much faster lifts it off. It has a rate of its own for each fuel, set to measured flames; Results says for which air ratios, temperatures and pressures it was checked."),
        en("Does it go out: the flame burns in a vessel in which all is well mixed. The time in it is its volume over the hot smoke per second."),
        en("Does it ignite by itself: fuel and air as they arrive stand mixed."),
        en("Burning told by: for methane. Two steps know the carbon monoxide on the way and stay cooler, as real flames do."),
        en("Nitric oxide made in the heat: for all fuels, after the time the smoke stays as hot as the flame."),
        en("Reactions from a file: a scheme with its gases and rates, in the text format with the sections ELEMENTS, SPECIES, THERMO and REACTIONS; the heats of the gases can be in a second file. It is held against itself while it is read, and a fault is told with its line. The study keeps the text. Then igniting and going out follow it, for methane, propane and hydrogen."),
        en("While it burns, Followed for: gas that ignites at constant pressure is also gas on its way through a tube; time is way over speed."),
        en("Soot on the way: needs acetylene or benzene among the gases of the file."),
        en("Three vessels in a row: a hot pocket with all the fuel, a main zone and one where the rest of the air comes in, each well mixed. A quick stand-in for a chamber."),
        en("Which reactions drive the answer: the time to ignite, or else the nitric oxide in the vessel, is computed twice more for each of twenty reactions. With large schemes this takes minutes."),
    ],
    creates: en("Flame.n with its solution and sensors; one undo step."),
    shortcuts: NONE,
    tips: en("Going out and igniting are known for methane and propane only, by the published rates: a trend. The speed is known for all fuels; kerosene was measured as vapour at 400 to 480 K, so type such temperatures for it. The nitric oxide in the table of the smoke is what the gas would hold after a long time in the heat. Soot and nitric oxide are trends. Not computed: drops of fuel, a flat flame by the reactions of a file, soot in a room."),
    dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, FLAME); forms::flame -> kangal_burn", FILES, "Analysis::studies (analysis::Study)"),
}];
