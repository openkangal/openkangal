// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `site`: the settings and texts of the project's site
//! (docs/design/site.md). The command `report_problem` is in `general`.

use crate::registry::Registrar;

pub fn register(r: &mut Registrar) {
    r.settings(kangal_core::site::ROWS);
    r.strings(SETTINGS);
    r.strings(NOTICES);
    r.strings(super::site_update::TEXTS);
    r.strings(PAGES);
    r.strings(REPORT);
    r.strings(ACCOUNT);
    r.strings(MY_REPORTS);
}

/// `(key, English, Turkish)`; an empty Turkish text falls back to English.
const SETTINGS: &[(&str, &str, &str)] = &[
    ("og_site", "Project's site", ""),
    ("o_site_newer", "Ask for newer versions and notices", ""),
    (
        "o_site_newer_help",
        "One question to the project's site in a day. It names the program and its version, nothing about you or your files. A newer version and faults of security are shown at the bell at the top of the window; nothing is fetched or installed without your press of a button. Without it the program asks nothing and the other notices do not come either. Agents and macros cannot change this.",
        "",
    ),
    ("o_site_releases", "Notices about releases", ""),
    ("o_site_releases_help", "Shown at the bell at the top of the window.", ""),
    ("o_site_news", "Notices with news of the project", ""),
    ("o_site_news_help", "Shown at the bell at the top of the window.", ""),
    ("o_site_events", "Notices of events", ""),
    ("o_site_events_help", "Shown at the bell at the top of the window.", ""),
    ("o_site_support", "Support buttons", ""),
    (
        "o_site_support_help",
        "In the start window, in About and after a report. Nothing in the program depends on them.",
        "",
    ),
    ("o_site_address", "Address of the site", ""),
    (
        "o_site_address_help",
        "Empty: the project's own. It must begin with https://; another one is not used. The pages open there and your problem reports go there. Agents and macros cannot change it.",
        "",
    ),
    ("site_support", "Support OpenKangal", ""),
    (
        "site_support_hover",
        "Opens a page in your browser. Nothing in the program depends on it.",
        "",
    ),
    ("site_support_hide", "Hide", ""),
    (
        "site_support_hide_hover",
        "Shows this no more. Tools > Options > General brings it back.",
        "",
    ),
];

const NOTICES: &[(&str, &str, &str)] = &[
    ("site_notices_menu", "Messages...", ""),
    ("nt_newer", "{} is there", ""),
    (
        "nt_fault",
        "The version you use has a known security fault. Please take the newer one.",
        "",
    ),
    ("nt_new", "What Is New", ""),
    ("nt_download", "Download", ""),
    ("nt_skip", "Skip This Version", ""),
    ("nt_later", "Later", ""),
    ("nt_open", "Open", ""),
    ("nt_done", "Done", ""),
    ("nt_none", "There is nothing new.", ""),
    ("nt_answers", "There are answers to your reports.", ""),
    ("nt_check", "Check Now", ""),
    ("nt_current", "You have the newest version.", ""),
    ("nt_unreached", "The site could not be reached.", ""),
    (
        "nt_first",
        "Once a day the program asks the project's site for newer versions and notices. It tells nothing about you. Tools > Options > General changes this.",
        "",
    ),
    ("nt_first_ok", "All Right", ""),
    ("nt_first_no", "Do Not Ask", ""),
];

/// The links of `kangal_core::site::pages`.
const PAGES: &[(&str, &str, &str)] = &[
    ("site_to_report", "Report a Problem", ""),
    ("site_to_guide", "Guide", ""),
    ("site_to_support", "Support OpenKangal", ""),
    ("site_to_download", "Download", ""),
    ("site_to_changelog", "What Is New", ""),
    ("site_to_community", "Community", ""),
    ("site_to_contact", "Contact", ""),
    ("site_to_idea", "Suggest a Feature", ""),
    ("site_to_plugins", "Plugins on the site", ""),
    ("site_to_reports", "My Reports", ""),
    ("site_to_security", "Report a Security Problem", ""),
    ("site_to_privacy", "Privacy", ""),
    ("site_to_account", "My Account", ""),
];

const REPORT: &[(&str, &str, &str)] = &[
    ("problem_report_title", "Report a Problem", ""),
    (
        "pr_message",
        "What did you do, what did you expect, and what happened?",
        "",
    ),
    ("pr_log", "Add the end of the program's log", ""),
    ("pr_picture", "Add a picture of the view", ""),
    ("pr_email", "Add my e-mail address, for questions", ""),
    ("pr_email_hint", "name@example.org", ""),
    ("pr_account", "Send it as {}; it then stands in My Reports", ""),
    (
        "pr_no_account",
        "It goes without your account: the site does not learn who sent it.",
        "",
    ),
    ("pr_all", "This is everything that is sent:", ""),
    (
        "pr_never",
        "Your part and the journal are not sent. The report is private at first.",
        "",
    ),
    ("pr_part_message", "What you wrote", ""),
    (
        "pr_part_report",
        "The program, your system, the name of your document, the last actions, failed features",
        "",
    ),
    ("pr_part_language", "Language", ""),
    ("pr_part_log", "Log", ""),
    ("pr_part_screenshot", "Picture", ""),
    ("pr_part_email", "E-mail address", ""),
    ("pr_goes_to", "It goes to {}", ""),
    ("pr_send", "Send", ""),
    ("pr_save", "Save as a File...", ""),
    ("pr_close", "Close", ""),
    ("pr_sending", "Sending...", ""),
    ("pr_sent", "The report has arrived. Thank you!", ""),
    (
        "pr_link",
        "You can follow it at this address. It is shown only once, so copy it:",
        "",
    ),
    ("pr_copy", "Copy the Address", ""),
    ("pr_follow", "Open in the Browser", ""),
    (
        "pr_failed",
        "The report was not sent: {} Keep it as a file, or send it again.",
        "",
    ),
    ("pr_wait", "Try again in {} min.", ""),
    ("site_failed_unreached", "the site could not be reached.", ""),
    (
        "site_failed_signed_out",
        "the site has signed this program out. You can send it without your account.",
        "",
    ),
    ("site_failed_large", "it is too large for the site.", ""),
    ("site_failed_form", "the site did not accept it as it is.", ""),
    (
        "site_failed_often",
        "the site takes no more reports from here for now.",
        "",
    ),
    ("site_failed_closed", "the site is closed at the moment.", ""),
    ("site_failed_other", "the site had a problem of its own.", ""),
    ("err_site_no_message", "Write what happened first.", ""),
    (
        "err_site_message_long",
        "Your text is longer than 10 000 characters.",
        "",
    ),
    (
        "err_site_email",
        "Write your e-mail address, or take the tick away.",
        "",
    ),
    ("err_site_picture", "The picture is not taken yet.", ""),
    (
        "err_site_picture_large",
        "The picture is larger than the site takes (4 MB, 8000 pixels). Make the window smaller, or leave it out.",
        "",
    ),
    (
        "err_site_too_large",
        "It is larger than 5 MB in all: leave the picture or the log out.",
        "",
    ),
    (
        "err_site_not_live",
        "This version has no site to send reports to yet: save the report as a file.",
        "",
    ),
    (
        "err_site_signed_out",
        "You are not signed in any more. Press Send again to send it without your account.",
        "",
    ),
    ("err_site_no_report", "There is no report to send.", ""),
];

const ACCOUNT: &[(&str, &str, &str)] = &[
    ("acct_title", "Account", ""),
    ("acct_sign_in_menu", "Sign In...", ""),
    ("acct_account_menu", "My Account...", ""),
    ("acct_reports_menu", "My Reports...", ""),
    ("acct_sign_in", "Sign In", ""),
    ("acct_sign_out", "Sign Out", ""),
    ("acct_cancel", "Cancel", ""),
    (
        "acct_why",
        "An account is for one thing: you see the answers to your problem reports here, and can write back. Nothing in the program needs one.",
        "",
    ),
    (
        "acct_sent",
        "Signing in tells the site the name and version of the program, your system and your language. Nothing about your files or your work is sent.",
        "",
    ),
    (
        "acct_password",
        "Your password is asked for by the site in your browser only. This program never asks for it and never sees it.",
        "",
    ),
    ("acct_left", "The code is valid for {} more.", ""),
    (
        "acct_closed",
        "Signing in is closed on the site for now. The program works without it; try again another day.",
        "",
    ),
    ("acct_asking", "Asking the site for a code...", ""),
    (
        "acct_compare",
        "Your browser shows a page of the site. Compare the code there with this one, and allow the program only if they are the same:",
        "",
    ),
    ("acct_copy_code", "Copy the Code", ""),
    (
        "acct_other_device",
        "If no page opens, type this address and the code on this or another device:",
        "",
    ),
    ("acct_open_page", "Open the Page Again", ""),
    ("acct_waiting", "Waiting for you...", ""),
    ("acct_in", "This program is signed in.", ""),
    ("acct_you", "you", ""),
    (
        "acct_this_run",
        "This system has no store for passwords that the program can use: you stay signed in until the program ends.",
        "",
    ),
    ("acct_reports", "My Reports", ""),
    ("acct_on_site", "Open on the Site", ""),
    ("acct_unreached", "The site could not be reached.", ""),
    ("acct_often", "The site gives no more codes for now. Try again later.", ""),
    ("acct_failed", "The site had a problem. Try again later.", ""),
    ("acct_expired", "The code is no longer valid. Sign in again for a new one.", ""),
    ("acct_denied", "It was not allowed on the site.", ""),
    (
        "acct_signed_out",
        "The site has signed this program out. Sign in again if you want to.",
        "",
    ),
    (
        "acct_not_withdrawn",
        "You are signed out here, but the site was not reached. Take this program out of the list on the site too.",
        "",
    ),
    (
        "acct_not_forgotten",
        "The sign-in could not be removed from the system's store for passwords. The site does not accept it any more once it was told.",
        "",
    ),
];

const MY_REPORTS: &[(&str, &str, &str)] = &[
    ("mr_title", "My Reports", ""),
    ("mr_none", "There is no report yet.", ""),
    ("mr_newer", "Newer", ""),
    ("mr_older", "Older", ""),
    ("mr_unread", "New answer", ""),
    ("mr_back", "Back to the List", ""),
    ("mr_by_project", "The project", ""),
    ("mr_by_you", "You", ""),
    ("mr_answer", "Your answer", ""),
    ("mr_answer_do", "Send", ""),
    (
        "mr_claim",
        "A report sent without the account: its address, as it was shown after sending",
        "",
    ),
    ("mr_claim_do", "Add", ""),
    (
        "mr_claim_address",
        "there is no report at this address.",
        "",
    ),
    (
        "mr_claim_other",
        "this report belongs to another account.",
        "",
    ),
    (
        "mr_closed",
        "this report is closed. Send a new one if something is still wrong.",
        "",
    ),
    (
        "mr_gone",
        "the site does not have this report any more.",
        "",
    ),
    ("mr_failed", "That did not work: {}", ""),
    ("mr_state_new", "New", ""),
    ("mr_state_seen", "Seen", ""),
    ("mr_state_in_work", "Being worked on", ""),
    ("mr_state_solved", "Solved", ""),
    ("mr_state_closed", "Closed", ""),
    ("mr_state_unknown", "Sent", ""),
];
