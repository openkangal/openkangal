// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the Data commands and the workspace tell each other
//! (docs/design/vault.md): like `file_management::Bridge`, the workspace
//! fills it before a dialog opens and carries out the orders the dialog left.

use crate::workspace::DocumentId;
use kangal_vault::{
    Baseline, Blocker, Change, ChangeOrder, Fault, ImpactRow, Query, Rule, State, Use,
};

/// Why an open document of a vault item refuses edits.
pub const RO_CHECKED_IN: &str = "read_only_vault_checked_in";
pub const RO_FROZEN: &str = "read_only_vault_frozen";
pub const RO_RELEASED: &str = "read_only_vault_released";
pub const RO_OBSOLETE: &str = "read_only_vault_obsolete";
pub const RO_OTHER: &str = "read_only_vault_other";

/// The toolbar of the Data commands, drawn while a vault is open.
pub const TOOLBAR: &str = "tb_data";

/// Is `reason` one of the vault's? Only those are lifted when the vault says
/// the document is editable (a read-only file stays read-only).
pub fn is_vault_reason(reason: &str) -> bool {
    reason.starts_with("read_only_vault")
}

/// The Data commands (ids start with `vault_`).
pub fn is_vault_command(id: &str) -> bool {
    id.starts_with("vault_")
}

/// The Data commands that need an open vault.
pub fn needs_vault(id: &str) -> bool {
    is_vault_command(id) && !matches!(id, "vault_new" | "vault_open")
}

/// One item of the vault, as a dialog lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct ItemRow {
    pub id: String,
    pub name: String,
    /// `part`, `product` or `drawing`.
    pub kind: &'static str,
    pub part_number: Option<String>,
    /// The newest iteration, `B.3`.
    pub label: String,
    pub state: State,
    /// Who has it checked out.
    pub lock: Option<String>,
    pub mine: bool,
}

/// Where an open document stands against the vault.
#[derive(Clone, Debug, PartialEq)]
pub struct DocStatus {
    pub id: String,
    /// The iteration the open document is (its envelope `revision`).
    pub label: String,
    /// The newest iteration of the item.
    pub latest: String,
    /// The state of the revision the document is.
    pub state: State,
    /// Who released a drawing and on which day, as its paper says.
    pub released: Option<(String, String)>,
    pub lock: Option<String>,
    pub mine: bool,
    /// Links that pin an older iteration than the newest now (name, pinned,
    /// newest): the "newer revision" markers.
    pub newer: Vec<(String, String, String)>,
    /// The ids of those links' documents, in the same order.
    pub newer_ids: Vec<String>,
    /// The revisions of a drawing up to the one it is, as rows of its list of
    /// changes; empty for other documents.
    pub changes: Vec<crate::sheet_lists::Change>,
}

impl DocStatus {
    /// `BRK-001 A.3 · In Work · checked out by you` (the tree's top row).
    pub fn line(&self, part_number: Option<&str>) -> String {
        let key = format!("vault_state_{}", self.state.key());
        let state = crate::i18n::tr(crate::i18n::Lang::En, &key);
        let mut out = String::new();
        if let Some(p) = part_number.filter(|p| !p.is_empty()) {
            out.push_str(p);
            out.push(' ');
        }
        out.push_str(&format!("{} \u{b7} {state}", self.label));
        match (&self.lock, self.mine) {
            (Some(_), true) => out.push_str(" \u{b7} checked out by you"),
            (Some(u), false) => out.push_str(&format!(" \u{b7} checked out by {u}")),
            _ => {}
        }
        out
    }
}

/// An open document, as the dialogs list it. Children come before the
/// documents that link to them.
#[derive(Clone, Debug, PartialEq)]
pub struct TreeRow {
    pub doc: DocumentId,
    pub name: String,
    pub kind: &'static str,
    pub modified: bool,
    /// `None`: the document is not in the vault.
    pub status: Option<DocStatus>,
}

/// One iteration of an item.
#[derive(Clone, Debug, PartialEq)]
pub struct HistoryRow {
    pub label: String,
    pub author: String,
    pub agent: Option<String>,
    pub date: String,
    pub comment: String,
    pub state: State,
}

/// What a dialog asked to know about one item (`VOrder::Inspect`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Inspect {
    pub id: String,
    pub name: String,
    pub label: String,
    pub state: Option<State>,
    pub lock: Option<String>,
    pub history: Vec<HistoryRow>,
    pub where_used: Vec<Use>,
    pub impact: Vec<ImpactRow>,
    /// What stops the next Release (the newest revision's pinned links).
    pub blockers: Vec<Blocker>,
}

/// What a Data dialog asks the workspace to do once it is confirmed.
#[derive(Clone, Debug, PartialEq)]
pub enum VOrder {
    /// Make (`create`) or open the vault in `directory`.
    Attach {
        directory: String,
        create: bool,
    },
    /// Save these open documents (children first) into the vault as new items.
    Save {
        docs: Vec<DocumentId>,
        comment: String,
        folder: String,
    },
    /// Open an item as it is, by a revision rule, read-only copies in `folder`.
    OpenItem {
        id: String,
        rule: Rule,
        folder: String,
    },
    /// Open one iteration read-only.
    OpenIteration {
        id: String,
        label: String,
        folder: String,
    },
    CheckOut {
        id: String,
        folder: String,
    },
    CheckIn {
        docs: Vec<DocumentId>,
        comment: String,
        /// Pin the links to the newest iterations (Replace by latest).
        repin: bool,
    },
    UndoCheckOut {
        docs: Vec<DocumentId>,
    },
    Promote {
        id: String,
        with_links: bool,
    },
    /// Hand out the paper made when a drawing was released: of revision
    /// `letter`, else of the newest that has one.
    Paper {
        id: String,
        letter: Option<String>,
    },
    Demote {
        id: String,
    },
    Revise {
        id: String,
        folder: String,
    },
    PromoteIteration {
        id: String,
        label: String,
    },
    /// Fill `Bridge::inspect` for an item.
    Inspect {
        id: String,
    },
    /// Fill `Bridge::diff`: iteration `from` of `id` against `to` (or the
    /// active document when `None`).
    Compare {
        id: String,
        from: String,
        to: Option<String>,
    },
    /// Fill `Bridge::found`.
    Search(Query),
    /// Record the newest iteration of `id` and all it pins as a baseline.
    Baseline {
        id: String,
        name: String,
        comment: String,
    },
    /// Open everything a baseline holds, read-only.
    OpenBaseline {
        name: String,
        folder: String,
    },
    /// A new change request about items.
    RequestChange {
        name: String,
        problem: String,
        ids: Vec<String>,
    },
    /// Move a change request one step on, or turn it down.
    MoveChange {
        name: String,
        reject: bool,
        comment: String,
    },
    /// Fill `Bridge::verified`.
    Verify,
    /// The vault setting (a person only).
    AgentsMayRelease(bool),
}

#[derive(Clone, Debug, Default)]
pub struct Bridge {
    /// A vault is open.
    pub open: bool,
    pub name: String,
    /// Who acts, as the vault records it.
    pub user: String,
    pub agents_may_release: bool,
    pub items: Vec<ItemRow>,
    /// The active document and what it links to, open.
    pub tree: Vec<TreeRow>,
    pub active: Option<DocumentId>,
    /// Where working copies go unless a dialog says otherwise.
    pub work_folder: String,
    pub inspect: Option<Inspect>,
    pub diff: Vec<Change>,
    /// The items the last `Search` found.
    pub found: Vec<ItemRow>,
    pub baselines: Vec<Baseline>,
    pub changes: Vec<ChangeOrder>,
    /// What the last `Verify` said: iterations read, faults.
    pub verified: Option<(usize, Vec<Fault>)>,
    /// Where this session's own document stands, for the tree; kept in step
    /// by the workspace (`None`: it is not in the open vault).
    pub status: Option<DocStatus>,
    pub orders: Vec<VOrder>,
}
