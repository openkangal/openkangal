// SPDX-License-Identifier: AGPL-3.0-or-later
//! Creep Life study in the window: its command, words, help and icon.

use super::compute;
use crate::analysis::CREEP_LIFE;
use crate::engines::Engine;
use crate::forms::{study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &CREEP_LIFE,
    engine: Engine::Solutions(compute),
    entries: None,
    create: |_| study(&CREEP_LIFE),
    loads: &[],
    group: "",
    texts: TEXT,
    help: HELP,
    icons: &[("ana_case_creep_life", CASE)],
};

/// The strain over time: fast, slow, fast to the end; and a flame below.
const CASE: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.1, 0.08), (0.1, 0.62), (0.94, 0.62)]),
    Stroke::Line(
        Accent,
        &[
            (0.1, 0.56),
            (0.18, 0.44),
            (0.32, 0.37),
            (0.62, 0.31),
            (0.78, 0.24),
            (0.88, 0.1),
        ],
    ),
    Stroke::Dot(Accent, (0.88, 0.1), 0.05),
    Stroke::Line(
        Plain,
        &[
            (0.42, 0.94),
            (0.38, 0.84),
            (0.5, 0.7),
            (0.62, 0.84),
            (0.58, 0.94),
        ],
    ),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_creep_life", "Creep Life", ""),
    (
        "prompt_ana_case_creep_life",
        "Choose the case the stresses come from and say how loads and temperatures run, then OK",
        "",
    ),
    (
        "map_ask_creep_life",
        "How long does a hot part under load last?",
        "",
    ),
    (
        "ana_missing_creep_stresses",
        "a static, combined or nonlinear case the stresses come from",
        "",
    ),
    ("ana_feed_course_of_heat", "Temperatures over time", ""),
    (
        "f_ana_feed_course_of_heat",
        "Study of heat, with all its moments",
        "",
    ),
    ("f_ana_creep_loads", "Loads", ""),
    ("ana_creep_steady", "Stand still", ""),
    ("ana_creep_loads_table", "From a table", ""),
    (
        "ana_creep_loads_study",
        "As the states of the nonlinear case",
        "",
    ),
    ("f_ana_creep_heat", "Temperature", ""),
    ("ana_creep_even", "The same everywhere", ""),
    ("ana_creep_heat_table", "From a table", ""),
    ("ana_creep_heat_study", "From a study of heat", ""),
    ("f_ana_creep_temperature", "At", ""),
    ("f_ana_creep_run_hours", "Hours of one run", ""),
    ("f_ana_creep_wanted", "Runs it has to stand", ""),
    (
        "f_ana_creep_stops",
        "Loads go to nothing between two runs",
        "",
    ),
    (
        "f_ana_creep_strain",
        "Creep strain it may reach, % (0: not asked)",
        "",
    ),
    (
        "f_ana_creep_errors",
        "Standard errors below the mean of the tests",
        "",
    ),
    (
        "f_ana_creep_principal",
        "Part of the largest principal stress (0: von Mises)",
        "",
    ),
    ("f_ana_creep_cycles", "Damage of the cycles", ""),
    ("ana_creep_cycles_none", "Not counted", ""),
    ("ana_creep_cycles_stress", "By the S-N curve", ""),
    ("ana_creep_cycles_strain", "By local strains", ""),
    ("f_ana_creep_together", "Creep and cycles break it", ""),
    ("ana_creep_sum", "When both add up to 1", ""),
    (
        "ana_creep_corner_030",
        "On lines through 0.3 and 0.3 (steels 304, 316)",
        "",
    ),
    (
        "ana_creep_corner_010",
        "On lines through 0.1 and 0.1 (2.25Cr-1Mo, 800H)",
        "",
    ),
    (
        "ana_creep_corner_own",
        "On lines through a corner given",
        "",
    ),
    ("f_ana_creep_corner_cycles", "Corner: damage of cycles", ""),
    ("f_ana_creep_corner_creep", "Corner: damage of creep", ""),
    (
        "f_ana_course_loads",
        "Loads: hours and times the case (0 0; 0.5 1; 8 1)",
        "",
    ),
    ("f_ana_course_loads_chart", "Loads over the run", ""),
    (
        "f_ana_course_heat",
        "Temperature: hours and \u{b0}C (0 20; 0.5 650; 8 650)",
        "",
    ),
    ("f_ana_course_heat_chart", "Temperature over the run", ""),
    ("ana_axis_creep_hours", "Hours", ""),
    ("ana_axis_celsius", "Temperature, \u{b0}C", ""),
    ("ana_axis_creep_used", "Creep damage of the run, %", ""),
    ("ana_creep_used", "Life used after the runs asked for", ""),
    ("ana_creep_life_runs", "Runs to rupture", ""),
    ("ana_creep_life_hours", "Hours to rupture", ""),
    ("ana_creep_by_creep", "Of it by creep", ""),
    ("ana_creep_by_cycles", "Of it by cycles", ""),
    ("ana_creep_life_strain", "Largest creep strain, %", ""),
    (
        "ana_creep_strain_hours",
        "Hours to the strain it may reach",
        "",
    ),
    ("ana_creep_reserve", "Could be hotter by", ""),
    ("ana_field_creep_runs", "Runs to rupture", ""),
    ("ana_field_creep_share", "Creep damage", ""),
    ("ana_field_cycle_share", "Cycle damage", ""),
    ("ana_field_life_used", "Life used", ""),
    ("ana_field_creep_grown", "Creep strain, %", ""),
    ("f_ana_creep_pieces", "The run at the weakest place", ""),
    ("ana_col_creep_from", "From, h", ""),
    ("ana_col_creep_to", "To, h", ""),
    ("ana_col_creep_stress", "Largest stress", ""),
    ("ana_col_creep_warmth", "Hottest", ""),
    ("ana_col_creep_part", "Part of the creep damage, %", ""),
    ("f_ana_creep_bodies", "Bodies", ""),
    ("ana_col_creep_runs", "Runs to rupture", ""),
    ("ana_col_creep_used", "Life used", ""),
    ("ana_col_creep_grown", "Creep strain, %", ""),
    ("f_ana_creep_chart", "Creep damage over the run", ""),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/creep_life.rs",
    "crates/kangal-cmd-analysis/src/forms/creep_life/mod.rs",
    "crates/kangal-fatigue/src/creep/course.rs",
    "docs/design/creep-life.md",
];

const HELP: &[ToolHelp] = &[ToolHelp {
    id: "ana_case_creep_life",
    summary: en("Adds a case that says how long a hot part under load lasts, over any course of loads and temperatures, and how far it creeps."),
    when: en("For parts that stay loaded while they are hot: a boiler tube, an exhaust, a mould, a furnace hook, a hot wheel. Below about four tenths of the melting temperature in kelvin metals hardly creep."),
    steps: &[
        en("Compute a static case with the full loads. Give the part a material with creep rupture values, such as Alloy 800H or Nickel alloy 718."),
        en("Click Creep Life, choose that case, say how loads and temperatures run, the hours of one run and the runs it has to stand, and click OK."),
        en("Click Compute. Results says how long it lasts, where it breaks first and which part of the run does the damage."),
    ],
    inputs: &[
        en("Loads: they stand still, follow a table of hours and times the loads, or go through the states of a nonlinear case, whose stresses relax while it creeps."),
        en("Temperature: the same everywhere, a table of hours and \u{b0}C, or a study of heat on the same mesh with all its moments; the last one stays to the end of the run."),
        en("Both tables can come from a computed Flow Network: a shaft, a point or a metal part. The stresses of turning go with the square of the speed; type the speed at which the loads act in full."),
        en("Always there: stresses that do not come and go with the loads, such as weight."),
        en("Creep strain it may reach: needs a creep rate. A material without one gives the time to rupture only."),
        en("Standard errors below the mean: 1.65 leaves about one test in twenty below."),
        en("Part of the largest principal stress: 0 for ductile metals, up to 1 for brittle ones."),
        en("Damage of the cycles: between the states of the run and, when the loads go to nothing between two runs, down to there. By local strains when few cycles break it. The values at the hottest temperature count for all of them."),
        en("Creep and cycles break it: when their damages add up to 1, or earlier, on two lines through a corner. The two listed are those of the ASME code for hot reactor parts (section III, division 5, HBB-T), as papers print them; it gives 0.1 of cycles and 0.01 of creep for 9Cr-1Mo-V, which can be typed."),
    ],
    creates: en("Creep Life.n with its solution and sensors; one undo step."),
    shortcuts: NONE,
    tips: en("Ten kelvin more can halve the life, so the temperature matters more than anything else. In a static case the stresses do not relax, which is on the safe side. For heat stresses that change over the run compute the nonlinear case and take its states."),
    dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, CREEP_LIFE); forms::creep_life -> kangal_fatigue::creep::Course", FILES, "Analysis::studies (analysis::Study); Study::courses"),
}];
