// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: the Data menu, the local folder vault (docs/design/vault.md).

use super::{en, t, Dev, ToolHelp, NONE};

const FILES: &[&str] = &[
    "crates/kangal-cmd-general/src/commands/vault.rs",
    "crates/kangal-cmd-general/src/commands/vault_stages.rs",
    "crates/kangal-core/src/workspace_vault.rs",
    "crates/kangal-core/src/workspace_vault_stages.rs",
    "crates/kangal-core/src/vault_bridge.rs",
    "crates/kangal-core/src/workspace_vault_compare.rs",
    "crates/kangal-vault/src/vault.rs",
];

const NOTES: &[&str] = &["docs/design/vault.md"];

macro_rules! help {
    ($id:literal, $summary:literal, $when:literal, [$($step:literal),+], $creates:literal, $tips:literal, $test:literal) => {
        ToolHelp {
            id: $id,
            summary: t($summary, $summary),
            when: t($when, $when),
            steps: &[$(t($step, $step)),+],
            inputs: &[],
            creates: t($creates, $creates),
            shortcuts: NONE,
            tips: t($tips, $tips),
            dev: Dev {
                code: concat!(
                    "Workspace::run(\"", $id, "\") -> Workspace::feed_vault; VaultDialog::ok -> \
                     VOrder -> Workspace::apply_vault -> kangal_vault::Vault"
                ),
                files: FILES,
                events: "run; set_field / set_field_text / select_row / press; ok (the workspace carries out the orders at the next take_file_request)",
                data: "Cx::vault (Bridge, VOrder); the vault folder (kangal-vault: items, objects, locks, log)",
                kernel: "",
                tests: &[concat!("crates/kangal-commands/tests/general/", $test)],
                notes: NOTES,
            },
        }
    };
}

pub const ENTRIES: &[ToolHelp] = &[
    help!(
        "vault_new",
        "Makes a vault in a folder: the place that keeps every revision of your documents.",
        "Once, before you save documents into a vault.",
        ["Data > New Vault...", "Type the folder; it is made if it does not exist. A folder that already holds a vault is refused (use Open Vault).", "Click OK."],
        "A vault folder (vault.json, items, objects, locks, log) and an open vault.",
        "There is no sign-in: the vault records the user name from Options. A shared network folder works for a few people; locks are files.",
        "session_vault_tests.rs::vault_commands_need_a_vault_and_new_vault_makes_and_reopens_one"
    ),
    help!(
        "vault_open",
        "Opens the vault in a folder.",
        "At the start of a session, or to work in another vault.",
        ["Data > Open Vault...", "Type the vault folder, then click OK."],
        "An open vault; the other Data commands wake up.",
        "One vault is open at a time. Documents already open stay open.",
        "session_vault_tests.rs::vault_commands_need_a_vault_and_new_vault_makes_and_reopens_one"
    ),
    help!(
        "vault_save",
        "Puts the open documents into the vault as new items at revision A.1, In Work, checked in.",
        "To start keeping a part, product or drawing under version control.",
        ["Data > Save to Vault...", "The list shows the active document and the open documents it links to that are not in the vault yet. Type a comment and the work folder.", "Click OK: parts are saved before the product that uses them, and each links to the iteration it was saved against."],
        "New items, one iteration each; working copies in the work folder; the documents become read-only until checked out.",
        "A document already in the vault is skipped; documents a product links to that are not open are listed as not pinned.",
        "session_vault_tests.rs::save_to_vault_takes_a_product_and_its_parts_along_children_first"
    ),
    help!(
        "vault_open_item",
        "Opens an item from the vault by a revision rule, read-only.",
        "To look at a released revision, the latest work, or exactly what a product was saved with.",
        ["Data > Open from Vault...", "Pick the item and the rule: As saved, Latest or Latest released.", "Click OK: a read-only copy opens in the work folder, with the parts a product links to."],
        "Read-only working copies; nothing in the vault changes.",
        "Use Check Out to change an item. A document opened this way names its revision in the status bar.",
        "session_vault_tests.rs::open_from_vault_by_rule_opens_read_only_copies"
    ),
    help!(
        "vault_check_out",
        "Takes an item to work on: locks it and writes a working copy.",
        "Before changing a part, product or drawing that is in the vault.",
        ["Data > Check Out...", "Pick the item (the active document's item is chosen) and the work folder.", "Click OK: the item is locked for you, the working copy opens and can be edited and saved."],
        "A lock file, a working copy in the work folder.",
        "Refused when someone else has it, or when its revision is Frozen, Released or Obsolete (Revise a Released one). Save writes only the working file.",
        "session_vault_tests.rs::check_out_check_in_and_undo_follow_the_lock"
    ),
    help!(
        "vault_check_in",
        "Puts your changes into the vault as a new iteration and releases the lock.",
        "When a piece of work is worth keeping or others should see it.",
        ["Data > Check In...", "The list shows your checked-out documents (the product and its parts). Type a comment.", "Tick Pin the links to the newest revisions to replace older pins, then click OK."],
        "A new iteration per changed document (A.1, A.2, ...); none for an unchanged one; the lock goes.",
        "Links to documents that are not in the vault are not pinned and are named in the status bar.",
        "session_vault_tests.rs::check_out_check_in_and_undo_follow_the_lock"
    ),
    help!(
        "vault_undo_check_out",
        "Gives up a check out: the lock goes and the working copy is replaced by what the vault holds.",
        "When you changed your mind about a piece of work.",
        ["Data > Undo Check Out...", "The list shows your checked-out documents.", "Click OK."],
        "The lock is removed and the working copy is the vault's iteration again.",
        "Your changes since the check out are lost.",
        "session_vault_tests.rs::check_out_check_in_and_undo_follow_the_lock"
    ),
    help!(
        "vault_promote",
        "Moves the newest revision of an item up the lifecycle: In Work, Frozen, Released, Obsolete.",
        "When a revision is ready to be frozen, released or retired.",
        ["Data > Promote...", "Pick the item. For a Release the list shows linked documents that are not Released; tick Promote the linked documents too to release them first.", "Click OK."],
        "The revision state; Frozen and Released documents open read-only. A drawing that is released gets its paper: a PDF with the revision, Released, the day and who released it, kept in the vault and never written again.",
        "A drawing is released only when it is up to date with the parts it pins and no dimension has lost what it measures. Releasing a part names the drawings that still show its earlier revision. Release and Obsolete need a person unless Agents may release is ticked. Checked-out items cannot be frozen.",
        "session_vault_tests.rs::lifecycle_promote_demote_revise_through_the_dialogs"
    ),
    help!(
        "vault_demote",
        "Takes a Frozen revision back to In Work.",
        "When something turns out to need a change before the release.",
        ["Data > Demote...", "Pick the item and click OK."],
        "The revision state.",
        "Only Frozen goes back. A Released revision is changed with Revise.",
        "session_vault_tests.rs::lifecycle_promote_demote_revise_through_the_dialogs"
    ),
    help!(
        "vault_revise",
        "Makes the next revision of a Released item (B.1) and checks it out.",
        "To change something that was released.",
        ["Data > Revise...", "Pick the Released item and the work folder.", "Click OK: revision B.1 starts In Work and is checked out to you."],
        "A new revision with one iteration, a lock, a working copy.",
        "The released revision stays as it was; revision letters skip I, O, Q, S, X and Z.",
        "session_vault_tests.rs::lifecycle_promote_demote_revise_through_the_dialogs"
    ),
    help!(
        "vault_where_used",
        "Lists the revisions of other items whose links name this item.",
        "Before changing or retiring something, to see who uses it.",
        ["Data > Where Used...", "Pick the item: the list shows each parent revision, its state and the iteration it uses."],
        "Nothing changes.",
        "Only items in the vault are searched; a link counts through the iteration it pins.",
        "session_vault_tests.rs::where_used_impact_history_and_compare_dialogs_show_the_vault"
    ),
    help!(
        "vault_impact",
        "Lists where an item is used all the way to the top, with the states.",
        "To see everything a change would touch.",
        ["Data > Impact...", "Pick the item: the list shows its users, their users and so on, nearest first."],
        "Nothing changes.",
        "A document that is used by itself at several levels is listed once.",
        "session_vault_tests.rs::where_used_impact_history_and_compare_dialogs_show_the_vault"
    ),
    help!(
        "vault_history",
        "Lists the iterations of an item with author, date, comment and state; opens or promotes an old one.",
        "To see how an item came to be, or to go back to an earlier state.",
        ["Data > History...", "Pick the item. Pick an iteration: Open read-only shows it, Promote iteration copies it as the newest one.", "Released paper saves the PDF that was made when a drawing was released."],
        "Open read-only: a working copy. Promote iteration: a new iteration (history is never rewritten).",
        "Promote iteration works on the newest revision while it is In Work and not checked out.",
        "session_vault_tests.rs::where_used_impact_history_and_compare_dialogs_show_the_vault"
    ),
    help!(
        "vault_compare",
        "Shows what changed between two iterations, or between an iteration and the open document: a list of the changes, and both shapes over each other.",
        "To review a change before checking it in, or to see what a revision changed.",
        ["Data > Compare...", "Pick the item, an iteration in the first list and one in the second (the first row is the open document).", "Click Compare: the list shows features added, removed, renamed, changed, moved or reordered; for a product components and re-pinned links.", "The view shows both shapes: orange is only in the older one, blue only in the newer, grey in both, purple was moved. Move the slider, or choose one of them, to go from one to the other. A row of Bodies shows one body by itself.", "For a drawing the sheets lie over each other instead: choose the sheet and read what changed in the list; Save as PDF keeps it."],
        "Nothing changes; the view shows your document again when the dialog closes.",
        "When the volumes of two bodies cannot be parted, the faces that changed are coloured and the row says why. Features and components are matched by their ids, so a renamed feature is a rename, not a removal and an addition.",
        "session_vault_tests.rs::where_used_impact_history_and_compare_dialogs_show_the_vault"
    ),
    help!(
        "vault_search",
        "Finds items of the vault by words, state, author and date.",
        "When the vault holds more than you can read through.",
        ["Data > Search Vault...", "Type words: every word must be found in the name, the part number, the kind or a property (nomenclature, description, your own). Narrow the list by state, author or the days of the newest iteration (2026-03 is the whole month).", "Pick an item, then click Open read-only or Check out."],
        "Nothing in the vault changes unless you check out.",
        "The properties are those of the newest iteration.",
        "session_vault_stage_tests.rs::search_finds_by_property_state_and_author"
    ),
    help!(
        "vault_baselines",
        "Records a product with every part at the iteration it uses, under a name, and opens such a record again.",
        "Before a delivery or a review: the assembly as it was then opens again whatever is revised later.",
        ["Data > Baselines...", "To make one, pick the item, type a name and a comment and click OK.", "To open one, pick it in the list (Holds shows its documents) and click Open read-only."],
        "A baseline that is never changed; opening one writes read-only copies into a folder of its own in the work folder.",
        "A linked document that is not in the vault is named as missing. A document you have checked out is shown as you have it.",
        "session_vault_stage_tests.rs::a_baseline_opens_the_product_as_it_was"
    ),
    help!(
        "vault_changes",
        "Follows a change from the request to the release: what is wrong, which items, who decided, what was released.",
        "When released items must change together and somebody has to agree.",
        ["Data > Change Requests...", "To ask for a change, pick items and click Add the item, type a name and, as comment, what is wrong, then click OK.", "Later pick the request and click Move on: Draft, Submitted, Approved, Implemented, Closed; a submitted one can be rejected."],
        "A change request with every step, its date and its author. The step to Implemented releases the new revisions of all its items together.",
        "Revise each item and check it in before Implemented. Approving and rejecting need a person unless agents may release.",
        "session_vault_stage_tests.rs::a_change_request_is_decided_and_releases_its_items_together"
    ),
    help!(
        "vault_verify",
        "Reads every document in the vault and compares it with its record.",
        "After copying a vault, or when a disk or a network folder is in doubt.",
        ["Data > Verify Vault", "Read the result; click OK."],
        "Nothing changes.",
        "A missing or damaged document can be put back from a copy of the vault: its file name in the folder objects is its content hash.",
        "session_vault_stage_tests.rs::verify_names_a_damaged_document"
    ),
    ToolHelp {
        id: "compare_shapes",
        summary: en("Shows two open parts, products or drawings over each other and lists what differs."),
        when: en("To check a variant against its original, or a received file against yours, without a vault."),
        steps: &[
            en("Data > Compare Open Documents..."),
            en("Choose the older and the newer document; both parts, both products or both drawings."),
            en("Click Compare. Orange is only in the older one, blue only in the newer, grey in both, purple was moved."),
            en("Move the slider or change Show to go from one to the other; click a row of Bodies to see one body by itself."),
            en("Two drawings: choose the sheet; the list says what changed and where, dimensions as \"40 -> 45\". Views that only stand elsewhere can be laid on each other. Save as PDF keeps the overlay."),
        ],
        inputs: &[],
        creates: en("Nothing: neither document changes."),
        shortcuts: NONE,
        tips: en("Bodies are paired by their component and body, else by name; two parts of one body each are always paired."),
        dev: Dev {
            code: "Workspace::run(\"compare_shapes\") -> Workspace::feed_compare; CompareShapes::press -> Workspace::apply_compare -> kangal_model::shape_compare::compare; Command::scene -> Session::visible; two drawings: kangal_core::drawing_compare::compare; Command::sheet_instead -> Session::drawing_sheet",
            files: &[
                "crates/kangal-cmd-general/src/commands/compare_sheets.rs",
                "crates/kangal-core/src/drawing_compare.rs",
                "crates/kangal-drafting/src/sheet_compare/mod.rs",
                "crates/kangal-cmd-general/src/commands/compare_shapes.rs",
                "crates/kangal-cmd-general/src/commands/compare_view.rs",
                "crates/kangal-core/src/workspace_compare.rs",
                "crates/kangal-core/src/compare_bridge.rs",
                "crates/kangal-model/src/shape_compare/mod.rs",
            ],
            events: "run; select_row f_shc_older, f_shc_newer; press f_shc_compare; set_field f_shc_view, f_shc_blend (Slider 0 to 100), f_shc_through; select_row f_shc_bodies; drawings: select_row f_shd_sheets, f_shd_changes; set_field f_shd_laid; press f_shd_pdf; ok",
            data: "Cx::compare (Bridge: docs, order, result, sheets)",
            kernel: "boolean::subtract, boolean::intersect; Surface::distance, Curve::project_in",
            tests: &["crates/kangal-commands/tests/general/session_compare_tests.rs::two_open_parts_lie_over_each_other", "crates/kangal-commands/tests/drafting/session_drawing_compare_tests.rs::a_dimension_that_changed_is_one_row"],
            notes: &["docs/design/shape-compare.md", "docs/design/hand-over.md"],
        },
    },
];
