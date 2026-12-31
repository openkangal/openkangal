// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: the run list (docs/design/run-list.md).

use super::{en, Dev, ToolHelp, NONE};

pub const ENTRIES: &[ToolHelp] = &[ToolHelp {
    id: "ana_run_list",
    summary: en("Computes several cases one after another or side by side while you go on working, and shows what waits, what runs, what failed and why."),
    when: en("When computing takes long: in the evening, for several cases or analyses, or while you go on drawing."),
    steps: &[
        en("In Compute switch on Compute beside my work and click OK, or click Run List and Add All Not Up to Date."),
        en("Go on working. The status bar says what runs, and the study map and the tree show it at each case."),
        en("Open Run List to move a case up or down, hold it back, stop it or compute it again. The others go on."),
    ],
    inputs: &[
        en("Computations: a row for each case of all open analyses with its state, its stage, the time so far and, once cases of its kind were computed, about how long it will take."),
        en("Hold Back: the chosen row is passed over until Let Go. One that is being computed cannot be held, only stopped."),
        en("Begin nothing new: what runs goes to its end, and the rest waits."),
        en("At the same time, and Memory for all of them: each gets an even part of the memory and of the threads. One that needs more than its part is computed again alone, with all of it."),
        en("Stop one after: a case that takes more minutes is stopped and says so; 0 stops none."),
        en("Forget What Earlier Ones Took: empties the list that Compute foretells times from. It is kept on this computer only."),
        en("Go on after a failure: off, the list begins nothing new once a case failed."),
        en("Close this window when all are done."),
    ],
    creates: en("The values of the solutions, one undo step for each case, as Compute does. Save the analysis to keep them."),
    shortcuts: NONE,
    tips: en("A case is computed as it stands when its turn comes: change it while it waits and the change counts, change it while it runs and its result comes in out of date. Cases whose results go into it are computed before it. While another window of the analysis is open a result waits, so that nothing is overwritten. Each case has a process of its own: one that fails takes nothing with it, and Stop ends it at once. Closing the program ends all of them. In a browser there are no processes, so a case holds the page while it is computed."),
    dev: Dev {
        code: "commands::run_list::RunList, apart::listed::StudyRun, kangal_core::runs, Workspace::follow_runs",
        files: &[
            "crates/kangal-core/src/runs/mod.rs",
            "crates/kangal-core/src/runs/past.rs",
            "crates/kangal-core/src/workspace_runs.rs",
            "crates/kangal-cmd-analysis/src/apart/listed.rs",
            "crates/kangal-cmd-analysis/src/commands/run_list.rs",
        ],
        events: "run, select_row, press, set_field, ok",
        data: "Cx::runs (runs::Runs), Study::solution",
        kernel: "",
        tests: &[
            "crates/kangal-commands/tests/analysis/session_run_list_tests.rs::a_list_gives_what_compute_gives",
            "crates/kangal-mcp/tests/tools/run_list.rs::two_at_once_give_the_same_as_one_by_one",
        ],
        notes: &["docs/design/run-list.md", "docs/design/told-before.md", "docs/design/simulation-jobs.md"],
    },
}];
