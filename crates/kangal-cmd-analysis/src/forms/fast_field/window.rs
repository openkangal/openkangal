// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fast Field study in the window: its command, words, help and icon.

use super::compute;
use crate::analysis::FAST_FIELD;
use crate::engines::Engine;
use crate::forms::{study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use crate::registry::icon::{Ink::*, Stroke};

pub(in crate::forms) static WINDOW: Window = Window {
    form: &FAST_FIELD,
    engine: Engine::Solutions(compute),
    entries: None,
    create: |_| study(&FAST_FIELD),
    loads: &[],
    group: "",
    texts: TEXT,
    help: HELP,
    icons: &[("ana_case_fast_field", CASE)],
};

/// A part with its colours, and the slider below that moves them.
const CASE: &[Stroke] = &[
    Stroke::Closed(
        Plain,
        &[(0.14, 0.1), (0.86, 0.1), (0.86, 0.56), (0.14, 0.56)],
    ),
    Stroke::Line(Accent, &[(0.3, 0.1), (0.36, 0.32), (0.28, 0.56)]),
    Stroke::Line(Accent, &[(0.52, 0.1), (0.6, 0.32), (0.5, 0.56)]),
    Stroke::Line(Accent, &[(0.7, 0.1), (0.78, 0.32), (0.69, 0.56)]),
    Stroke::Line(Plain, &[(0.14, 0.8), (0.86, 0.8)]),
    Stroke::Dot(Accent, (0.62, 0.8), 0.09),
];

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_fast_field", "Fast Field", ""),
    (
        "prompt_ana_case_fast_field",
        "Choose finished runs on one mesh and type the inputs each was computed with, then OK",
        "",
    ),
    (
        "map_ask_fast_field",
        "What do temperatures or stresses look like for other inputs, at once?",
        "",
    ),
    ("ana_feed_fast_run_1", "Run 1", ""),
    ("f_ana_feed_fast_run_1", "Run 1", ""),
    ("f_ana_fast_first_1", "Run 1: first input", ""),
    ("f_ana_fast_second_1", "Run 1: second input", ""),
    ("ana_feed_fast_run_2", "Run 2", ""),
    ("f_ana_feed_fast_run_2", "Run 2", ""),
    ("f_ana_fast_first_2", "Run 2: first input", ""),
    ("f_ana_fast_second_2", "Run 2: second input", ""),
    ("ana_feed_fast_run_3", "Run 3", ""),
    ("f_ana_feed_fast_run_3", "Run 3", ""),
    ("f_ana_fast_first_3", "Run 3: first input", ""),
    ("f_ana_fast_second_3", "Run 3: second input", ""),
    ("ana_feed_fast_run_4", "Run 4", ""),
    ("f_ana_feed_fast_run_4", "Run 4", ""),
    ("f_ana_fast_first_4", "Run 4: first input", ""),
    ("f_ana_fast_second_4", "Run 4: second input", ""),
    ("ana_feed_fast_run_5", "Run 5", ""),
    ("f_ana_feed_fast_run_5", "Run 5", ""),
    ("f_ana_fast_first_5", "Run 5: first input", ""),
    ("f_ana_fast_second_5", "Run 5: second input", ""),
    ("ana_feed_fast_run_6", "Run 6", ""),
    ("f_ana_feed_fast_run_6", "Run 6", ""),
    ("f_ana_fast_first_6", "Run 6: first input", ""),
    ("f_ana_fast_second_6", "Run 6: second input", ""),
    ("ana_feed_fast_run_7", "Run 7", ""),
    ("f_ana_feed_fast_run_7", "Run 7", ""),
    ("f_ana_fast_first_7", "Run 7: first input", ""),
    ("f_ana_fast_second_7", "Run 7: second input", ""),
    ("ana_feed_fast_run_8", "Run 8", ""),
    ("f_ana_feed_fast_run_8", "Run 8", ""),
    ("f_ana_fast_first_8", "Run 8: first input", ""),
    ("f_ana_fast_second_8", "Run 8: second input", ""),
    (
        "ana_missing_fast_runs",
        "finished runs on one mesh to learn from",
        "",
    ),
    ("f_ana_fast_inputs", "Inputs", ""),
    ("ana_fast_one_input", "One", ""),
    ("ana_fast_two_inputs", "Two", ""),
    ("f_ana_fast_first", "Wanted: first input", ""),
    ("f_ana_fast_second", "Wanted: second input", ""),
    ("f_ana_fast_bends", "Course between the runs", ""),
    ("ana_fast_best", "The one that foretells best", ""),
    ("ana_fast_straight", "Straight", ""),
    ("f_ana_fast_testing", "The last so many runs only test", ""),
    (
        "f_ana_fast_field_wished",
        "Error allowed (% of the range)",
        "",
    ),
    ("f_ana_fast_outside", "Answer outside of the runs too", ""),
    ("f_ana_fast_runs", "Runs", ""),
    ("ana_col_fast_run", "Run", ""),
    ("ana_col_fast_first", "First input", ""),
    ("ana_col_fast_second", "Second input", ""),
    ("ana_col_fast_miss", "Missed when left out (%)", ""),
    ("f_ana_fast_values", "Values", ""),
    ("ana_col_fast_value", "Value", ""),
    ("ana_col_fast_shapes", "Shapes", ""),
    ("ana_col_fast_course", "Course", ""),
    ("ana_col_fast_error", "Told error (%)", ""),
    ("ana_fast_field_error", "Told error (%)", ""),
    ("ana_fast_stress", "Largest von Mises stress", ""),
    ("ana_fast_moved", "Largest displacement", ""),
    ("ana_fast_warmest", "Highest temperature", ""),
];

const FILES: &[&str] = &[
    "crates/kangal-cmd-analysis/src/forms/fast_field/mod.rs",
    "crates/kangal-cmd-analysis/src/forms/fast_field/values.rs",
    "crates/kangal-fast/src/field.rs",
    "docs/design/fast-models.md",
];

const HELP: &[ToolHelp] = &[ToolHelp {
    id: "ana_case_fast_field",
    summary: en("Foretells the whole picture of temperatures, stresses or pressures for new inputs at once, learned from finished runs, and tells its error."),
    when: en("When the same case is asked for again and again with other loads, coolings or speeds, and each computation takes minutes."),
    steps: &[
        en("Compute the case for some values of the input: three runs at least for one input, four for two; more when the result bends. Copy the study for each, so that all stand on one mesh."),
        en("Click Fast Field, choose the runs and type for each the value of its inputs."),
        en("Type the wanted values, click OK, then Compute. For other values edit the study and compute again: it takes a moment."),
        en("Read the told error first, then the picture."),
    ],
    inputs: &[
        en("Inputs: any number that was changed between the runs, in any unit, as long as it is the same one everywhere: a force in N, a film in W/(m²·K), a speed in m/s."),
        en("Course between the runs: a straight one is exact for what goes evenly with the inputs, such as stresses with loads. The other choice takes a bent one where that foretells better."),
        en("The last so many runs only test: they are not learned from, and what is missed at them counts in the told error."),
        en("Answer outside of the runs too: off by default, since nothing says how wrong such an answer is."),
    ],
    creates: en("Fast Field.n with its solution and sensors; one undo step."),
    shortcuts: NONE,
    tips: en("Dimensions cannot be inputs: another shape has another mesh, and a node would be another place. Of a study over time the last moment counts. Something that wanders through the part, such as the edge of a contact or a shock, needs very many runs; the told error shows it."),
    dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, FAST_FIELD); forms::fast_field -> kangal_fast::Field", FILES, "Analysis::studies (analysis::Study)"),
}];
