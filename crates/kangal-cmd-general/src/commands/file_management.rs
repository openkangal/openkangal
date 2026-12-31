// SPDX-License-Identifier: AGPL-3.0-or-later
//! The file management dialogs (docs/design/file-management.md): Save
//! Management, Send To > Directory, and the Desk with Edit > Links. They
//! list what the workspace put in `cx.files` and answer with
//! `cx.files.orders`, which the workspace carries out.

use crate::command::{more_heading, Command, Cx, Field, FieldValue, Flow, ListRow, Request};
use crate::file_management::{extension_of, join, DocRow, LinkRow, Order, RowState};
use crate::i18n::{tr, Lang};

fn dialog_request() -> Request {
    Request {
        pick: None,
        point: false,
        dialog: true,
    }
}

fn state_key(s: RowState) -> &'static str {
    match s {
        RowState::New => "sm_state_new",
        RowState::Modified => "sm_state_modified",
        RowState::Unmodified => "sm_state_unmodified",
    }
}

// ---- Save Management -----------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Action {
    Save,
    SaveAs,
    Skip,
    /// Save As under a new permanent id: "Save as new document".
    SaveNew,
}

const ACTION_KEYS: &[&str] = &[
    "sm_action_save",
    "sm_action_save_as",
    "sm_action_skip",
    "sm_action_save_new",
];

impl Action {
    const ALL: [Action; 4] = [Action::Save, Action::SaveAs, Action::Skip, Action::SaveNew];
    fn index(self) -> usize {
        self as usize
    }
}

struct SaveRow {
    doc: DocRow,
    action: Action,
    /// The file name for Save As, without the folder.
    name: String,
}

/// File > Save Management: the documents in session with their state, an
/// action per row, and Propagate directory (one dialog).
#[derive(Default)]
pub struct SaveManagement {
    rows: Vec<SaveRow>,
    chosen: Option<usize>,
    directory: String,
}

impl SaveManagement {
    pub fn new() -> Self {
        Self::default()
    }

    fn selected_mut(&mut self) -> Option<&mut SaveRow> {
        let i = self.chosen?;
        self.rows.get_mut(i)
    }

    /// Where a row goes: its own file for Save, the directory with its
    /// name for Save As (`None`: the front end asks).
    fn target(&self, r: &SaveRow) -> Option<String> {
        match r.action {
            Action::Save => r.doc.path.clone(),
            Action::SaveAs | Action::SaveNew if !self.directory.trim().is_empty() => {
                Some(join(self.directory.trim(), &r.name))
            }
            _ => None,
        }
    }
}

impl Command for SaveManagement {
    fn id(&self) -> &'static str {
        "save_management"
    }
    fn prompt(&self) -> &'static str {
        "prompt_save_management"
    }
    fn request(&self) -> Request {
        dialog_request()
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.rows = cx
            .files
            .docs
            .iter()
            .map(|d| SaveRow {
                action: match (d.state, &d.path) {
                    (RowState::Unmodified, _) => Action::Skip,
                    (RowState::New, _) | (_, None) => Action::SaveAs,
                    _ => Action::Save,
                },
                name: format!("{}.{}", d.name, extension_of(d.kind)),
                doc: d.clone(),
            })
            .collect();
        self.chosen = (!self.rows.is_empty()).then_some(0);
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let row = self.chosen.is_some();
        vec![
            Field {
                key: "f_sm_documents",
                value: FieldValue::List {
                    rows: self.rows.len(),
                    selected: self.chosen,
                },
            },
            Field {
                key: "f_sm_action",
                value: FieldValue::Choice {
                    options: ACTION_KEYS,
                    selected: self
                        .chosen
                        .and_then(|i| self.rows.get(i))
                        .map_or(0, |r| r.action.index()),
                },
            },
            Field {
                key: "f_sm_name",
                value: FieldValue::Edit,
            },
            Field {
                key: "f_sm_directory",
                value: FieldValue::Edit,
            },
            Field {
                key: "f_sm_propagate",
                value: FieldValue::Button { enabled: row },
            },
        ]
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        match key {
            "f_sm_name" => self
                .chosen
                .and_then(|i| self.rows.get(i))
                .map(|r| r.name.clone())
                .unwrap_or_default(),
            "f_sm_directory" => self.directory.clone(),
            _ => String::new(),
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        match key {
            "f_sm_name" => {
                if let Some(r) = self.selected_mut() {
                    r.name = text.trim().to_owned();
                }
            }
            "f_sm_directory" => self.directory = text.to_owned(),
            _ => {}
        }
        Ok(())
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let ("f_sm_action", FieldValue::Choice { selected, .. }) = (key, value) {
            if let Some(r) = self.selected_mut() {
                r.action = Action::ALL[selected.min(Action::ALL.len() - 1)];
            }
        }
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        if key != "f_sm_documents" {
            return Vec::new();
        }
        self.rows
            .iter()
            .map(|r| ListRow {
                key: "",
                items: Vec::new(),
                text: Some(format!(
                    "{}\t{}\t{}\t{}",
                    r.doc.name,
                    tr(Lang::En, state_key(r.doc.state)),
                    r.doc.path.as_deref().unwrap_or("-"),
                    tr(Lang::En, ACTION_KEYS[r.action.index()])
                )),
            })
            .collect()
    }

    fn list_columns(&self, key: &str, lang: Lang) -> Vec<String> {
        let heads = ["sm_document", "sm_state", "sm_file", "f_sm_action"];
        match key {
            "f_sm_documents" => heads.iter().map(|k| tr(lang, k).to_owned()).collect(),
            _ => Vec::new(),
        }
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        if key == "f_sm_documents" {
            self.chosen = row.filter(|&i| i < self.rows.len());
        }
    }

    fn press(&mut self, _cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        // Propagate directory: the folder of the chosen document is the
        // folder every Save As row goes to.
        if key == "f_sm_propagate" {
            if let Some(path) = self
                .chosen
                .and_then(|i| self.rows.get(i))
                .and_then(|r| r.doc.path.clone())
            {
                if let Some(folder) = crate::product::folder_of(&path) {
                    self.directory = folder.to_owned();
                }
            }
        }
        Ok(Flow::Continue)
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let mut saves = Vec::new();
        let mut new = Vec::new();
        for r in &self.rows {
            if matches!(r.action, Action::SaveAs | Action::SaveNew) && r.name.is_empty() {
                return Err("err_sm_name_empty");
            }
            match r.action {
                Action::Skip => {}
                // A new document never replaces a file already there.
                Action::SaveAs => saves.push((r.doc.doc, self.target(r), true)),
                Action::SaveNew => {
                    new.push(r.doc.doc);
                    saves.push((r.doc.doc, self.target(r), true));
                }
                Action::Save => saves.push((r.doc.doc, self.target(r), false)),
            }
        }
        if !new.is_empty() {
            cx.files.orders.push(Order::NewIdentity(new));
        }
        if !saves.is_empty() {
            cx.files.orders.push(Order::Save(saves));
        }
        Ok(Flow::Finish)
    }
}

// ---- Send To > Directory -------------------------------------------------------

/// File > Send To > Directory: copies the active document with every
/// document it links to into a folder; rows may be renamed, links are
/// rewritten, ids stay (Send To).
#[derive(Default)]
pub struct SendToDirectory {
    /// The documents sent (the active one and what it links to, open) and
    /// the file names they get.
    rows: Vec<(DocRow, String)>,
    /// Linked documents not open: they stay behind.
    missing: usize,
    chosen: Option<usize>,
    directory: String,
    /// One ZIP file instead of the folder.
    packed: bool,
}

impl SendToDirectory {
    pub fn new() -> Self {
        Self::default()
    }

    /// Lists the documents that are open now; the names given stay.
    fn list(&mut self, cx: &Cx) {
        let mut order: Vec<_> = cx.files.active.into_iter().collect();
        for l in &cx.files.links {
            if let Some(t) = l.target {
                if !order.contains(&t) {
                    order.push(t);
                }
            }
        }
        self.missing = cx.files.links.iter().filter(|l| l.target.is_none()).count();
        let given = std::mem::take(&mut self.rows);
        self.rows = order
            .iter()
            .filter_map(|id| cx.files.docs.iter().find(|d| d.doc == *id))
            .map(|d| {
                let name = given.iter().find(|(g, _)| g.doc == d.doc);
                let name = name.map(|(_, n)| n.clone());
                let own = || format!("{}.{}", d.name, extension_of(d.kind));
                (d.clone(), name.unwrap_or_else(own))
            })
            .collect();
    }
}

impl Command for SendToDirectory {
    fn id(&self) -> &'static str {
        "send_to_directory"
    }
    fn prompt(&self) -> &'static str {
        "prompt_send_to"
    }
    fn request(&self) -> Request {
        dialog_request()
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.files.active.ok_or("err_no_document")?;
        self.list(cx);
        self.chosen = (!self.rows.is_empty()).then_some(0);
        // Where the document is now is a good place to start.
        if let Some(folder) = self
            .rows
            .first()
            .and_then(|(d, _)| d.path.as_deref())
            .and_then(crate::product::folder_of)
        {
            self.directory = folder.to_owned();
        }
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        vec![
            Field {
                key: "f_st_documents",
                value: FieldValue::List {
                    rows: self.rows.len(),
                    selected: self.chosen,
                },
            },
            Field {
                key: "f_st_name",
                value: FieldValue::Edit,
            },
            Field {
                key: "f_st_directory",
                value: FieldValue::Edit,
            },
            Field {
                key: "f_st_missing",
                value: FieldValue::Count(self.missing),
            },
            Field {
                key: "f_st_find",
                value: FieldValue::Button {
                    enabled: self.missing > 0,
                },
            },
            more_heading(),
            Field {
                key: "f_st_packed",
                value: FieldValue::Bool(self.packed),
            },
        ]
    }

    /// Reads the linked documents that are not open, so that they go along.
    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == "f_st_find" {
            cx.files.orders.push(Order::FindMissing);
        }
        Ok(Flow::Continue)
    }

    /// A document found is listed; what it links to is looked for too.
    fn sync(&mut self, cx: &mut Cx) {
        if self.rows.len() + self.missing > 0 && cx.files.active.is_some() {
            let before = self.rows.len();
            self.list(cx);
            if self.rows.len() > before && self.missing > 0 {
                cx.files.orders.push(Order::FindMissing);
            }
        }
    }

    /// A packed file is asked a place for like any export.
    fn field_enabled(&self, key: &str) -> bool {
        key != "f_st_directory" || !self.packed
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let ("f_st_packed", FieldValue::Bool(b)) = (key, value) {
            self.packed = b;
        }
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        match key {
            "f_st_name" => self
                .chosen
                .and_then(|i| self.rows.get(i))
                .map(|r| r.1.clone())
                .unwrap_or_default(),
            "f_st_directory" => self.directory.clone(),
            _ => String::new(),
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        match key {
            "f_st_name" => {
                if let Some(r) = self.chosen.and_then(|i| self.rows.get_mut(i)) {
                    r.1 = text.trim().to_owned();
                }
            }
            "f_st_directory" => self.directory = text.to_owned(),
            _ => {}
        }
        Ok(())
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        if key != "f_st_documents" {
            return Vec::new();
        }
        self.rows
            .iter()
            .map(|(d, name)| ListRow {
                key: "",
                items: Vec::new(),
                text: Some(format!("{}  ->  {name}", d.name)),
            })
            .collect()
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        if key == "f_st_documents" {
            self.chosen = row.filter(|&i| i < self.rows.len());
        }
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if !self.packed && self.directory.trim().is_empty() {
            return Err("err_send_to_directory");
        }
        let mut seen: Vec<String> = Vec::new();
        for (_, name) in &self.rows {
            if name.is_empty() || name.contains(['/', '\\']) {
                return Err("err_send_to_name");
            }
            if seen.contains(&name.to_lowercase()) {
                return Err("err_send_to_duplicate");
            }
            seen.push(name.to_lowercase());
        }
        cx.files.orders.push(Order::SendTo {
            docs: self.rows.iter().map(|(d, n)| (d.doc, n.clone())).collect(),
            directory: self.directory.trim().to_owned(),
            packed: self.packed,
        });
        Ok(Flow::Finish)
    }
}

// ---- Desk and Edit > Links -----------------------------------------------------

/// The Desk (the whole link graph of the active document, as an indented
/// list, missing documents marked) and Edit > Links (the direct links
/// only). Find looks for a missing document, Open makes a found one active,
/// Replace points the link to another open document.
pub struct Desk {
    all: bool,
    rows: Vec<LinkRow>,
    chosen: Option<usize>,
    /// The open documents Replace may point to.
    open: Vec<DocRow>,
    with: usize,
    different: bool,
}

impl Desk {
    pub fn desk() -> Self {
        Desk::make(true)
    }
    pub fn links() -> Self {
        Desk::make(false)
    }
    fn make(all: bool) -> Self {
        Desk {
            all,
            rows: Vec::new(),
            chosen: None,
            open: Vec::new(),
            with: 0,
            different: false,
        }
    }
    fn row(&self) -> Option<&LinkRow> {
        self.rows.get(self.chosen?)
    }
    /// Is `row` a link of a drawing? Its views are drawn with lines of their
    /// own; a component or a study is nothing without its document.
    fn in_drawing(&self, row: &LinkRow) -> bool {
        let parent = self.open.iter().find(|d| d.doc == row.parent);
        parent.is_some_and(|d| d.kind == "drawing")
    }
}

impl Command for Desk {
    fn id(&self) -> &'static str {
        if self.all {
            "desk"
        } else {
            "links"
        }
    }
    fn prompt(&self) -> &'static str {
        "prompt_desk"
    }
    fn request(&self) -> Request {
        dialog_request()
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.files.active.ok_or("err_no_document")?;
        self.rows = cx
            .files
            .links
            .iter()
            .filter(|l| self.all || l.depth == 0)
            .cloned()
            .collect();
        self.open = cx.files.docs.clone();
        self.chosen = (!self.rows.is_empty()).then_some(0);
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let missing = self.row().is_some_and(|r| r.target.is_none());
        let found = self.row().is_some_and(|r| r.target.is_some());
        vec![
            Field {
                key: "f_desk_links",
                value: FieldValue::List {
                    rows: self.rows.len(),
                    selected: self.chosen,
                },
            },
            Field {
                key: "f_desk_find",
                value: FieldValue::Button { enabled: missing },
            },
            Field {
                key: "f_desk_open",
                value: FieldValue::Button { enabled: found },
            },
            Field {
                key: "f_desk_isolate",
                value: FieldValue::Button {
                    enabled: self.row().is_some_and(|r| self.in_drawing(r)),
                },
            },
            Field {
                key: "f_desk_with",
                value: FieldValue::List {
                    rows: self.open.len(),
                    selected: (!self.open.is_empty()).then_some(self.with),
                },
            },
            Field {
                key: "f_desk_different",
                value: FieldValue::Bool(self.different),
            },
            Field {
                key: "f_desk_replace",
                value: FieldValue::Button {
                    enabled: self.row().is_some() && !self.open.is_empty(),
                },
            },
        ]
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            "f_desk_links" => self
                .rows
                .iter()
                .map(|r| ListRow {
                    key: "",
                    items: Vec::new(),
                    text: Some(format!(
                        "{}{}  ({})  {}",
                        "  ".repeat(r.depth),
                        r.name,
                        r.kind,
                        if r.target.is_some() {
                            r.hint.clone().unwrap_or_default()
                        } else {
                            tr(Lang::En, "desk_missing").to_owned()
                        }
                    )),
                })
                .collect(),
            "f_desk_with" => self
                .open
                .iter()
                .map(|d| ListRow {
                    key: "",
                    items: Vec::new(),
                    text: Some(d.name.clone()),
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        match key {
            "f_desk_links" => self.chosen = row.filter(|&i| i < self.rows.len()),
            "f_desk_with" => self.with = row.unwrap_or(0).min(self.open.len().saturating_sub(1)),
            _ => {}
        }
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let ("f_desk_different", FieldValue::Bool(b)) = (key, value) {
            self.different = b;
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        let Some(row) = self.row().cloned() else {
            return Ok(Flow::Continue);
        };
        match key {
            "f_desk_find" => {
                cx.files.orders.push(Order::Find {
                    parent: row.parent,
                    id: row.id,
                });
                return Ok(Flow::Finish);
            }
            "f_desk_open" => {
                if let Some(t) = row.target {
                    cx.files.orders.push(Order::Open(t));
                    return Ok(Flow::Finish);
                }
            }
            "f_desk_isolate" if self.in_drawing(&row) => {
                cx.files.orders.push(Order::Isolate {
                    parent: row.parent,
                    id: row.id,
                });
                return Ok(Flow::Finish);
            }
            "f_desk_replace" => {
                let with = self.open.get(self.with).ok_or("err_desk_replace_none")?;
                // Another document is refused unless the box is ticked.
                if with.id != row.id && !self.different {
                    return Err("err_desk_replace_id");
                }
                cx.files.orders.push(Order::Replace {
                    parent: row.parent,
                    id: row.id,
                    with: with.doc,
                    force: self.different,
                });
                return Ok(Flow::Finish);
            }
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn ok(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Ok(Flow::Finish)
    }
}
