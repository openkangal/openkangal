// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part of module `analysis` about other computers
//! (docs/design/other-computers.md), with its texts. Its ribbon place is
//! beside the run list, in analysis.rs.

#[cfg(not(target_arch = "wasm32"))]
use crate::commands::computers::Computers;
#[cfg(target_arch = "wasm32")]
use crate::commands::no_computers::Computers;
use crate::registry::icon::{Ink, Stroke};
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::Analysis as ANA;

pub(super) const ID: &str = "ana_computers";

pub(super) fn register(r: &mut Registrar) {
    r.command(
        Cmd::new(ID)
            .on(ANA)
            .create(|_| Box::new(Computers::default())),
    );
    r.icons(&[(ID, ICON)]);
    r.help(crate::help::computers::ENTRIES);
    r.strings(TEXT);
}

/// Two screens and a way between them.
const ICON: &[Stroke] = &[
    Stroke::Closed(
        Ink::Plain,
        &[(0.06, 0.12), (0.46, 0.12), (0.46, 0.4), (0.06, 0.4)],
    ),
    Stroke::Closed(
        Ink::Plain,
        &[(0.54, 0.56), (0.94, 0.56), (0.94, 0.84), (0.54, 0.84)],
    ),
    Stroke::Arrow(Ink::Accent, (0.26, 0.5), (0.46, 0.76)),
    Stroke::Arrow(Ink::Accent, (0.74, 0.46), (0.54, 0.22)),
];

const TEXT: &[(&str, &str, &str)] = &[
    (ID, "Other Computers", ""),
    (
        "prompt_computers",
        "Make computers of your house friends that compute for each other; OK closes the window",
        "",
    ),
    ("f_computers_for_you", "Friends", ""),
    ("f_computers", "Computers", ""),
    ("f_computers_forget", "Forget", ""),
    (
        "f_computers_address",
        "Address of a computer that shall compute for you",
        "",
    ),
    ("f_computers_code", "The code it shows", ""),
    ("f_computers_befriend", "Make Friends", ""),
    ("f_computers_waits_for", "Waits for", ""),
    ("f_computers_leave", "Stop Waiting", ""),
    ("computers_finds", "a computer that answers at {}", ""),
    ("computers_greets", "its greeting", ""),
    ("computers_says", "its word on the code", ""),
    (
        "computers_left",
        "Stopped: no friend was made here. If the other computer lists this one already, forget it there",
        "",
    ),
    ("f_computers_for_others", "This computer", ""),
    ("f_computers_name", "Its name for others", ""),
    ("f_computers_port", "Port", ""),
    (
        "f_computers_at_once",
        "Computations of others at the same time",
        "",
    ),
    ("f_computers_threads", "Threads for each (0: all)", ""),
    ("f_computers_memory", "Memory for the equations of each, GB", ""),
    ("f_computers_hours", "Longest time for each, h", ""),
    ("f_computers_open", "Let It Compute for Others", ""),
    ("f_computers_close", "Stop Computing for Others", ""),
    ("f_computers_show_code", "Show a Code", ""),
    ("f_computers_shown", "Code", ""),
    ("f_computers_work", "Computed here for others", ""),
    ("f_computers_end", "End All of Them", ""),
    ("f_computers_said", "So far", ""),
    ("computers_computes", "computes for you at {}", ""),
    ("computers_sends", "may send you computations", ""),
    (
        "computers_other_kind",
        "another kind of processor: the last digits may differ",
        "",
    ),
    ("computers_runs", "is computed", ""),
    ("computers_waits", "waits", ""),
    ("computers_is_over", "waits to be fetched", ""),
    ("computers_code_shown", "{} (for {} min, for one friend)", ""),
    ("computers_code_hidden", "shown to the person alone", ""),
    ("computers_forgotten", "{} is no friend any more", ""),
    (
        "computers_made",
        "{} computes for you: choose it in the Run List",
        "",
    ),
    (
        "computers_opened",
        "It listens until you stop it or close the program. Your system may ask whether to let the program through",
        "",
    ),
    ("computers_closed", "It listens no more", ""),
    (
        "err_computers_person",
        "Only the person at the window may change this",
        "",
    ),
    (
        "err_computers_none",
        "Other computers can be used from the window of the program alone",
        "",
    ),
    ("err_computers_name", "It needs a name", ""),
    (
        "run_no_computer",
        "{} computes for you no more: see Other Computers",
        "",
    ),
    ("run_this_computer", "This computer", ""),
    ("f_run_list_on", "Compute it on", ""),
];
