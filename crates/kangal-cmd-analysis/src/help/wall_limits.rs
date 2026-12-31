// SPDX-License-Identifier: AGPL-3.0-or-later
//! Help of Limits through a Wall.

use super::{en, Dev, ToolHelp, NONE};

const FILES: &[&str] = &[
    "crates/kangal-walls/src/rules.rs",
    "crates/kangal-walls/src/judge.rs",
    "crates/kangal-model/src/analysis/wall_limits.rs",
    "crates/kangal-cmd-analysis/src/wall_limits/mod.rs",
    "crates/kangal-cmd-analysis/src/wall_limits/reading.rs",
    "crates/kangal-cmd-analysis/src/wall_limits/through.rs",
    "crates/kangal-cmd-analysis/src/commands/results/wall_limits.rs",
];

#[rustfmt::skip]
pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_wall_limits",
        summary: en("Holds the stress through walls against your own table of limits."),
        when: en("For vessels, pipes and housings that are judged by the mean and the bending stress of their walls, by a rule you have or by one of your firm."),
        steps: &[
            en("Compute a static study for each load, such as pressure, weight and warmth."),
            en("Click Limits through a Wall and choose the file with your limits. Save an Example writes one to fill in."),
            en("Choose the studies that go in, and tick those whose loads are warmth or forced ways."),
            en("Click faces: each click lays a line through the wall there. Tick the lines at a change of shape. OK keeps them."),
        ],
        inputs: &[
            en("The file: strengths by the name of the material and its temperature, kinds of case with their factor k, checks with a formula of S and k, sums of loads with factors, and checks of your own with a formula on both sides. The program brings no limits: they are yours, and those of the example are made up."),
            en("What is checked: Pm, the mean of loads that must be borne; PL, the same at a change of shape; PL+Pb, with their bending; P+Q, mean and bending of all loads, as a range over all pairs of states. Formulas may read Pm, PL, PLPb, PQ, S, k, T and t."),
            en("Studies that go in: static and combined ones. Its name in the sums: the name the file has for the load; without one that of the study. Without sums in the file each study counts alone and all of them together."),
            en("A load with two factors in the file is tried with both, for one that helps or hurts."),
            en("Directions: radial, tangential and axial about an axis says that the wall is one of a body of revolution. The stress along the axis is then split on a cut that gets wider outwards, once the wall is thicker than a tenth of its radius."),
            en("Lines: a click on an edge lays several along it. Both ends can be typed. A second click on a row lets it go."),
            en("Parts of the stress: of the line chosen, else of the one that is used the most: mean, with bending and what is left over at both ends, for every load."),
        ],
        creates: en("A row under the solution, one undo step, with the text of the file. The report has the table and says what was not checked."),
        shortcuts: NONE,
        tips: en("Components are added first and the one number is formed last. A line says nothing about the place beside it: lay several. The kind of a stress is your word: the program cannot see it. At a temperature the file has no row for there is no result."),
        dev: Dev {
            code: "commands::results::Limits -> wall_limits::check -> kangal_walls::judge",
            files: FILES,
            events: "run, set_field_text, select_row, set_field, click_sub, ok",
            data: "Study::kept (analysis::KeptResult::Limits)",
            kernel: "",
            tests: &["crates/kangal-commands/tests/analysis/session_wall_limits_tests.rs::a_bent_wall_is_held_against_the_limits_of_a_file", "crates/kangal-walls/src/judge_tests.rs::a_tube_under_pressure_is_sorted_as_by_hand"],
            notes: &["docs/design/wall-limits.md"],
        },
    },
];
