// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `interface`: the commands about the window itself: Customize, the
//! command list, the standard layout, branches of the tree, documents side by
//! side, macros (docs/design/interface-customize.md). The session runs them
//! (`kangal_core::interface::run`).

use crate::interface::macros::SLOTS;
use crate::registry::{Cmd, Menu, Registrar};

pub fn register(r: &mut Registrar) {
    for id in [
        "tree_collapse_all",
        "tree_expand_first",
        "tree_expand_second",
        "tree_expand_all",
        "tree_check_names",
        "window_tile_horizontal",
        "window_tile_vertical",
        "window_cascade",
        "macro_record",
    ]
    .into_iter()
    .chain(SLOTS)
    {
        r.command(Cmd::new(id).order(1286));
    }
    for id in [
        "repeat_last",
        "customize",
        "command_list",
        "standard_layout",
        "theme_background",
        "theme_dark",
        "theme_light",
        "theme_high_contrast",
        "background_dark",
        "background_light",
    ] {
        r.command(Cmd::new(id).without_document().order(1286));
    }
    r.menu(Menu::Edit, 25, "repeat_last");
    r.command(Cmd::new("tree_filter").shortcut("Ctrl+Shift+F").order(1286));
    r.menu(Menu::Tree, 190, "tree_filter");
    r.menu(Menu::Tree, 200, "tree_collapse_all");
    r.menu(Menu::Tree, 201, "tree_expand_first");
    r.menu(Menu::Tree, 202, "tree_expand_second");
    r.menu(Menu::Tree, 203, "tree_expand_all");
    r.menu(Menu::Tree, 204, "tree_check_names");
    r.menu(Menu::Tools, 22, "customize");
    r.menu(Menu::Tools, 23, "command_list");
    r.menu(Menu::Tools, 24, "standard_layout");
    r.menu(Menu::Tools, 48, "macro_record");
    r.menu(Menu::Theme, 20, "theme_background");
    r.menu(Menu::Theme, 30, "theme_dark");
    r.menu(Menu::Theme, 40, "theme_light");
    r.menu(Menu::Theme, 50, "theme_high_contrast");
    r.menu(Menu::Theme, 60, "background_dark");
    r.menu(Menu::Theme, 70, "background_light");
    r.menu(Menu::Window, 30, "window_tile_horizontal");
    r.menu(Menu::Window, 40, "window_tile_vertical");
    r.menu(Menu::Window, 50, "window_cascade");
    r.help(crate::help::interface::ENTRIES);
    r.strings(TEXT);
}

/// `(key, English, Turkish)`; an empty Turkish text falls back to English.
const TEXT: &[(&str, &str, &str)] = &[
    ("customize", "Customize...", ""),
    ("command_list", "Command List...", ""),
    ("repeat_last", "Repeat Last Command", ""),
    ("standard_layout", "Standard Layout", ""),
    ("menu_tree", "Tree", ""),
    ("menu_theme", "Theme and Background", ""),
    ("theme_background", "Theme of the Background", ""),
    ("theme_dark", "Dark Theme", ""),
    ("theme_light", "Light Theme", ""),
    ("theme_high_contrast", "High Contrast Theme", ""),
    ("background_dark", "Dark Background", ""),
    ("background_light", "Light Background", ""),
    ("tree_filter", "Filter the Tree", ""),
    ("tree_filter_hint", "Words of a name", ""),
    ("tree_filter_none", "No row has these words", ""),
    ("tree_filter_close", "Show the whole tree again", ""),
    (
        "tree_width_drag",
        "Width of the tree: drag it, double-click for the width of its names",
        "",
    ),
    ("tree_standard_parts", "Standard parts", ""),
    ("tree_select_all", "Select These", ""),
    ("tree_hide_all", "Hide These", ""),
    ("tree_show_all", "Show These", ""),
    ("tree_leave_out", "Leave Out of the Tree", ""),
    (
        "tree_leave_out_hint",
        "Those with a fault stay. Tools > Customize, page Tree, lists them again",
        "",
    ),
    ("tree_some_hidden", "{} hidden", ""),
    ("tree_some_failed", "{} with an error", ""),
    ("tree_some_waiting", "{} not satisfied", ""),
    ("tree_some_fixed", "{} fixed", ""),
    ("tree_collapse_all", "Collapse All", ""),
    ("tree_expand_first", "Expand First Level", ""),
    ("tree_expand_second", "Expand Two Levels", ""),
    ("tree_expand_all", "Expand All", ""),
    ("tree_check_names", "Find Duplicate Names", ""),
    ("window_tile_horizontal", "Tile Horizontally", ""),
    ("window_tile_vertical", "Tile Vertically", ""),
    ("window_cascade", "Cascade", ""),
    ("macro_record", "Record Macro", ""),
    ("user_macro_1", "Macro 1", ""),
    ("user_macro_2", "Macro 2", ""),
    ("user_macro_3", "Macro 3", ""),
    ("user_macro_4", "Macro 4", ""),
    ("user_macro_5", "Macro 5", ""),
    ("user_macro_6", "Macro 6", ""),
    ("user_macro_7", "Macro 7", ""),
    ("user_macro_8", "Macro 8", ""),
    ("user_macro_9", "Macro 9", ""),
    ("user_macro_10", "Macro 10", ""),
    ("tb_favourites", "FAVOURITES", ""),
    // Why a command cannot start
    ("if_why_macro", "No macro is stored here", ""),
    ("if_why_documents", "Needs two open documents", ""),
    ("if_why_repeat", "No earlier command that can run now", ""),
    // Notes in the status bar
    (
        "layout_standard_now",
        "The standard layout is back; Customize can put your own layout back",
        "",
    ),
    (
        "macro_recording",
        "Recording a macro: choose Record Macro again to stop",
        "",
    ),
    ("macro_new_name", "Macro {}", ""),
    ("macro_kept", "Macro stored; give it a name", ""),
    ("macro_empty", "Nothing was done: no macro stored", ""),
    (
        "macro_full",
        "All macro places are taken: delete one first",
        "",
    ),
    (
        "macro_other_document",
        "The recording belonged to another document: no macro stored",
        "",
    ),
    (
        "tree_names_unique",
        "Every name in the tree is used once",
        "",
    ),
    ("tree_names_double", "Used more than once: {}", ""),
    // The Customize window
    ("customize_title", "Customize", ""),
    ("ifp_commands", "Commands", ""),
    ("ifp_toolbars", "Toolbars", ""),
    ("ifp_tabs", "Tabs", ""),
    ("ifp_look", "Look", ""),
    ("ifp_tree", "Tree", ""),
    ("ifp_documents", "Documents", ""),
    ("ifp_mouse", "Mouse", ""),
    ("ifp_macros", "Macros", ""),
    ("if_reset_page", "Reset this page", ""),
    ("if_search", "Name, place or shortcut", ""),
    ("if_this_workbench", "This workbench only", ""),
    ("if_without_button", "Without a button", ""),
    ("if_only_favourites", "Favourites", ""),
    ("if_recent", "Used last", ""),
    ("if_count", "{} commands", ""),
    ("if_count_one", "{} command", ""),
    ("if_run", "Run", ""),
    ("if_add_to", "Add to", ""),
    ("if_favourite", "Favourite: {}", ""),
    ("if_favourite_add", "Add to Favourites", ""),
    ("if_favourite_remove", "Remove from Favourites", ""),
    ("if_has_button", "Has a button", ""),
    ("if_own", "Your toolbars", ""),
    ("if_program", "Toolbars of this workbench", ""),
    ("if_new_toolbar", "New Toolbar", ""),
    ("if_new_tab", "New Tab", ""),
    ("if_title", "Title", ""),
    ("if_everywhere", "In every workbench", ""),
    ("if_delete", "Delete", ""),
    ("if_remove", "Remove {}", ""),
    ("if_earlier", "Move {} earlier", ""),
    ("if_later", "Move {} later", ""),
    ("if_shown", "Shown", ""),
    ("if_missing", "{} (not in this build)", ""),
    ("if_reset_tools", "Reset tools", ""),
    ("if_add_tool", "Add a tool", ""),
    ("if_no_tabs", "No tabs of your own yet", ""),
    ("if_tab_holds", "Toolbars in this tab", ""),
    ("if_put_back", "Put My Layout Back", ""),
    ("if_copy_layout", "Copy Layout as Text", ""),
    ("if_import_layout", "Import", ""),
    ("if_paste_layout", "Paste a layout text here", ""),
    ("if_layout_copied", "The layout is on the clipboard", ""),
    ("if_layout_read", "Layout imported", ""),
    (
        "if_layout_read_missing",
        "Layout imported; not in this build: {}",
        "",
    ),
    (
        "if_layout_refused",
        "This is not a layout of OpenKangal",
        "",
    ),
    ("if_macro_steps", "{} steps", ""),
    ("if_macro_steps_one", "{} step", ""),
    ("if_no_macros", "No macros yet", ""),
    ("if_macro_paste", "Paste a journal text here", ""),
    ("if_macro_import", "Add as Macro", ""),
    (
        "if_macro_refused",
        "This is no journal, or all places are taken",
        "",
    ),
    (
        "if_direction_note",
        "The wheel's direction is in Tools > Options",
        "",
    ),
    // Rows and their headings
    ("if_g_window", "Window", ""),
    ("if_g_ribbon", "Ribbon and toolbars", ""),
    ("if_g_look", "Look", ""),
    ("if_g_branches", "Branches", ""),
    ("if_g_lists", "The tree lists", ""),
    ("if_g_windows", "Open documents", ""),
    ("if_g_start", "Start page", ""),
    ("if_g_status", "Status line", ""),
    ("if_g_buttons", "Buttons", ""),
    ("if_g_wheel", "Wheel", ""),
    ("if_g_touch", "Touch and pen", ""),
    ("if_theme", "Theme", ""),
    ("if_theme_background", "Same as the background", ""),
    ("if_theme_dark", "Dark", ""),
    ("if_theme_light", "Light", ""),
    ("if_theme_contrast", "High contrast", ""),
    ("if_scale", "Size of everything", ""),
    ("if_density", "Spacing", ""),
    ("if_density_normal", "Normal", ""),
    ("if_density_compact", "Compact", ""),
    ("if_density_relaxed", "Relaxed", ""),
    ("if_icon_size", "Icon size", ""),
    ("if_captions", "Names under large buttons", ""),
    ("if_tooltips", "Tooltips", ""),
    ("if_tooltips_full", "Full", ""),
    ("if_tooltips_short", "Name only", ""),
    ("if_tooltips_none", "None", ""),
    ("if_tree_place", "Where", ""),
    ("if_tree_place_view", "Over the view", ""),
    ("if_tree_place_left", "Left panel", ""),
    ("if_tree_place_right", "Right panel", ""),
    ("if_tree_place_window", "Own window", ""),
    ("if_tree_width", "Width", ""),
    ("if_tree_text", "Text size", ""),
    ("if_tree_lines", "Lines", ""),
    ("if_tree_lines_none", "None", ""),
    ("if_tree_lines_branches", "Along the branches", ""),
    ("if_tree_order", "Order", ""),
    ("if_tree_order_history", "As made", ""),
    ("if_tree_order_name", "By name", ""),
    ("if_tree_order_kind", "By kind", ""),
    ("if_tree_depth", "Open in a new document", ""),
    ("if_tree_depth_all", "Everything", ""),
    ("if_tree_depth_1", "One level", ""),
    ("if_tree_depth_2", "Two levels", ""),
    ("if_tree_depth_3", "Three levels", ""),
    ("if_tree_follow", "Open the branch of what is selected", ""),
    ("if_g_components", "Components of a product", ""),
    ("if_tree_names", "A row shows", ""),
    ("if_tree_names_both", "Part number and instance", ""),
    ("if_tree_names_part_number", "Part number", ""),
    ("if_tree_names_instance", "Instance name", ""),
    ("if_tree_fold", "Equal neighbours in one row", ""),
    ("if_tree_groups", "Standard parts in a group", ""),
    ("if_tree_fold_from", "From how many", ""),
    ("if_tree_planes", "Origin planes", ""),
    ("if_tree_axis_parts", "Axes and planes of axis systems", ""),
    ("if_tree_parameters", "Parameters", ""),
    ("if_tree_relations", "Relations", ""),
    ("if_tree_sketch_geometry", "Geometry of sketches", ""),
    ("if_tree_sketch_constraints", "Constraints of sketches", ""),
    ("if_tree_materials", "Materials", ""),
    ("if_tree_constraints", "Constraints of products", ""),
    ("if_arrange", "Shown", ""),
    ("if_arrange_single", "One at a time", ""),
    ("if_arrange_horizontal", "One above the other", ""),
    ("if_arrange_vertical", "Side by side", ""),
    ("if_arrange_cascade", "Cascaded", ""),
    ("if_start_page", "Recent files when nothing is open", ""),
    ("if_recent_files", "How many", ""),
    ("if_recent_pictures", "Pictures", ""),
    ("if_status_units", "Units", ""),
    ("if_status_filter", "Selection filter", ""),
    ("if_status_coordinates", "Coordinates under the cursor", ""),
    ("if_navigation", "Moving the view", ""),
    (
        "if_nav_middle_pan",
        "Middle pans, with a second button turns",
        "",
    ),
    ("if_nav_middle_rotate", "Middle turns, with Shift pans", ""),
    ("if_nav_right_rotate", "Right turns, middle pans", ""),
    ("if_wheel_step", "Step", ""),
    ("if_wheel_centre", "Zoom about", ""),
    ("if_zoom_pointer", "The cursor", ""),
    ("if_zoom_centre", "The middle of the view", ""),
    ("if_touch_drag", "One finger", ""),
    ("if_touch_select", "Selects, as the left button", ""),
    ("if_touch_rotate", "Turns the view", ""),
    ("if_touch_pan", "Pans the view", ""),
    ("start_recent", "Recent files", ""),
    ("start_forget", "Remove {} from the list", ""),
    ("status_no_filter", "No filter", ""),
];
