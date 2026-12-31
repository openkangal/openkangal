// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `selection`: what is selected and how: traps, neighbours, scope,
//! search, selection sets, groups, isolate (docs/design/selection.md). They
//! are in Edit > Select and View > Visibility, in the tool search and in the
//! context menus; the bottom bar keeps the few it had.

#[allow(unused_imports)]
use crate::commands::*;
use crate::registry::{Cmd, Menu, Registrar};
use crate::workbench::TreeMenuEntry;
use crate::workbench::WorkbenchId::PartDesign as PD;

pub fn register(r: &mut Registrar) {
    r.settings(crate::selecting::settings::ROWS);
    r.command(Cmd::new("select_other").order(5000));
    r.command(Cmd::new("select_all").shortcut("Ctrl+A").order(5010));
    r.command(Cmd::new("select_invert").order(5020));
    r.command(Cmd::new("select_tangent").order(5030));
    r.command(Cmd::new("select_loop").order(5040));
    r.command(Cmd::new("select_connected").order(5050));
    r.command(Cmd::new("select_same_radius").order(5060));
    r.command(Cmd::new("select_same_colour").order(5070));
    r.command(Cmd::new("select_same_type").order(5080));
    r.command(Cmd::new("select_same_feature").order(5090));
    r.command(Cmd::new("select_parents").order(5100));
    r.command(Cmd::new("select_children").order(5110));
    r.command(Cmd::new("trap_polygon").order(5120));
    r.command(Cmd::new("trap_free_hand").order(5130));
    r.command(Cmd::new("trap_outside").order(5140));
    r.command(Cmd::new("trap_outside_intersecting").order(5150));
    r.command(Cmd::new("trap_above_geometry").order(5160));
    r.command(Cmd::new("trap_visible_only").order(5170));
    r.command(Cmd::new("select_preselection").order(5180));
    r.command(Cmd::new("scope_all").order(5190));
    r.command(Cmd::new("scope_part").order(5200));
    r.command(Cmd::new("scope_body").order(5210));
    r.command(Cmd::new("filter_reset").order(5220));
    r.command(
        Cmd::new("search")
            .shortcut("Ctrl+F")
            .create(|cx| Box::new(organise::search::Search::new(cx)))
            .order(5230),
    );
    r.command(
        Cmd::new("selection_sets")
            .on(PD)
            .create(|_| Box::new(organise::sets::SelectionSets::new()))
            .order(5240),
    );
    r.command(
        Cmd::new("group")
            .on(PD)
            .create(|_| Box::new(organise::group::Group::new()))
            .order(5250),
    );
    r.command(
        Cmd::new("template_save")
            .on(PD)
            .create(|cx| Box::new(template::save::SaveTemplate::new(cx)))
            .order(5252),
    );
    r.command(
        Cmd::new("template_insert")
            .on(PD)
            .create(|cx| Box::new(template::insert::InsertTemplate::new(cx)))
            .order(5254),
    );
    r.command(
        Cmd::new("template_renew")
            .on(PD)
            .create(|_| Box::new(template::renew::RenewTemplate::new()))
            .order(5256),
    );
    r.command(
        Cmd::new("template_block")
            .on(PD)
            .create(|_| Box::new(template::block::Block::default()))
            .order(5258),
    );
    r.command(Cmd::new("ungroup").on(PD).order(5260));
    r.command(Cmd::new("isolate").order(5270));
    r.command(Cmd::new("hide_others").order(5280));
    r.command(Cmd::new("show_all").order(5290));
    r.command(Cmd::new("swap_hidden").order(5300));
    r.command(
        Cmd::new("show_by_kind")
            .on(PD)
            .create(|_| Box::new(organise::kinds::ShowByKind::new()))
            .order(5310),
    );
    r.menu(Menu::Select, 10, "search");
    r.menu(Menu::Select, 20, "select_other");
    r.menu(Menu::Select, 30, "select_all");
    r.menu(Menu::Select, 40, "select_invert");
    r.menu(Menu::Select, 50, "select_tangent");
    r.menu(Menu::Select, 60, "select_loop");
    r.menu(Menu::Select, 70, "select_connected");
    r.menu(Menu::Select, 80, "select_same_radius");
    r.menu(Menu::Select, 90, "select_same_colour");
    r.menu(Menu::Select, 100, "select_same_type");
    r.menu(Menu::Select, 110, "select_same_feature");
    r.menu(Menu::Select, 120, "select_parents");
    r.menu(Menu::Select, 130, "select_children");
    r.menu(Menu::Select, 140, "trap_polygon");
    r.menu(Menu::Select, 150, "trap_free_hand");
    r.menu(Menu::Select, 160, "trap_outside");
    r.menu(Menu::Select, 170, "trap_outside_intersecting");
    r.menu(Menu::Select, 180, "trap_above_geometry");
    r.menu(Menu::Select, 190, "trap_visible_only");
    r.menu(Menu::Select, 200, "select_preselection");
    r.menu(Menu::Select, 210, "scope_all");
    r.menu(Menu::Select, 220, "scope_part");
    r.menu(Menu::Select, 230, "scope_body");
    r.menu(Menu::Select, 240, "filter_reset");
    r.menu(Menu::Select, 250, "selection_sets");
    r.menu(Menu::Select, 260, "group");
    r.menu(Menu::Select, 270, "ungroup");
    r.menu(Menu::Visibility, 10, "isolate");
    r.menu(Menu::Visibility, 20, "hide_others");
    r.menu(Menu::Visibility, 30, "show_all");
    r.menu(Menu::Visibility, 40, "swap_hidden");
    r.menu(Menu::Visibility, 50, "show_by_kind");
    r.help(crate::help::selection::ENTRIES);
    r.menu(Menu::Edit, 82, "template_save");
    r.menu(Menu::Edit, 84, "template_insert");
    r.menu(Menu::Edit, 85, "template_renew");
    r.menu(Menu::Edit, 86, "template_block");
    r.tree_menu(177, TreeMenuEntry::Command("template_save"));
    r.help(crate::help::organise::ENTRIES);
    r.help(crate::help::template::ENTRIES);
    r.strings(TEXT);
}

/// `(key, English, Turkish)`; an empty Turkish text falls back to English.
const TEXT: &[(&str, &str, &str)] = &[
    ("select_other", "Other Selection...", ""),
    ("select_all", "Select All", ""),
    ("select_invert", "Invert Selection", ""),
    ("select_tangent", "Tangent Chain", ""),
    ("select_loop", "Loop", ""),
    ("select_connected", "Connected Faces", ""),
    ("select_same_radius", "Same Radius", ""),
    ("select_same_colour", "Same Colour", ""),
    ("select_same_type", "Same Type", ""),
    ("select_same_feature", "Faces of the Same Feature", ""),
    ("select_parents", "Parents", ""),
    ("select_children", "Children", ""),
    ("trap_polygon", "Polygon Trap", ""),
    ("trap_free_hand", "Free Hand Trap", ""),
    ("trap_outside", "Outside Trap", ""),
    ("trap_outside_intersecting", "Outside Intersecting Trap", ""),
    ("trap_above_geometry", "Trap Above Geometry", ""),
    ("trap_visible_only", "Trap Only What Is Seen", ""),
    ("select_preselection", "Preselection", ""),
    ("scope_all", "Select Everywhere", ""),
    ("scope_part", "This Part Only", ""),
    ("scope_body", "This Body Only", ""),
    ("filter_reset", "Reset Selection Filters", ""),
    ("search", "Search...", ""),
    ("selection_sets", "Selection Sets...", ""),
    ("group", "Group...", ""),
    ("template_save", "Save as Template...", ""),
    ("template_insert", "Insert Template...", ""),
    ("template_save_title", "Save as Template", ""),
    ("template_insert_title", "Insert Template", ""),
    ("template_renew", "Take Over Newer Template...", ""),
    ("template_renew_title", "Take Over Newer Template", ""),
    ("template_block", "Block...", ""),
    ("template_block_title", "Block", ""),
    ("prompt_template_renew", "Choose a place, answer what both sides changed, then press OK", ""),
    ("prompt_template_block", "Change the values, or select another element for a row of Stands on", ""),
    ("f_tpl_find", "Find", ""),
    ("f_tpl_words", "Search words", ""),
    ("tpl_up_to_date", "Up to date", ""),
    ("tpl_newer", "There is a newer version", ""),
    ("tpl_newer_values", "There is a newer version: only usual values differ", ""),
    ("tpl_differs", "The template differs, with no higher version: two people changed it", ""),
    ("tpl_missing", "The template is not at hand", ""),
    ("f_ren_places", "Places in this part", ""),
    ("f_ren_all", "All places of this template", ""),
    ("f_ren_inputs", "New in the template", ""),
    ("f_ren_element", "Element", ""),
    ("f_ren_asked", "Changed on both sides", ""),
    ("f_ren_volume", "Change of volume", ""),
    ("f_ren_fails", "Stay as they are", ""),
    ("f_ren_state", "Note", ""),
    ("ren_col_standing", "Template", ""),
    ("ren_col_feature", "Feature", ""),
    ("ren_col_setting", "Setting", ""),
    ("ren_col_mine", "Here", ""),
    ("ren_col_new", "Template", ""),
    ("ren_col_take", "Take", ""),
    ("ren_settings", "Other settings", ""),
    ("ren_mine", "as changed here", ""),
    ("ren_new", "as in the template", ""),
    ("ren_gone", "No longer in the template", ""),
    ("ren_keep", "in use elsewhere", ""),
    ("ren_delete", "deleted", ""),
    ("ren_side_mine", "here", ""),
    ("ren_side_new", "template", ""),
    ("err_renew_none", "This part has no inserted template that remembers where it came from", ""),
    ("err_renew_missing", "The template is not at hand: open the part it is in, or put its file in the folder of own parts", ""),
    ("err_renew_up_to_date", "Nothing to take over: this place is up to date", ""),
    ("err_template_new_input", "The newer template needs an element more", ""),
    ("f_blk_closed", "One row in the tree", ""),
    ("f_blk_values", "Values", ""),
    ("f_blk_inputs", "Stands on", ""),
    ("f_blk_element", "Element", ""),
    ("f_blk_fails", "Cannot be made", ""),
    ("f_blk_state", "Note", ""),
    ("err_block_none", "Select a group, or features of one group", ""),
    ("err_block_below", "This element is made later in the tree than the block", ""),
    ("f_tpl_name", "Name", ""),
    ("f_tpl_comment", "Comment", ""),
    ("f_tpl_features", "Features", ""),
    ("f_tpl_inputs", "Stands on", ""),
    ("f_tpl_values", "Values", ""),
    ("f_tpl_save_file", "Save to File...", ""),
    ("f_tpl_list", "Template", ""),
    ("f_tpl_open_file", "From File...", ""),
    ("f_tpl_places", "Stands on", ""),
    ("f_tpl_element", "Element", ""),
    ("f_tpl_all_points", "At all points of its sketch", ""),
    ("f_tpl_points", "Points", ""),
    ("f_tpl_points_once", "Later points", ""),
    ("tpl_points_once", "Points drawn later get none: insert again there", ""),
    ("tpl_point_beside", "the point lies beside the picked face", ""),
    ("f_tpl_again", "Insert again after OK", ""),
    ("f_tpl_fails", "Cannot be made there, or beside the face", ""),
    ("f_tpl_state", "Note", ""),
    ("tpl_col_name", "Name", ""),
    ("tpl_col_value", "Value", ""),
    ("tpl_col_asked", "Ask", ""),
    ("tpl_yes", "yes", ""),
    ("tpl_no", "no", ""),
    ("prompt_template_save", "Select the features of the template", ""),
    ("prompt_template_save_ok", "Give the elements and values names, then press OK", ""),
    ("prompt_template_file", "Open a file with a template", ""),
    ("prompt_template_pick", "Select the element the template is to stand on", ""),
    ("prompt_template_ok", "Change the values if needed, then press OK", ""),
    ("err_template_empty", "Select features that can be copied: sketches, reference elements, solid features or bodies", ""),
    ("err_template_none", "There is no template here: save one from its features, or open its file", ""),
    ("err_template_input", "Select an element for every input", ""),
    ("err_template_misfit", "This element does not fit: the template needs another kind there", ""),
    ("err_template_value", "This value cannot be given", ""),
    ("err_template_file", "The file holds no template", ""),
    ("ungroup", "Ungroup", ""),
    ("isolate", "Isolate in View", ""),
    ("hide_others", "Hide Others", ""),
    ("show_all", "Show All", ""),
    ("swap_hidden", "Swap Hidden and Shown", ""),
    ("show_by_kind", "Show by Kind...", ""),
    ("menu_select", "Select", ""),
    ("menu_visibility", "Visibility", ""),
    ("select_other_title", "Under the cursor", ""),
    ("select_other_none", "Nothing is under the cursor", ""),
    ("note_no_neighbours", "{}: nothing more to add", ""),
    ("note_search_set", "Kept as {}", ""),
    ("select_neighbours", "Add Neighbours", ""),
    ("group_title", "Group", ""),
    ("f_group_name", "Name", ""),
    ("f_group_members", "Features", ""),
    ("f_group_state", "Note", ""),
    ("prompt_group", "Select the features of the group", ""),
    (
        "prompt_group_ok",
        "Select or take out features, then press OK",
        "",
    ),
    ("err_group_empty", "Select the features of the group", ""),
    (
        "err_group_kind",
        "Bodies, sets and origin planes cannot be put in a group",
        "",
    ),
    (
        "err_group_places",
        "The features of a group must be of one body or set",
        "",
    ),
    ("err_organise_name", "Give a name", ""),
    ("err_organise_taken", "Another one has this name", ""),
    ("selection_sets_title", "Selection Sets", ""),
    ("prompt_selection_sets", "Select the objects of the set", ""),
    ("f_sets_list", "Sets", ""),
    ("f_sets_new", "New Set", ""),
    ("f_sets_name", "Name", ""),
    ("f_sets_objects", "Objects", ""),
    ("f_sets_select", "Select", ""),
    ("f_sets_delete", "Delete Set", ""),
    ("show_by_kind_title", "Show by Kind", ""),
    ("prompt_show_by_kind", "Choose the kinds to show", ""),
    ("f_kind_bodies", "Bodies", ""),
    ("f_kind_surfaces", "Curves and surfaces", ""),
    ("f_kind_sketches", "Sketches", ""),
    ("f_kind_points", "Points", ""),
    ("f_kind_lines", "Lines", ""),
    ("f_kind_planes", "Planes", ""),
    ("f_kind_axes", "Axis systems", ""),
    ("search_title", "Search", ""),
    ("prompt_search", "Write a name or a condition", ""),
    ("f_search_text", "Find", ""),
    ("f_search_note", "Found", ""),
    ("f_search_found", "Objects", ""),
    ("f_search_do", "With the result", ""),
    ("f_search_kind", "Kind", ""),
    ("f_search_colour", "Colour", ""),
    ("f_search_seen", "Shown", ""),
    ("f_search_value", "Value", ""),
    ("f_search_join", "Must hold", ""),
    ("f_search_saved", "Saved searches", ""),
    ("f_search_name", "Save as", ""),
    ("f_search_save", "Save Search", ""),
    ("f_search_forget", "Delete Search", ""),
    ("search_row", "{}", ""),
    ("search_count", "{} objects", ""),
    ("search_count_one", "{} object", ""),
    ("search_all", "All of them", ""),
    ("search_one", "One of them", ""),
    ("search_any_kind", "Any", ""),
    ("search_any_colour", "Any", ""),
    ("search_any_seen", "Shown or hidden", ""),
    ("search_shown", "Shown", ""),
    ("search_hidden", "Hidden", ""),
    ("search_kind_body", "Body", ""),
    ("search_kind_set", "Geometrical set", ""),
    ("search_kind_sketch", "Sketch", ""),
    ("search_kind_plane", "Plane", ""),
    ("search_kind_point", "Point", ""),
    ("search_kind_line", "Line", ""),
    ("search_kind_surface", "Surface", ""),
    ("search_kind_solid", "Solid feature", ""),
    ("search_do_select", "Select", ""),
    ("search_do_add", "Add to the selection", ""),
    ("search_do_show", "Show", ""),
    ("search_do_hide", "Hide", ""),
    ("search_do_set", "Keep as a selection set", ""),
    ("err_search_nothing", "Nothing is found", ""),
    ("err_search_quote", "A quotation mark is not closed", ""),
    ("err_search_bracket", "A bracket is missing or too many", ""),
    ("err_search_deep", "Too many brackets in one another", ""),
    ("err_search_word", "A name or a condition is missing", ""),
    (
        "err_search_order",
        "Only a value can be smaller or larger",
        "",
    ),
    ("err_search_value", "A value is missing after the sign", ""),
    (
        "err_search_product_set",
        "A product keeps no selection sets",
        "",
    ),
];
