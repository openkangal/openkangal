// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part of module `analysis` that computes beside the work: the run list
//! (docs/design/run-list.md), with its texts. Its ribbon place is beside
//! Compute, in analysis.rs.

use crate::commands::run_list::RunList;
use crate::registry::icon::{Ink, Stroke};
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::Analysis as ANA;

pub(super) const ID: &str = "ana_run_list";

pub(super) fn register(r: &mut Registrar) {
    r.command(
        Cmd::new(ID)
            .on(ANA)
            .create(|_| Box::new(RunList::default())),
    );
    r.icons(&[(ID, ICON)]);
    r.help(crate::help::run_list::ENTRIES);
    r.strings(crate::runs::TEXTS);
    r.strings(TEXT);
}

/// Rows, the first of which goes.
const ICON: &[Stroke] = &[
    Stroke::Closed(Ink::Accent, &[(0.08, 0.1), (0.3, 0.24), (0.08, 0.38)]),
    Stroke::Line(Ink::Accent, &[(0.42, 0.24), (0.94, 0.24)]),
    Stroke::Dot(Ink::Plain, (0.17, 0.56), 0.07),
    Stroke::Line(Ink::Plain, &[(0.42, 0.56), (0.94, 0.56)]),
    Stroke::Dot(Ink::Plain, (0.17, 0.84), 0.07),
    Stroke::Line(Ink::Plain, &[(0.42, 0.84), (0.94, 0.84)]),
];

const TEXT: &[(&str, &str, &str)] = &[
    (ID, "Run List", ""),
    (
        "prompt_run_list",
        "What is computed beside your work; OK closes the window and stops nothing",
        "",
    ),
    ("f_run_list", "Computations", ""),
    ("run_study", "Study", ""),
    ("run_document", "Analysis", ""),
    ("run_state", "State", ""),
    ("run_time", "Time", ""),
    ("f_run_list_add", "Add All Not Up to Date", ""),
    ("f_run_list_up", "Move Up", ""),
    ("f_run_list_down", "Move Down", ""),
    ("f_run_list_hold", "Hold Back", ""),
    ("f_run_list_let_go", "Let Go", ""),
    ("f_run_list_stop", "Stop", ""),
    ("f_run_list_again", "Compute Again", ""),
    ("f_run_list_remove", "Take Out", ""),
    ("f_run_list_held", "Begin nothing new", ""),
    ("f_run_list_at_once", "At the same time", ""),
    ("f_run_list_memory", "Memory for all of them, GB", ""),
    ("f_run_list_longest", "Stop one after, min (0: never)", ""),
    ("f_run_list_forget", "Forget What Earlier Ones Took", ""),
    ("f_run_list_goes_on", "Go on after a failure", ""),
    (
        "f_run_list_closes",
        "Close this window when all are done",
        "",
    ),
    (
        "err_run_list_none",
        "Every study that is complete is up to date",
        "",
    ),
    (
        "f_ana_in_list",
        "Compute beside my work, in the run list",
        "",
    ),
];
