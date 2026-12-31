// SPDX-License-Identifier: AGPL-3.0-or-later
//! The texts of the update (docs/design/site.md, "The update"). The keys of what
//! can go wrong are those of `kangal_update::Why`.

/// `(key, English, Turkish)`; an empty Turkish text falls back to English.
pub(super) const TEXTS: &[(&str, &str, &str)] = &[
    (
        "upd_what",
        "The program can fetch it, check that it comes from the project, and put it in place. You can go on working meanwhile.",
        "",
    ),
    ("upd_update", "Update Now", ""),
    ("upd_cancel", "Stop the Update", ""),
    ("upd_again", "Try Again", ""),
    ("upd_restart", "Restart Now", ""),
    ("upd_asking", "The site is asked for the package.", ""),
    ("upd_fetching", "{} of {} MB", ""),
    ("upd_unpacking", "The package is checked and unpacked.", ""),
    (
        "upd_ready",
        "Version {} is ready. The program asks about unsaved work, closes, and comes back with the documents that are open now. Until you press the button nothing changes.",
        "",
    ),
    (
        "upd_computes",
        "Something is still being computed. Wait for it or stop it, then restart.",
        "",
    ),
    (
        "upd_older",
        "The site told of version {}, but the package it gave is version {}. That is signed by the project too; if this stays so, look on the page of the project.",
        "",
    ),
    (
        "upd_for_others",
        "This computer computes for {} now. Wait for it or end it under Other Computers, then restart.",
        "",
    ),
    (
        "upd_busy",
        "Another window of the program is taking an update or has one ready. Restart it there, or close that window, then try again here.",
        "",
    ),
    (
        "upd_others",
        "Another window of the program is open, or an agent works with the program without one. Close it, then restart.",
        "",
    ),
    (
        "upd_unreached",
        "The package could not be fetched: there was no answer, or the connection broke off.",
        "",
    ),
    (
        "upd_not_ours",
        "What the site gave is not signed by the project, so nothing was taken from it.",
        "",
    ),
    ("upd_not_newer", "The site has no newer version ready for an update.", ""),
    ("upd_no_package", "There is no package for this system yet.", ""),
    (
        "upd_address",
        "The package lies at an address the program does not fetch from.",
        "",
    ),
    (
        "upd_damaged",
        "The package did not arrive as it was made, so it was thrown away.",
        "",
    ),
    ("upd_package", "The package cannot be used, so nothing was changed.", ""),
    (
        "upd_folder",
        "The program may not write in its own folder. Take the package from the page and unpack it yourself.",
        "",
    ),
    (
        "upd_managed",
        "The program was installed by the system. Update it there, or take the package from the page.",
        "",
    ),
    ("upd_stopped", "The update was stopped.", ""),
    (
        "upd_exchange",
        "The files could not be exchanged. The version you had is used on.",
        "",
    ),
    (
        "upd_came_back",
        "The new version did not start, so the version you had is back.",
        "",
    ),
];
