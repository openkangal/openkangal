// SPDX-License-Identifier: AGPL-3.0-or-later
//! Texts of the shortcuts' newer parts: the menu of a command, two keys, files
//! (docs/design/shortcuts.md). The others are in general.rs.

pub(super) const TEXT: &[(&str, &str, &str)] = &[
    ("ifp_keyboard", "Keyboard", ""),
    ("sc_page_about", "The shortcuts there are now. A click on a command gives it other keys; the window below lists every command.", ""),
    ("sc_assign_to", "Assign Shortcut...", ""),
    ("sc_remove", "Remove Shortcut", ""),
    ("sc_second_key", "{}, then: press the second key (Esc stops)", ""),
    ("sc_conflict_starts", "{} starts {}: a key that starts others cannot be a shortcut alone. Take those away and give it to {}?", ""),
    ("sc_conflict_alone", "The first key of {} is a shortcut alone, {}, and cannot start others too. Take that away and give the new one to {}?", ""),
    ("sc_waits", "{}, then: {} (Esc stops)", ""),
    ("sc_assign_two", "Assign Two Keys", ""),
    (
        "sc_press_two",
        "Press the two keys for {} one after the other (Esc stops)",
        "",
    ),
    ("sc_file_save", "Save to File...", ""),
    ("sc_file_load", "Load from File...", ""),
    ("sc_file_bad", "The file holds no keyboard shortcuts", ""),
    ("sc_file_about", "{}: its shortcuts take the place of all your own.", ""),
    ("sc_file_changes", "What changes", ""),
    ("sc_file_no_changes", "Nothing: you have these shortcuts already", ""),
    ("sc_file_left", "Not used", ""),
    ("sc_file_taken", "clashes with a shortcut of {}", ""),
    ("sc_file_unknown", "this version does not know it", ""),
    ("sc_file_take", "Use These", ""),
    ("sc_file_leave", "Leave Mine", ""),
];
