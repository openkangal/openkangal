// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `macros`: the macro window and the language of macros
//! (docs/design/macros.md). Recording and the ten macro commands are the
//! interface's (`kangal_core::interface::macros`).

use kangal_core::registry::{Cmd, MacroHooks, Menu, Registrar};
use kangal_core::workbench::WorkbenchId;

/// Registers what macros add to the program.
pub fn register(r: &mut Registrar) {
    r.command(Cmd::new("macro_window").without_document().order(1287));
    r.menu(Menu::Tools, 49, "macro_window");
    r.command(Cmd::new("plugin_window").without_document().order(1288));
    r.menu(Menu::Tools, 50, "plugin_window");
    // In the tree's menu of a feature a plugin made.
    let part = WorkbenchId::PartDesign;
    r.command(Cmd::new("result_alone").on(part).order(1289));
    r.command(Cmd::new("result_release").on(part).order(1290));
    r.macros(MacroHooks {
        write: crate::write,
        check: |text| crate::check(text).map_err(|e| e.to_string()),
        run: crate::run_to_end,
    });
    crate::allowed::register(r);
    r.help(crate::help::ENTRIES);
    r.strings(TEXT);
}

/// `(key, English, Turkish)`; an empty Turkish text falls back to English.
const TEXT: &[(&str, &str, &str)] = &[
    ("macro_window", "Macros...", ""),
    ("macro_window_title", "Macros", ""),
    ("mw_run", "Run", ""),
    ("mw_step", "Next Line", ""),
    ("mw_go_on", "Go On", ""),
    ("mw_stop", "Stop", ""),
    ("mw_new", "New Macro", ""),
    ("mw_ask", "Ask for This Value", ""),
    (
        "mw_ask_tip",
        "The number set on the line of the cursor is asked for at every run",
        "",
    ),
    ("mw_no_number", "This line sets no number", ""),
    ("mw_fine", "No mistakes", ""),
    ("mw_values", "Values for this run", ""),
    ("mw_start", "Start", ""),
    ("mw_at_line", "At line {}", ""),
    ("mw_running", "Running...", ""),
    ("mw_done", "Done", ""),
    ("mw_choose", "Choose a macro at the left, or record one", ""),
    ("mw_no_document", "A macro needs an open document", ""),
    ("mw_printed", "Printed", ""),
    ("mw_mine", "My macros", ""),
    ("mw_in_document", "In this part", ""),
    ("mw_keep_in_part", "Keep in the Part", ""),
    ("mw_keep_for_me", "Copy to My Macros", ""),
    ("mw_take_out", "Take out of the Part", ""),
    (
        "mw_trust",
        "This macro came with the part. Read it before it runs: it can change this part and offer you files to save, and nothing else.",
        "",
    ),
    ("mw_trust_yes", "I Have Read It, Run It", ""),
    ("mw_trust_copy", "I Have Read It, Copy It", ""),
    ("err_macro_name", "A macro needs a name", ""),
    ("err_macro_long", "This macro is too long to be kept in a part", ""),
    ("err_macro_place", "Macros are kept in parts only", ""),
    ("result_alone", "Edit This Feature Alone", ""),
    ("result_release", "Release from the Plugin", ""),
    (
        "note_plugin_missing",
        "Features of this part were made with the plugin {}, which is not here. They stay as they are; each can be edited by itself",
        "",
    ),
    (
        "note_plugin_off",
        "Features of this part were made with the plugin {}, which is off (Tools > Plugins). They stay as they are; each can be edited by itself",
        "",
    ),
    (
        "note_plugin_other",
        "Features of this part were made with the plugin {}: the version here is the one in brackets. They stay as they are until you change their values",
        "",
    ),
    ("plugin_window", "Plugins...", ""),
    ("plugin_window_title", "Plugins", ""),
    (
        "pw_safe",
        "A plugin is off until you turn it on. It reaches the program through scripts only.",
        "",
    ),
    (
        "pw_none",
        "There are none. Put the folder of a plugin into the folder 'plugins' beside the program's preferences and start the program again.",
        "",
    ),
    ("pw_wants_more", "It is off: this version wants more than you allowed", ""),
    ("pw_command", "Command", ""),
    ("pw_block", "Artisan block", ""),
    (
        "pw_blocks_later",
        "Blocks come and go at the next start of the program",
        "",
    ),
    ("pw_may", "It can:", ""),
    ("pw_may_read", "read the open document while one of its commands runs", ""),
    (
        "pw_may_change_document",
        "change the open document, as one undo step for each command",
        "",
    ),
    (
        "pw_may_save_files",
        "offer files to save; you choose where, every time",
        "",
    ),
    (
        "pw_may_run_program",
        "start its own program on this computer. That program can do whatever you can: read and change your files and use the network. Turn it on only if you trust who made it",
        "",
    ),
    ("gen_running", "Generator", ""),
    ("gen_stop", "Stop", ""),
    ("gen_busy", "A generator still works; stop it first, or wait for it", ""),
    ("gen_waits", "Done; it goes on when you have closed the open dialog or sketch", ""),
    ("progress_generate", "{feature}: {index} %", ""),
    ("pw_materials", "Add Its Materials to Mine", ""),
    ("pw_materials_read", "{} material libraries were added", ""),
    ("pw_remove", "Remove...", ""),
    (
        "pw_remove_sure",
        "Take it out of the plugin folder? Its files are moved, not deleted.",
        "",
    ),
    ("pw_remove_yes", "Remove", ""),
    ("pw_remove_no", "Keep", ""),
    ("pw_removed", "Moved to {}", ""),
];
