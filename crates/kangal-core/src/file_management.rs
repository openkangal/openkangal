// SPDX-License-Identifier: AGPL-3.0-or-later
//! File management groundwork (docs/design/file-management.md): which
//! commands a read-only document still runs, and the identity rules of New
//! From and Save As.

/// Why a document is read-only: the file is, or a later vault froze it.
pub const READ_ONLY_FILE: &str = "read_only_file";

/// Does command `id` still run in a read-only document? Views, selection
/// filters, measuring, exports and the file and window commands do; every
/// command that could change the document does not. (An allow list: a new
/// command is refused until it is listed here.)
pub fn read_only_allows(id: &str) -> bool {
    const PREFIXES: &[&str] = &[
        "view_", "filter_", "trap_", "scope_", "select_", "measure_", "zoom",
    ];
    const IDS: &[&str] = &[
        "new",
        "new_from",
        "new_product",
        "new_drawing",
        "new_analysis",
        "new_design_graph",
        "ana_results",
        "ana_report",
        "ana_give_out",
        "ana_compare_studies",
        "ana_quality",
        "ana_contact_check",
        "ana_solution_quality",
        "ana_make_mesh",
        "open",
        "close",
        "exit",
        "save_as",
        "save_as_new",
        "save_all",
        "save_management",
        "send_to_directory",
        "desk",
        "links",
        "compare_shapes",
        "export",
        "export_drawings",
        "open_parts",
        "drawing_print",
        "view_picture",
        "picture_size",
        "drawing_export_pdf",
        "drw_export_pdf",
        "drawing_export_dxf",
        "outline_dxf",
        "drawing_export_svg",
        "properties",
        "options",
        "view_background",
        "shortcuts",
        "about",
        "open_guide",
        "report_problem",
        "save_bug_report",
        "journal_save",
        "journal_run",
        "fit_all",
        "fit_graph",
        "artisan_leave",
        "ana_draw_blocks",
        "ana_leave_blocks",
        "normal_view",
        "center_graph",
        "reframe_on",
        "window_next",
        "window_previous",
        "copy",
        "parents_children",
        "feature_net",
        "feature_times",
        "undo",
        "redo",
        "update_diagnosis",
        "object_properties",
        "swap_visible_space",
        "asm_clash",
        "asm_explode_view",
        "isolate",
        "search",
    ];
    IDS.contains(&id)
        || crate::vault_bridge::is_vault_command(id)
        || PREFIXES.iter().any(|p| id.starts_with(p))
}

/// The commands whose dialogs list what the workspace knows
/// (`Workspace::feed_file_management`).
pub fn is_dialog_command(id: &str) -> bool {
    matches!(
        id,
        "save_management" | "send_to_directory" | "desk" | "links"
    )
}

/// How a document stands against its file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowState {
    /// Never stored.
    New,
    /// Stored, with changes since.
    Modified,
    /// Stored, no changes.
    Unmodified,
}

/// One open document, as the file management dialogs list it.
#[derive(Clone, Debug, PartialEq)]
pub struct DocRow {
    pub doc: crate::workspace::DocumentId,
    pub name: String,
    /// `part`, `product`, `drawing` or `analysis` (`DocumentKind::key`).
    pub kind: &'static str,
    pub state: RowState,
    pub path: Option<String>,
    /// The permanent id.
    pub id: String,
}

/// One link of the link graph: a document a product or drawing points to.
#[derive(Clone, Debug, PartialEq)]
pub struct LinkRow {
    /// 0 for the links of the active document.
    pub depth: usize,
    /// The open document that holds the link.
    pub parent: crate::workspace::DocumentId,
    pub name: String,
    pub kind: &'static str,
    /// The permanent id of the document pointed to.
    pub id: String,
    /// The path hint stored in the link.
    pub hint: Option<String>,
    /// The open document it resolves to; `None`: missing.
    pub target: Option<crate::workspace::DocumentId>,
}

/// What a file management dialog asks the workspace to do once it is
/// confirmed (`Workspace::apply_file_management`).
#[derive(Clone, Debug, PartialEq)]
pub enum Order {
    /// Store these documents: where (`None`: ask), and whether a file that
    /// is already there must not be replaced.
    Save(Vec<(crate::workspace::DocumentId, Option<String>, bool)>),
    /// Copy these documents, named as given, into `directory`; with
    /// `packed` into one ZIP file the front end asks a place for.
    SendTo {
        docs: Vec<(crate::workspace::DocumentId, String)>,
        directory: String,
        packed: bool,
    },
    /// Look for the document of link `id` of document `parent`.
    Find {
        parent: crate::workspace::DocumentId,
        id: String,
    },
    /// Open (make active) a document.
    Open(crate::workspace::DocumentId),
    /// Make link `id` of document `parent` point to open document `with`.
    /// `force`: also when the ids differ.
    Replace {
        parent: crate::workspace::DocumentId,
        id: String,
        with: crate::workspace::DocumentId,
        force: bool,
    },
    /// The views of drawing `parent` keep what they show of document `id`
    /// and forget it.
    Isolate {
        parent: crate::workspace::DocumentId,
        id: String,
    },
    /// Read the linked documents that are not open, at every level.
    FindMissing,
    /// These documents become documents of their own (a new permanent id,
    /// `origin` the old one) with the save that follows.
    NewIdentity(Vec<crate::workspace::DocumentId>),
}

/// What the workspace tells a file management dialog and what the dialog
/// answers (the part number panel's way, docs/design/part-number.md).
#[derive(Clone, Debug, Default)]
pub struct Bridge {
    /// Every open document.
    pub docs: Vec<DocRow>,
    /// The active document's links, nested documents' included.
    pub links: Vec<LinkRow>,
    /// The active document.
    pub active: Option<crate::workspace::DocumentId>,
    pub orders: Vec<Order>,
}

/// `directory` and `file` joined with the separator `directory` uses.
pub fn join(directory: &str, file: &str) -> String {
    let sep = if directory.contains('\\') && !directory.contains('/') {
        '\\'
    } else {
        '/'
    };
    let dir = directory.trim_end_matches(['/', '\\']);
    if dir.is_empty() {
        format!("{sep}{file}")
    } else {
        format!("{dir}{sep}{file}")
    }
}

/// The file extension of a document kind, with no dot.
pub fn extension_of(kind: &str) -> &'static str {
    match kind {
        "product" => crate::product::EXTENSION,
        "drawing" => crate::drawing::EXTENSION,
        "analysis" => crate::analysis::EXTENSION,
        "graph" => crate::design_loop::EXTENSION,
        _ => crate::format::EXTENSION,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_are_refused_and_looking_is_not() {
        for id in ["pad", "pocket", "delete", "cut", "paste", "sketch", "save"] {
            assert!(!read_only_allows(id), "{id}");
        }
        for id in [
            "fit_all",
            "fit_graph",
            "artisan_leave",
            "view_iso",
            "measure_between",
            "save_as",
            "export",
            "ana_give_out",
        ] {
            assert!(read_only_allows(id), "{id}");
        }
    }

    #[test]
    fn join_uses_the_separator_of_the_directory() {
        assert_eq!(join("C:\\work\\out\\", "a.kpart"), "C:\\work\\out\\a.kpart");
        assert_eq!(join("/work/out", "a.kpart"), "/work/out/a.kpart");
    }
}
