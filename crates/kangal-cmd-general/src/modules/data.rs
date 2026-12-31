// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `data`: the Data menu, the local folder vault (docs/design/vault.md):
//! New and Open Vault, Save to Vault, Check Out and In, the lifecycle,
//! Where Used, Impact, History and Compare, Search, Baselines, Change
//! Requests and Verify; the DATA toolbar.

use crate::commands::compare_shapes::CompareShapes;
use crate::commands::vault::{Kind, VaultDialog};
use crate::commands::vault_stages::{Stage, StageDialog};
use crate::registry::{Cmd, Group, Menu, Place, Registrar};

pub fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("vault_new")
            .create(|_| Box::new(VaultDialog::new(Kind::New)))
            .order(1300),
    );
    r.command(
        Cmd::new("vault_open")
            .create(|_| Box::new(VaultDialog::new(Kind::Open)))
            .order(1301),
    );
    r.command(
        Cmd::new("vault_save")
            .create(|_| Box::new(VaultDialog::new(Kind::Save)))
            .order(1302),
    );
    r.command(
        Cmd::new("vault_open_item")
            .create(|_| Box::new(VaultDialog::new(Kind::OpenItem)))
            .order(1303),
    );
    r.command(
        Cmd::new("vault_check_out")
            .create(|_| Box::new(VaultDialog::new(Kind::CheckOut)))
            .order(1304),
    );
    r.command(
        Cmd::new("vault_check_in")
            .create(|_| Box::new(VaultDialog::new(Kind::CheckIn)))
            .order(1305),
    );
    r.command(
        Cmd::new("vault_undo_check_out")
            .create(|_| Box::new(VaultDialog::new(Kind::Undo)))
            .order(1306),
    );
    r.command(
        Cmd::new("vault_promote")
            .create(|_| Box::new(VaultDialog::new(Kind::Promote)))
            .order(1307),
    );
    r.command(
        Cmd::new("vault_demote")
            .create(|_| Box::new(VaultDialog::new(Kind::Demote)))
            .order(1308),
    );
    r.command(
        Cmd::new("vault_revise")
            .create(|_| Box::new(VaultDialog::new(Kind::Revise)))
            .order(1309),
    );
    r.command(
        Cmd::new("vault_where_used")
            .create(|_| Box::new(VaultDialog::new(Kind::WhereUsed)))
            .order(1310),
    );
    r.command(
        Cmd::new("vault_impact")
            .create(|_| Box::new(VaultDialog::new(Kind::Impact)))
            .order(1311),
    );
    r.command(
        Cmd::new("vault_history")
            .create(|_| Box::new(VaultDialog::new(Kind::History)))
            .order(1312),
    );
    r.command(
        Cmd::new("vault_compare")
            .create(|_| Box::new(VaultDialog::new(Kind::Compare)))
            .order(1313),
    );
    r.command(
        Cmd::new("vault_search")
            .create(|_| Box::new(StageDialog::new(Stage::Search)))
            .order(1314),
    );
    r.command(
        Cmd::new("vault_baselines")
            .create(|_| Box::new(StageDialog::new(Stage::Baselines)))
            .order(1315),
    );
    r.command(
        Cmd::new("vault_changes")
            .create(|_| Box::new(StageDialog::new(Stage::Changes)))
            .order(1316),
    );
    r.command(
        Cmd::new("vault_verify")
            .create(|_| Box::new(StageDialog::new(Stage::Verify)))
            .order(1317),
    );
    r.command(
        Cmd::new("compare_shapes")
            .create(|_| Box::new(CompareShapes::default()))
            .order(1318),
    );
    // Beside the selection toolbars in every workbench, drawn only while a
    // vault is open (`Session::dock_toolbars`).
    r.group(Group {
        name: crate::vault_bridge::TOOLBAR,
        place: Place::Selection,
        order: 30,
        large: &[],
        small: &[],
    });
    let bar = [
        "vault_search",
        "vault_check_out",
        "vault_check_in",
        "vault_promote",
        "vault_where_used",
        "vault_history",
    ];
    for (order, id) in (10..).step_by(10).zip(bar) {
        r.item(crate::vault_bridge::TOOLBAR, order, id);
    }
    r.menu(Menu::Data, 10, "vault_new");
    r.menu(Menu::Data, 20, "vault_open");
    r.menu(Menu::Data, 30, "vault_save");
    r.menu(Menu::Data, 40, "vault_open_item");
    r.menu(Menu::Data, 50, "vault_check_out");
    r.menu(Menu::Data, 60, "vault_check_in");
    r.menu(Menu::Data, 70, "vault_undo_check_out");
    r.menu(Menu::Data, 80, "vault_promote");
    r.menu(Menu::Data, 90, "vault_demote");
    r.menu(Menu::Data, 100, "vault_revise");
    r.menu(Menu::Data, 110, "vault_where_used");
    r.menu(Menu::Data, 120, "vault_impact");
    r.menu(Menu::Data, 130, "vault_history");
    r.menu(Menu::Data, 140, "vault_compare");
    r.menu(Menu::Data, 145, "compare_shapes");
    r.menu(Menu::Data, 35, "vault_search");
    r.menu(Menu::Data, 150, "vault_baselines");
    r.menu(Menu::Data, 160, "vault_changes");
    r.menu(Menu::Data, 170, "vault_verify");
    r.help(crate::help::data::ENTRIES);
    r.strings(TEXT);
    r.strings(STAGE_TEXT);
    r.strings(COMPARE_TEXT);
}

/// Two shapes over each other (docs/design/shape-compare.md).
const COMPARE_TEXT: &[(&str, &str, &str)] = &[
    ("compare_shapes", "Compare Open Documents...", ""),
    ("compare_shapes_title", "Compare Open Documents", ""),
    (
        "prompt_compare_shapes",
        "Choose two open documents of the same kind and click Compare",
        "",
    ),
    ("f_shc_older", "Older", ""),
    ("f_shc_newer", "Newer", ""),
    ("f_shc_compare", "Compare", ""),
    ("f_shc_state", "Result", ""),
    ("f_shc_view", "Show", ""),
    ("f_shc_blend", "From older to newer", ""),
    ("f_shc_through", "See through what is the same", ""),
    ("f_shc_colours", "Colours", ""),
    ("f_shc_bodies", "Bodies", ""),
    ("f_shc_notes", "Notes", ""),
    ("shc_view_both", "Both over each other", ""),
    ("shc_view_older", "The older one", ""),
    ("shc_view_newer", "The newer one", ""),
    ("shc_view_differences", "Differences only", ""),
    (
        "shc_colours",
        "Orange: only older. Blue: only newer. Grey: the same. Purple: moved.",
        "",
    ),
    (
        "shc_count",
        "{n} of {all} bodies differ, {old} to {new}.",
        "",
    ),
    ("shc_nothing", "{old} and {new} have the same shape.", ""),
    ("shc_hidden", "{n} hidden in both are left out.", ""),
    (
        "shc_unseen",
        "Bring a part or a product to the front to see them.",
        "",
    ),
    ("f_shd_sheets", "Sheets (* differs)", ""),
    ("f_shd_laid", "Lay moved views on each other", ""),
    ("f_shd_colours", "Colours", ""),
    ("f_shd_changes", "Changes", ""),
    ("f_shd_pdf", "Save as PDF...", ""),
    (
        "shd_colours",
        "Orange: only older. Blue: only newer. Grey: the same. Purple: drawn with another line.",
        "",
    ),
    (
        "shd_count",
        "{n} of {all} sheets differ, {old} to {new}.",
        "",
    ),
    ("shd_nothing", "{old} and {new} are drawn the same.", ""),
    (
        "shd_unseen",
        "Bring a drawing to the front to see them, or save the PDF.",
        "",
    ),
    ("shd_only_old", "The newer one does not have this sheet", ""),
    ("shd_only_new", "The older one does not have this sheet", ""),
    ("shd_moved", "{} moved by {} mm", ""),
    ("shd_old", "{} only in the older", ""),
    ("shd_new", "{} only in the newer", ""),
    ("shd_pen", "{} drawn with another line", ""),
    ("shc_open_title", "{name} (open)", ""),
    ("shc_all", "All bodies", ""),
    ("shc_body", "Body", ""),
    ("shc_what", "Change", ""),
    ("shc_faces", "Faces changed", ""),
    ("shc_removed", "Removed", ""),
    ("shc_material_added", "Added", ""),
    ("shc_shift", "Moved by", ""),
    ("shc_same", "Same", ""),
    ("shc_changed", "Changed", ""),
    ("shc_moved", "Moved", ""),
    ("shc_moved_changed", "Moved and changed", ""),
    ("shc_added", "Added", ""),
    ("shc_missing", "Missing", ""),
    ("shc_no_solid", "faces only: not two solids", ""),
    (
        "shc_refused",
        "faces only: the volumes could not be parted",
        "",
    ),
    ("shc_slow", "faces only: it took too long", ""),
    ("shc_not_found", "{name} was not found and is left out", ""),
    ("shc_not_updated", "{name} is not up to date", ""),
    ("err_shc_closed", "The document is no longer open", ""),
    (
        "err_shc_kinds",
        "Two documents of different kinds cannot be compared",
        "",
    ),
    (
        "err_shc_kind",
        "Only parts, products and drawings can be compared",
        "",
    ),
    (
        "err_shc_unfolded",
        "A sheet metal part is shown flat: fold it first",
        "",
    ),
    ("progress_compare", "Comparing {feature}{place}", ""),
];

const STAGE_TEXT: &[(&str, &str, &str)] = &[
    ("tb_data", "DATA", ""),
    ("vault_search", "Search Vault...", ""),
    ("vault_search_title", "Search Vault", ""),
    (
        "prompt_vault_search",
        "Find items by words, state, author and date",
        "",
    ),
    ("vault_baselines", "Baselines...", ""),
    ("vault_baselines_title", "Baselines", ""),
    (
        "prompt_vault_baselines",
        "Record a product with every part as it is now, or open one recorded",
        "",
    ),
    ("vault_changes", "Change Requests...", ""),
    ("vault_changes_title", "Change Requests", ""),
    (
        "prompt_vault_changes",
        "Ask for a change of items, decide on it and release it as one",
        "",
    ),
    ("vault_verify", "Verify Vault", ""),
    ("vault_verify_title", "Verify Vault", ""),
    (
        "prompt_vault_verify",
        "Every document in the vault is read and compared with its record",
        "",
    ),
    ("vault_any_state", "Any state", ""),
    ("f_vs_words", "Words", ""),
    ("f_vs_state", "State", ""),
    ("f_vs_author", "Author", ""),
    ("f_vs_from", "From (year-month-day)", ""),
    ("f_vs_to", "Up to (year-month-day)", ""),
    ("f_vs_found", "Items found", ""),
    ("f_vs_open", "Open read-only", ""),
    ("f_vs_check_out", "Check out", ""),
    ("f_vs_baselines", "Baselines", ""),
    ("f_vs_contents", "Holds", ""),
    ("f_vs_item", "Item", ""),
    ("f_vs_name", "New name", ""),
    ("f_vs_changes", "Change requests", ""),
    ("f_vs_steps", "What happened", ""),
    ("f_vs_move", "Move on", ""),
    ("f_vs_reject", "Reject", ""),
    ("f_vs_add", "Add the item", ""),
    ("f_vs_affected", "Items to change", ""),
    ("f_vs_faults", "Result", ""),
    ("err_vault_no_item", "Pick an item of the vault", ""),
    ("change_draft", "Draft", ""),
    ("change_submitted", "Submitted", ""),
    ("change_approved", "Approved", ""),
    ("change_rejected", "Rejected", ""),
    ("change_implemented", "Implemented", ""),
    ("change_closed", "Closed", ""),
    (
        "vault_is_sound",
        "All {} iterations are there and unchanged",
        "",
    ),
    ("vault_fault_item", "Item file that cannot be read", ""),
    ("vault_fault_missing", "Document missing", ""),
    ("vault_fault_damaged", "Document damaged", ""),
    (
        "vault_fault_paper",
        "Paper missing, damaged or not of this revision",
        "",
    ),
    ("vault_paper_stopped", "stopped", ""),
    ("vault_paper_not_made", "its paper could not be made", ""),
    ("vault_fault_lock", "Lock of an unknown item", ""),
    (
        "vault_newer_revision",
        "A newer revision of this document is in the vault: {}",
        "",
    ),
];

/// `(key, English, Turkish)`; an empty Turkish text falls back to English.
const TEXT: &[(&str, &str, &str)] = &[
    ("menu_data", "Data", ""),
    ("vault_new", "New Vault...", ""),
    ("vault_new_title", "New Vault", ""),
    (
        "prompt_vault_new",
        "Make a vault in a folder that keeps every revision of your documents",
        "",
    ),
    ("vault_open", "Open Vault...", ""),
    ("vault_open_title", "Open Vault", ""),
    ("prompt_vault_open", "Open the vault in a folder", ""),
    ("vault_save", "Save to Vault...", ""),
    ("vault_save_title", "Save to Vault", ""),
    (
        "prompt_vault_save",
        "Put the open documents into the vault as new items",
        "",
    ),
    ("vault_open_item", "Open from Vault...", ""),
    ("vault_open_item_title", "Open from Vault", ""),
    (
        "prompt_vault_open_item",
        "Open an item from the vault by a revision rule, read-only",
        "",
    ),
    ("vault_check_out", "Check Out...", ""),
    ("vault_check_out_title", "Check Out", ""),
    (
        "prompt_vault_check_out",
        "Lock an item and take a working copy to change",
        "",
    ),
    ("vault_check_in", "Check In...", ""),
    ("vault_check_in_title", "Check In", ""),
    (
        "prompt_vault_check_in",
        "Put your changes into the vault as a new iteration",
        "",
    ),
    ("vault_undo_check_out", "Undo Check Out...", ""),
    ("vault_undo_check_out_title", "Undo Check Out", ""),
    (
        "prompt_vault_undo_check_out",
        "Give up the check out: the working copy goes back to the vault's",
        "",
    ),
    ("vault_promote", "Promote...", ""),
    ("vault_promote_title", "Promote", ""),
    (
        "prompt_vault_promote",
        "Move the newest revision up: In Work, Frozen, Released, Obsolete",
        "",
    ),
    ("vault_demote", "Demote...", ""),
    ("vault_demote_title", "Demote", ""),
    (
        "prompt_vault_demote",
        "Take a Frozen revision back to In Work",
        "",
    ),
    ("vault_revise", "Revise...", ""),
    ("vault_revise_title", "Revise", ""),
    (
        "prompt_vault_revise",
        "Make the next revision of a Released item and check it out",
        "",
    ),
    ("vault_where_used", "Where Used...", ""),
    ("vault_where_used_title", "Where Used", ""),
    (
        "prompt_vault_where_used",
        "The revisions of other items that use this item",
        "",
    ),
    ("vault_impact", "Impact...", ""),
    ("vault_impact_title", "Impact", ""),
    (
        "prompt_vault_impact",
        "Everything that uses this item, up to the top",
        "",
    ),
    ("vault_history", "History...", ""),
    ("vault_history_title", "History", ""),
    (
        "prompt_vault_history",
        "The iterations of an item; open or promote one",
        "",
    ),
    ("vault_compare", "Compare...", ""),
    ("vault_compare_title", "Compare", ""),
    (
        "prompt_vault_compare",
        "What changed between two iterations",
        "",
    ),
    ("f_vd_directory", "Vault folder", ""),
    ("f_vd_items", "Items in the vault", ""),
    ("f_vd_docs", "Documents", ""),
    ("f_vd_comment", "Comment", ""),
    ("f_vd_folder", "Work folder", ""),
    ("f_vd_rule", "Open as", ""),
    ("f_vd_repin", "Pin the links to the newest revisions", ""),
    ("f_vd_with_links", "Promote the linked documents too", ""),
    ("f_vd_agents", "Agents may release and make obsolete", ""),
    (
        "f_vd_blockers",
        "Linked documents that are not Released",
        "",
    ),
    ("f_vd_used", "Used by", ""),
    ("f_vd_impact", "Impact", ""),
    ("f_vd_history", "Iterations", ""),
    ("f_vd_open_iteration", "Open read-only", ""),
    ("f_vd_promote_iteration", "Promote iteration", ""),
    ("f_vd_paper", "Released paper...", ""),
    ("f_vd_from", "Compare this iteration", ""),
    ("f_vd_to", "With", ""),
    ("f_vd_compare", "Compare", ""),
    ("f_vd_changes", "Differences", ""),
    (
        "err_no_vault",
        "Open a vault first: Data > Open Vault or New Vault",
        "",
    ),
    ("err_vault_directory", "Type the vault folder", ""),
    ("vault_state_in_work", "In Work", ""),
    ("vault_state_frozen", "Frozen", ""),
    ("vault_state_released", "Released", ""),
    ("vault_state_obsolete", "Obsolete", ""),
    ("vault_not_in_vault", "not in the vault", ""),
    ("vault_open_document", "The open document", ""),
    ("rule_as_saved", "As saved", ""),
    ("rule_latest", "Latest", ""),
    ("rule_latest_released", "Latest released", ""),
    ("diff_added", "Added", ""),
    ("diff_removed", "Removed", ""),
    ("diff_renamed", "Renamed", ""),
    ("diff_changed", "Changed", ""),
    ("diff_moved", "Moved", ""),
    ("diff_reordered", "Reordered", ""),
    ("diff_repinned", "Repinned", ""),
    (
        "read_only_vault_checked_in",
        "In the vault and not checked out: use Data > Check Out to change it",
        "",
    ),
    (
        "read_only_vault_frozen",
        "Frozen in the vault: demote it to change it",
        "",
    ),
    (
        "read_only_vault_released",
        "Released in the vault: revise it to change it",
        "",
    ),
    ("read_only_vault_obsolete", "Obsolete in the vault", ""),
    ("read_only_vault_other", "Checked out by someone else", ""),
];
