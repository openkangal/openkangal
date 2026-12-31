// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `all_checks`: All Checks (docs/design/check-list.md).

use crate::commands::knowledge::AllChecksCommand;
use crate::registry::icon::{Ink::*, Stroke};
use crate::registry::{Cmd, Menu, Registrar};

pub fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("know_all_checks")
            .create(|_| Box::new(AllChecksCommand::default()))
            .order(473),
    );
    r.menu(Menu::Tools, 44, "know_all_checks");
    r.strings(TEXT);
    r.icons(&[("know_all_checks", ICON)]);
    r.help(crate::help::all_checks::ENTRIES);
}

/// A list of three, the one in the middle crossed.
const ICON: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.12, 0.2), (0.2, 0.28), (0.34, 0.12)]),
    Stroke::Line(Plain, &[(0.46, 0.2), (0.9, 0.2)]),
    Stroke::Line(Accent, &[(0.14, 0.42), (0.32, 0.6)]),
    Stroke::Line(Accent, &[(0.32, 0.42), (0.14, 0.6)]),
    Stroke::Line(Accent, &[(0.46, 0.51), (0.9, 0.51)]),
    Stroke::Line(Plain, &[(0.12, 0.82), (0.2, 0.9), (0.34, 0.74)]),
    Stroke::Line(Plain, &[(0.46, 0.82), (0.9, 0.82)]),
];

#[rustfmt::skip]
const TEXT: &[(&str, &str, &str)] = &[
    ("know_all_checks", "All Checks...", ""),
    ("know_all_checks_title", "All Checks", ""),
    ("prompt_chk_list", "Click a row to select its place", ""),
    ("prompt_chk_none", "There is no check yet: write one with Tools > Check in a part", ""),
    ("f_chk_sum", "Result", ""),
    ("f_chk_list", "Checks", ""),
    ("f_chk_all", "Show those that hold too", ""),
    ("chk_sum", "{} violated, {} that cannot be evaluated, {} satisfied", ""),
    ("chk_part", "Part", ""),
    ("chk_now", "Now", ""),
];
