// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Design Table dialog (docs/design/design-table.md §7): make a table
//! from chosen parameters or from a CSV / tab file, link its columns to
//! parameters, choose the active configuration, edit the cells and write
//! them back.

use super::{change, text_rows};
use crate::command::{
    Command, Cx, Field, FieldValue, FileRequest, FileState, Flow, ListRow, Pick, Request,
    SelFilter, SelItem,
};
use crate::doc::FeatureId;
use crate::i18n::{tr, Lang};
use crate::params::table::FILE_ROW;
use crate::params::table::{self, header_name};
use crate::params::{ParamError, ParamId, ParamRef, ParamRow};

/// The rows that take a table's text: typed or pasted into the dialog, or a
/// file the front end read (`path`, a line break, the content).
pub const TEXT_ROW: &str = "f_dt_text";
/// What is said about the file, as of the last time it was read.
const OF_FILE: [&str; 3] = ["note_dt_changed", "note_dt_unreadable", "note_dt_waiting"];

/// What the message row says.
enum Message {
    Refused(ParamError),
    /// An i18n key with one `{}`.
    Note(&'static str, String),
}

#[derive(Default)]
pub struct DesignTableCommand {
    /// The table shown; `None` while a new one is made.
    selected: Option<ParamId>,
    creating: bool,
    /// Only the parameters of this feature are listed.
    from: Option<FeatureId>,
    from_active: bool,
    filter: String,
    row_filter: String,
    /// The parameters chosen for a new table, in column order.
    ticked: Vec<ParamRef>,
    column: Option<usize>,
    param: Option<ParamRef>,
    message: Option<Message>,
    // As of the last sync.
    tables: Vec<(ParamId, String)>,
    params: Vec<ParamRow>,
    param_texts: Vec<String>,
    columns: Vec<String>,
    shown_rows: Vec<usize>,
    row_texts: Vec<String>,
    active_row: usize,
    text: String,
    name: String,
    file: Option<String>,
    changed: bool,
    /// The file was not read yet: the user has not asked for it.
    waits: bool,
}

impl DesignTableCommand {
    pub fn new() -> DesignTableCommand {
        DesignTableCommand::default()
    }

    fn refused(&mut self, e: ParamError) {
        self.message = Some(Message::Refused(e));
    }

    /// Takes a table's text: new cells for the shown table, or a new table
    /// whose columns are linked to the parameters of the same name.
    fn take_text(&mut self, cx: &mut Cx, text: &str, file: Option<String>) {
        let (columns, rows) = match table::read_text(text) {
            Ok(t) => t,
            Err(e) => {
                let (key, arg) = e.key();
                return self.refused(ParamError::Refused(key, arg));
            }
        };
        let existing = self.selected.filter(|_| !self.creating);
        let out = change(cx, |doc| match existing {
            Some(id) => {
                doc.set_table_cells(id, columns, rows)?;
                if let Some(t) = doc.state.parameters.tables.iter_mut().find(|t| t.id == id) {
                    t.file = file.clone().or(t.file.take());
                }
                Ok((id, None))
            }
            None => {
                let id = doc.add_design_table(columns, rows, file.clone())?;
                let linked = doc.associate_by_name(id)?;
                Ok((id, Some(linked)))
            }
        });
        match out {
            Ok((id, linked)) => {
                self.selected = Some(id);
                self.creating = false;
                if let Some(file) = &file {
                    cx.knowledge.files.insert(id, FileState::Same);
                    cx.knowledge.note_who_asks(file, false);
                }
                self.message = linked.map(|n| Message::Note("note_dt_linked", n.to_string()));
            }
            Err(e) => self.refused(e),
        }
    }

    /// The table's text as its file holds it.
    fn file_text(cx: &Cx, id: ParamId, name: &str) -> Option<String> {
        let t = cx.doc.design_table(id)?;
        Some(table::write_text(
            &t.columns,
            &t.rows,
            table::separator_of_file(name),
        ))
    }

    fn button(key: &'static str, enabled: bool) -> Field {
        Field {
            key,
            value: FieldValue::Button { enabled },
        }
    }
}

impl Command for DesignTableCommand {
    fn id(&self) -> &'static str {
        "know_design_table"
    }

    fn prompt(&self) -> &'static str {
        "prompt_design_table"
    }

    fn enter_closes(&self) -> bool {
        false
    }

    fn request(&self) -> Request {
        Request {
            pick: self.from_active.then_some(SelFilter::TreeNode),
            point: false,
            dialog: true,
        }
    }

    fn multiline(&self, key: &str) -> bool {
        key == TEXT_ROW
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let at = |id: ParamId| self.tables.iter().position(|t| t.0 == id);
        let mut rows = Vec::new();
        if !self.tables.is_empty() {
            rows.push(row(
                "f_dt_table",
                FieldValue::List {
                    rows: self.tables.len(),
                    selected: self.selected.filter(|_| !self.creating).and_then(at),
                },
            ));
        }
        let params = |rows: &mut Vec<Field>, selected| {
            rows.push(row(
                "f_dt_feature",
                FieldValue::Slot {
                    filled: self.from.map(Pick::Feature),
                    active: self.from_active,
                },
            ));
            rows.push(row("f_dt_filter", FieldValue::Edit));
            rows.push(row(
                "f_dt_params",
                FieldValue::List {
                    rows: self.params.len(),
                    selected,
                },
            ));
        };
        let chosen = self
            .param
            .as_ref()
            .and_then(|p| self.params.iter().position(|r| &r.target == p));
        match self.selected.filter(|_| !self.creating) {
            None => {
                params(&mut rows, None);
                rows.push(Self::button("f_dt_create", !self.ticked.is_empty()));
                rows.push(Self::button("f_dt_open", true));
                rows.push(row(TEXT_ROW, FieldValue::Edit));
            }
            Some(_) => {
                rows.push(row("f_dt_name", FieldValue::Edit));
                rows.push(row("f_dt_row_filter", FieldValue::Edit));
                rows.push(row(
                    "f_dt_rows",
                    FieldValue::List {
                        rows: self.shown_rows.len(),
                        selected: self
                            .shown_rows
                            .iter()
                            .position(|&i| i + 1 == self.active_row),
                    },
                ));
                rows.push(row(
                    "f_dt_columns",
                    FieldValue::List {
                        rows: self.columns.len(),
                        selected: self.column,
                    },
                ));
                params(&mut rows, chosen);
                rows.push(Self::button(
                    "f_dt_link",
                    self.column.is_some() && chosen.is_some(),
                ));
                rows.push(Self::button("f_dt_unlink", self.column.is_some()));
                rows.push(Self::button("f_dt_auto", true));
                rows.push(Self::button("f_dt_make", true));
                rows.push(row(TEXT_ROW, FieldValue::Edit));
                rows.push(Self::button("f_dt_open", true));
                if self.file.is_some() {
                    rows.push(row("f_dt_path", FieldValue::Text));
                    rows.push(Self::button("f_dt_write", true));
                    rows.push(Self::button("f_dt_sync", self.changed || self.waits));
                }
                rows.push(Self::button("f_dt_export", true));
                rows.push(Self::button("f_dt_new", true));
                rows.push(Self::button("f_dt_delete", true));
            }
        }
        if self.message.is_some() {
            rows.push(row("f_dt_message", FieldValue::Text));
        }
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match key {
            "f_dt_filter" => self.filter.clone(),
            "f_dt_row_filter" => self.row_filter.clone(),
            "f_dt_name" => self.name.clone(),
            "f_dt_path" => self.file.clone().unwrap_or_default(),
            TEXT_ROW => self.text.clone(),
            "f_dt_message" => match &self.message {
                Some(Message::Refused(e)) => e.text(lang),
                Some(Message::Note(key, arg)) => tr(lang, key).replacen("{}", arg, 1),
                None => String::new(),
            },
            _ => String::new(),
        }
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            "f_dt_table" => text_rows(self.tables.iter().map(|t| &t.1)),
            "f_dt_params" => text_rows(&self.param_texts),
            "f_dt_rows" => text_rows(&self.row_texts),
            "f_dt_columns" => text_rows(&self.columns),
            _ => Vec::new(),
        }
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        self.message = None;
        match key {
            "f_dt_table" => {
                self.selected = row.and_then(|r| self.tables.get(r)).map(|t| t.0);
                self.creating = false;
                self.column = None;
            }
            "f_dt_params" => {
                let target = row
                    .and_then(|r| self.params.get(r))
                    .map(|p| p.target.clone());
                if self.selected.is_some() && !self.creating {
                    self.param = target;
                } else if let Some(t) = target {
                    // A second click takes it out again.
                    match self.ticked.iter().position(|x| *x == t) {
                        Some(i) => {
                            self.ticked.remove(i);
                        }
                        None => self.ticked.push(t),
                    }
                }
            }
            "f_dt_columns" => self.column = row,
            "f_dt_rows" => {
                let (Some(id), Some(&i)) =
                    (self.selected, row.and_then(|r| self.shown_rows.get(r)))
                else {
                    return;
                };
                let out = change(cx, |doc| {
                    let t = doc.design_table(id).map(|t| t.row);
                    match t {
                        Some(p) => doc.set_param_value(&ParamRef::User(p), (i + 1) as f64),
                        None => Ok(()),
                    }
                });
                if let Err(e) = out {
                    self.refused(e);
                }
            }
            _ => {}
        }
    }

    fn sync(&mut self, cx: &mut Cx) {
        let tables = &cx.doc.state.parameters.tables;
        self.tables = tables.iter().map(|t| (t.id, t.name.clone())).collect();
        if !self.tables.iter().any(|t| Some(t.0) == self.selected) {
            self.selected = self.tables.first().map(|t| t.0);
        }
        let shown = self.selected.filter(|_| !self.creating);
        // The parameters a column can take: not set by something else.
        let filter = self.filter.trim().to_lowercase();
        let row_params: Vec<ParamId> = tables.iter().map(|t| t.row).collect();
        self.params = cx
            .doc
            .param_rows_for(&self.filter)
            .into_iter()
            .filter(|p| {
                let free = cx
                    .doc
                    .driver_of(&p.target)
                    .is_none_or(|d| Some(d.id) == shown);
                let configuration =
                    matches!(p.target, ParamRef::User(id) if row_params.contains(&id));
                free && !configuration
                    && !cx.doc.read_only_param(&p.target)
                    && self.from.is_none_or(|f| p.target.feature_id() == Some(f))
                    && (filter.is_empty() || p.name.to_lowercase().contains(&filter))
            })
            .collect();
        let format = cx.options.number_format();
        let creating = shown.is_none();
        self.param_texts = self
            .params
            .iter()
            .map(|p| {
                let value = format.row_text(p);
                match self.ticked.iter().position(|t| *t == p.target) {
                    Some(k) if creating => format!("[{}] {}    {value}", k + 1, p.name),
                    _ => format!("{}    {value}", p.name),
                }
            })
            .collect();
        let Some(t) = shown.and_then(|id| cx.doc.design_table(id)) else {
            self.columns.clear();
            self.shown_rows.clear();
            self.row_texts.clear();
            self.file = None;
            self.text.clear();
            return;
        };
        self.name = t.name.clone();
        self.file = t.file.clone();
        self.active_row = cx.doc.table_row(t.id).unwrap_or(0);
        self.columns = t
            .columns
            .iter()
            .enumerate()
            .map(|(c, header)| match t.links.iter().find(|l| l.column == c) {
                Some(l) => format!("{header}    -> {}", cx.doc.param_label(&l.target)),
                None => header.clone(),
            })
            .collect();
        self.column = self.column.filter(|&c| c < self.columns.len());
        self.shown_rows = t.matching_rows(&self.row_filter);
        self.row_texts = self
            .shown_rows
            .iter()
            .map(|&i| {
                let mark = if i + 1 == self.active_row {
                    format!("<{}>", i + 1)
                } else {
                    format!(" {} ", i + 1)
                };
                let cells: Vec<String> = t
                    .columns
                    .iter()
                    .zip(&t.rows[i])
                    .map(|(h, c)| format!("{} {c}", header_name(h)))
                    .collect();
                format!("{mark}  {}", cells.join(", "))
            })
            .collect();
        self.text = table::write_text(&t.columns, &t.rows, '\t');
        self.waits = !cx.knowledge.files.contains_key(&t.id) && self.file.is_some();
        self.changed = matches!(cx.knowledge.files.get(&t.id), Some(FileState::Changed(..)));
        if matches!(&self.message, Some(Message::Note(key, _)) if OF_FILE.contains(key)) {
            self.message = None;
        }
        if self.message.is_none() {
            match cx.knowledge.files.get(&t.id) {
                Some(FileState::Changed(..)) => {
                    self.message = Some(Message::Note("note_dt_changed", t.name.clone()));
                }
                Some(FileState::Unreadable) => {
                    self.message = Some(Message::Note("note_dt_unreadable", t.name.clone()));
                }
                None if self.waits => {
                    self.message = Some(Message::Note("note_dt_waiting", t.name.clone()));
                }
                _ => {}
            }
        }
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let ("f_dt_feature", FieldValue::Slot { filled, active }) = (key, value) {
            if filled.is_none() {
                self.from = None;
            }
            self.from_active = active;
        }
    }

    fn pick(&mut self, _cx: &mut Cx, item: &SelItem) -> Flow {
        let feature = match item {
            SelItem::Feature(id) => Some(*id),
            SelItem::Sub { feature, .. } => Some(*feature),
            _ => None,
        };
        if self.from_active && feature.is_some() {
            self.from = feature;
            self.from_active = false;
        }
        Flow::Continue
    }

    fn set_text(&mut self, cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        self.message = None;
        match key {
            "f_dt_filter" => self.filter = text.to_owned(),
            "f_dt_row_filter" => self.row_filter = text.to_owned(),
            "f_dt_name" => {
                if let Some(id) = self.selected {
                    if let Err(e) = change(cx, |doc| doc.rename_param(id, text)) {
                        self.refused(e);
                    }
                }
            }
            TEXT_ROW => {
                if !text.trim().is_empty() {
                    self.take_text(cx, text, None);
                }
            }
            FILE_ROW => {
                let (path, content) = text.split_once('\n').unwrap_or((text, ""));
                let file = (!path.is_empty()).then(|| path.to_owned());
                self.take_text(cx, content, file);
            }
            _ => {}
        }
        Ok(())
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        self.message = None;
        let shown = self.selected.filter(|_| !self.creating);
        match key {
            "f_dt_new" => {
                self.creating = true;
                self.ticked.clear();
            }
            "f_dt_create" => {
                let targets = self.ticked.clone();
                match change(cx, |doc| doc.design_table_of(&targets)) {
                    Ok(id) => {
                        self.selected = Some(id);
                        self.creating = false;
                        self.ticked.clear();
                    }
                    Err(e) => self.refused(e),
                }
            }
            "f_dt_open" => cx.file_request = Some(FileRequest::Import),
            _ => {
                let Some(id) = shown else {
                    return Ok(Flow::Continue);
                };
                let column = self.column;
                let param = self.param.clone();
                let mut note = None;
                let out = match key {
                    "f_dt_link" => change(cx, |doc| match (column, &param) {
                        (Some(c), Some(p)) => doc.link_column(id, c, p),
                        _ => Ok(()),
                    }),
                    "f_dt_unlink" => change(cx, |doc| match column {
                        Some(c) => doc.unlink_column(id, c),
                        None => Ok(()),
                    }),
                    "f_dt_auto" => change(cx, |doc| doc.associate_by_name(id))
                        .map(|n| note = Some(("note_dt_linked", n.to_string()))),
                    "f_dt_make" => change(cx, |doc| doc.create_column_parameters(id))
                        .map(|n| note = Some(("note_dt_made", n.to_string()))),
                    "f_dt_delete" => change(cx, |doc| doc.delete_param(id)),
                    "f_dt_write" => {
                        if let Some(path) = self.file.clone() {
                            if let Some(text) = Self::file_text(cx, id, &path) {
                                cx.file_request = Some(FileRequest::WriteFiles {
                                    files: vec![(path, text)],
                                });
                                cx.knowledge.files.insert(id, FileState::Same);
                            }
                        }
                        Ok(())
                    }
                    "f_dt_sync" => match cx.knowledge.files.get(&id).cloned() {
                        Some(FileState::Changed(columns, rows)) => {
                            change(cx, |doc| doc.set_table_cells(id, columns, rows)).map(|()| {
                                cx.knowledge.files.insert(id, FileState::Same);
                            })
                        }
                        // The user asks for a file not read yet: it is read
                        // now; what it says is then shown to be taken.
                        None => {
                            if let Some(file) = &self.file {
                                cx.knowledge.ask(file, false);
                            }
                            Ok(())
                        }
                        _ => Ok(()),
                    },
                    "f_dt_export" => {
                        if let Some(text) = Self::file_text(cx, id, "table.csv") {
                            cx.file_request = Some(FileRequest::Export {
                                name: self.name.clone(),
                                extension: "csv",
                                bytes: text.into_bytes(),
                            });
                        }
                        Ok(())
                    }
                    _ => Ok(()),
                };
                match out {
                    Ok(()) => self.message = note.map(|(k, a)| Message::Note(k, a)),
                    Err(e) => self.refused(e),
                }
            }
        }
        Ok(Flow::Continue)
    }

    fn ok(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Ok(Flow::Finish)
    }
}
