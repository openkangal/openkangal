// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `messages`: the texts of the list of messages (docs/design/messages.md).

use crate::registry::Registrar;

pub fn register(r: &mut Registrar) {
    r.strings(TEXTS);
}

/// `(key, English, Turkish)`; an empty Turkish text falls back to English.
const TEXTS: &[(&str, &str, &str)] = &[
    ("msg_title", "Messages", ""),
    (
        "prefs_damaged",
        "Your settings could not be read, for their file is damaged. It is kept as {}; the program begins with the standard settings. Your own materials were in it too.",
        "",
    ),
    ("msg_all", "All", ""),
    ("msg_errors", "Errors", ""),
    ("msg_warnings", "Warnings", ""),
    ("msg_done", "Finished", ""),
    ("msg_news", "News", ""),
    ("msg_a_warning", "Warning: {}", ""),
    ("msg_a_done", "Done: {}", ""),
    ("msg_clear", "Clear All", ""),
    ("msg_go", "Go To", ""),
    ("msg_copy", "Copy", ""),
    ("msg_remove", "Remove", ""),
    ("msg_details", "Details", ""),
    ("msg_dismiss", "Dismiss", ""),
    ("msg_now", "just now", ""),
    ("msg_ago", "{} min ago", ""),
    ("msg_times", "{} times", ""),
    (
        "msg_failed_many",
        "{} features failed. Tools > Update Diagnosis lists them with the reasons.",
        "",
    ),
    (
        "msg_warned_many",
        "{} features were made with a warning. Tools > Update Diagnosis lists them.",
        "",
    ),
];
