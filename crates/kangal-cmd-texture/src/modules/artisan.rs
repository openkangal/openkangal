// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `artisan`: node graphs in the part (docs/design/artisan-core.md):
//! Tools > Artisan Graph makes `Artisan.N`; its graph is edited in the
//! canvas of the front end (G2) and through the Session (and MCP).

#[allow(unused_imports)]
use crate::commands::*;
use crate::registry::{Cmd, FeatureHooks, Menu, Registrar};

pub fn register(r: &mut Registrar) {
    r.command(Cmd::new("artisan_create").order(472));
    r.menu(Menu::Tools, 47, "artisan_create");
    r.feature(FeatureHooks {
        kind: "Artisan",
        command: Some("artisan_create"),
        tree_icon: "artisan",
    });
    r.help(crate::help::artisan::ENTRIES);
    r.strings(TEXT);
    super::artisan_blocks::register(r);
}

/// `(key, English, Turkish)`. UI text is English for now: the Turkish
/// column carries the English text.
const TEXT: &[(&str, &str, &str)] = &[
    ("artisan_create", "Artisan Graph", "Artisan Graph"),
    (
        "err_artisan",
        "A published output of the graph failed",
        "A published output of the graph failed",
    ),
    (
        "err_artisan_positions",
        "The Artisan graph that gives the positions failed",
        "The Artisan graph that gives the positions failed",
    ),
    ("f_artisan_output", "Output", "Output"),
    (
        "artisan_status_empty",
        "{} is empty: add nodes and publish numbers or points",
        "{} is empty: add nodes and publish numbers or points",
    ),
    (
        "artisan_status",
        "{} holds {} node(s) and publishes {} number(s) and {} point(s)",
        "{} holds {} node(s) and publishes {} number(s) and {} point(s)",
    ),
    ("artisan_status_failed", "{} fails: {}", "{} fails: {}"),
    (
        "fx_err_read_only",
        "{} is given by its Artisan graph: no value or formula can set it",
        "{} is given by its Artisan graph: no value or formula can set it",
    ),
    // The graph canvas (G2).
    ("artisan_edit_graph", "Edit Graph", "Edit Graph"),
    ("ac_title", "{} graph", "{} graph"),
    ("ac_close", "Close", "Close"),
    ("ac_close_tip", "Close the canvas: its edits are one Undo step", "Close the canvas: its edits are one Undo step"),
    ("ac_fit", "Fit", "Fit"),
    ("ac_fit_tip", "Show every node", "Show every node"),
    ("ac_profile", "Profile", "Profile"),
    ("ac_profile_tip", "Run every node again and show how long each took", "Run every node again and show how long each took"),
    ("ac_profile_total", "All nodes: {} ms", "All nodes: {} ms"),
    ("ac_profile_cached", "cached", "cached"),
    ("ac_empty_hint", "Double-click or press Tab to add a node", "Double-click or press Tab to add a node"),
    ("ac_find_hint", "Search nodes", "Search nodes"),
    ("ac_no_match", "No node type matches", "No node type matches"),
    ("ac_inspector", "Inspector", "Inspector"),
    ("ac_n_selected", "{} nodes selected", "{} nodes selected"),
    ("ac_node_type", "Type", "Type"),
    ("ac_options", "Options", "Options"),
    ("ac_inputs", "Inputs", "Inputs"),
    ("ac_outputs", "Outputs", "Outputs"),
    ("ac_wired", "wired", "wired"),
    ("ac_in_degrees", "= {} deg", ""),
    ("ac_in_degrees_tip", "The port takes radians. Type 90 deg for an angle in degrees.", ""),
    ("ac_matching", "Matching", "Matching"),
    ("ac_match_longest", "Longest list", "Longest list"),
    ("ac_match_shortest", "Shortest list", "Shortest list"),
    ("ac_match_cross", "Cross reference", "Cross reference"),
    ("ac_by_order", "Pair branches by order", "Pair branches by order"),
    ("ac_graft", "Graft", "Graft"),
    ("ac_flatten", "Flatten", "Flatten"),
    ("ac_simplify", "Simplify", "Simplify"),
    ("ac_reverse", "Reverse", "Reverse"),
    ("ac_publish", "Publish", "Publish"),
    ("ac_publish_tip", "Publish this output: numbers become parameters of the part, points become points of the feature", "Publish this output: numbers become parameters of the part, points become points of the feature"),
    ("ac_publish_number", "as numbers", "as numbers"),
    ("ac_publish_point", "as points", "as points"),
    ("ac_published", "Published", "Published"),
    ("ac_unpublish", "Unpublish", "Unpublish"),
    ("ac_published_as", "Published as {}", "Published as {}"),
    ("ac_delete", "Delete", "Delete"),
    ("ac_copy", "Copy (Ctrl+C)", "Copy (Ctrl+C)"),
    ("ac_paste", "Paste (Ctrl+V)", "Paste (Ctrl+V)"),
    ("ac_viewer_empty", "No data", "No data"),
    // The window of a Macro block (docs/design/artisan-core.md, 21).
    ("mac_title", "Macro", ""),
    ("mac_open", "Edit Macro...", ""),
    ("mac_start", "Start From", ""),
    ("mac_kept", "Your macros, their text alone:", ""),
    ("mac_inputs", "Inputs", ""),
    ("mac_inputs_tip", "Names with commas: width = 20, sizes: list. The value after = is used without a wire.", ""),
    ("mac_outputs", "Outputs", ""),
    ("mac_outputs_tip", "Names with commas: area, places: point. The macro gives each a value; a point is a list of three numbers.", ""),
    ("mac_right", "No mistake found. It computes values only: commands for the part belong to Tools > Macros.", ""),
    ("mac_use", "Use This Macro", ""),
    ("mac_line", "Line {}", ""),
    // The table of a catalogue (docs/design/market-items.md).
    ("cat_title", "Catalogue", ""),
    ("cat_open", "Edit Table...", ""),
    ("cat_name", "Name", ""),
    ("cat_paste", "Paste Table", ""),
    ("cat_paste_tip", "Paste the table here with its row of names, from a spreadsheet or as CSV. Units stand in brackets: Mass (g). The first column names the items.", ""),
    ("cat_size", "{} items, {} columns", ""),
    ("cat_use", "Use This Table", ""),
    ("cat_file", "Read File...", ""),
    ("cat_file_tip", "Fill the catalogue from a CSV or tab text file", ""),
    ("cat_again", "Read Again", ""),
    ("cat_again_tip", "Read the same file again; the status bar says what changed in it", ""),
    ("cat_save", "Save as CSV...", ""),
    ("cat_save_tip", "Store the table for a spreadsheet", ""),
    ("cat_from", "Read from {}", ""),
    ("cat_item", "Item", ""),
    ("cat_new_item", "name of an item", ""),
    ("cat_add_item", "Add Item", ""),
    ("cat_remove_item", "Take the item out", ""),
    ("cat_new_column", "property (unit)", ""),
    ("cat_add_column", "Add Column", ""),
    ("cat_remove_column", "Remove Column", ""),
    ("cat_header", "Name and unit", ""),
    ("cat_number", "Number", ""),
    ("cat_text", "Text", ""),
    ("cat_role", "What it is", ""),
    ("cat_role_none", "A property", ""),
    ("cat_role_maker", "Maker", ""),
    ("cat_role_order", "Order number", ""),
    ("cat_role_mass", "Mass", ""),
    ("cat_role_price", "Price", ""),
    ("cat_role_source", "Source of the data", ""),
    ("cat_role_date", "Date of the data", ""),
    ("cat_unknown", "Not known", ""),
    ("cat_empty", "No items yet: paste a table, read a file, or add an item and a column", ""),
    ("ac_disconnect", "Disconnect", "Disconnect"),
    ("ac_disconnect_from", "Disconnect from {}", "Disconnect from {}"),
    ("ac_extract", "Extract to an input node", "Extract to an input node"),
    ("ac_cannot_wire", "{} gives {}, which {} cannot take", "{} gives {}, which {} cannot take"),
    ("ac_state_ok", "Ok", "Ok"),
    ("ac_state_stale", "Not up to date: the run was stopped", "Not up to date: the run was stopped"),
    ("ac_missing_type", "Unknown node type {}: kept with its data", "Unknown node type {}: kept with its data"),
    // Reference from Part by picks.
    ("ac_from_selection", "From Selection", "From Selection"),
    (
        "ac_from_selection_tip",
        "Add a part geometry node for each face, edge, vertex or feature selected in the view",
        "Add a part geometry node for each face, edge, vertex or feature selected in the view",
    ),
    (
        "ac_from_selection_empty",
        "Select faces, edges, vertices or features in the view first: each becomes a part geometry node",
        "Select faces, edges, vertices or features in the view first: each becomes a part geometry node",
    ),
];
