// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: comparing studies and study templates
//! (docs/design/study-projects.md).

use super::{en, Dev, ToolHelp, NONE};

const NOTES: &[&str] = &["docs/design/study-projects.md"];

pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "ana_compare_studies",
        summary: en("Shows side by side every setting in which two studies differ."),
        when: en("When two studies give other numbers and you want to know why, or before a changed copy is computed."),
        steps: &[
            en("Click Compare Studies. The current study and the next one are chosen."),
            en("Choose others in the two lists. The table follows at once."),
        ],
        inputs: &[
            en("First study and Second study: any two of the analysis."),
            en("What differs: a row for each setting with its value in both. A dash stands where one of them has none, or leaves the value to the program."),
            en("Results: the numbers both have, when both are computed and up to date, with the difference and how much that is of the larger one."),
        ],
        creates: en("Nothing: it only looks."),
        shortcuts: NONE,
        tips: en("Restraints and loads are held against each other by name and faces, so the same load under another name is no difference. Names, places on the study map, sensors and results do not count. A difference smaller than the decimals shown is written out in full."),
        dev: Dev {
            code: "commands::study_projects::compare::CompareStudies -> study_compare::differences",
            files: &[
                "crates/kangal-cmd-analysis/src/study_compare.rs",
                "crates/kangal-cmd-analysis/src/leaf_words.rs",
                "crates/kangal-cmd-analysis/src/commands/study_projects/compare.rs",
            ],
            events: "run, select_row, ok",
            data: "Study, MeshPart, OwnMaterial (analysis)",
            kernel: "",
            tests: &["crates/kangal-cmd-analysis/src/study_compare_tests.rs::one_model_twice_shows_no_difference"],
            notes: NOTES,
        },
    },
    ToolHelp {
        id: "ana_template_save",
        summary: en("Keeps one study or a chain of them as a template with a small form."),
        when: en("When the same check comes back: on the next variant of a part, or on another part."),
        steps: &[
            en("Set the studies up and compute them once, so that you know they are right."),
            en("Click Save Studies as Template, give it a name and say which studies go in."),
            en("Set Asked for to yes at each value that changes from one use to the next, and give it a name the user of the form understands."),
            en("Click OK to keep it in this analysis, or Save to File to give it to others."),
        ],
        inputs: &[
            en("Studies: a study whose result goes into a chosen one comes along by itself."),
            en("Values: the settings of the studies, the sizes of their restraints and loads, and the size of a mesh that has one of its own. Least and Most say what the form takes for a value; anything outside is refused."),
        ],
        creates: en("A copy of the studies with their meshes and materials, without results, in the analysis; one undo step. A later change of the studies does not touch it. One of the same name is replaced."),
        shortcuts: NONE,
        tips: en("Ask for few values: what is not asked for stays as it was checked. Give the mesh a size of its own if the form is to ask for it."),
        dev: Dev {
            code: "commands::study_projects::save::SaveStudies -> Analysis::template_of",
            files: &[
                "crates/kangal-model/src/analysis/study_template.rs",
                "crates/kangal-cmd-analysis/src/commands/study_projects/save.rs",
            ],
            events: "run, set_field, press, ok",
            data: "Analysis::templates (analysis::StudyTemplate)",
            kernel: "",
            tests: &["crates/kangal-model/src/analysis/study_template_tests.rs::a_chain_comes_back_as_it_was_kept"],
            notes: NOTES,
        },
    },
    ToolHelp {
        id: "ana_template_insert",
        summary: en("Makes the studies of a template from a small form."),
        when: en("To repeat a finished check with other values, without going through its studies one by one."),
        steps: &[
            en("Click Study from Template and choose one. From File reads those of another analysis."),
            en("Type the values of the form."),
            en("Click OK. With Compute beside my work the studies go into the run list at once."),
        ],
        inputs: &[
            en("Template: those of this analysis, and those saved or read since the program started."),
            en("Form: only the values the template asks for. They can be typed with a unit."),
            en("Notes: what will not be as it was where the template was made."),
            en("Take Out of This Analysis: removes the chosen template, one undo step."),
        ],
        creates: en("The studies with meshes of their own and the links between them, behind the studies there are; one undo step. With the values as they were they give the same numbers as the studies the template was made from."),
        shortcuts: NONE,
        tips: en("On the same part or product the restraints and loads stand on the same faces. On another one they come without: pick the faces, and the study is complete. Local mesh sizes on faces are left out there and named."),
        dev: Dev {
            code: "commands::study_projects::insert::InsertStudies -> Analysis::bring",
            files: &[
                "crates/kangal-model/src/analysis/study_template.rs",
                "crates/kangal-cmd-analysis/src/commands/study_projects/insert.rs",
            ],
            events: "run, select_row, set_field, press, text_file, ok",
            data: "Analysis::templates, Cx::memory.study_templates",
            kernel: "",
            tests: &["crates/kangal-commands/tests/analysis/session_study_projects_tests.rs::the_form_gives_the_number_of_the_study"],
            notes: NOTES,
        },
    },
];
