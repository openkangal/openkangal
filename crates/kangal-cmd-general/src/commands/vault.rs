// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Data commands (docs/design/vault.md): New Vault, Open Vault, Save to
//! Vault, Open from Vault, Check Out, Check In, Undo Check Out, Promote,
//! Demote, Revise, Where Used, Impact, History and Compare. Each is a dialog
//! over what the workspace put in `cx.vault`; OK leaves orders there, which
//! the workspace carries out between events.

use super::compare_view::CompareView;
use crate::command::{Command, Cx, Field, FieldValue, Flow, ListRow, Request, Scene};
use crate::i18n::{tr, Lang};
use crate::vault_bridge::{DocStatus, Inspect, ItemRow, TreeRow, VOrder};
use kangal_vault::{Rule, State};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    New,
    Open,
    Save,
    OpenItem,
    CheckOut,
    CheckIn,
    Undo,
    Promote,
    Demote,
    Revise,
    WhereUsed,
    Impact,
    History,
    Compare,
}

impl Kind {
    fn id(self) -> &'static str {
        match self {
            Kind::New => "vault_new",
            Kind::Open => "vault_open",
            Kind::Save => "vault_save",
            Kind::OpenItem => "vault_open_item",
            Kind::CheckOut => "vault_check_out",
            Kind::CheckIn => "vault_check_in",
            Kind::Undo => "vault_undo_check_out",
            Kind::Promote => "vault_promote",
            Kind::Demote => "vault_demote",
            Kind::Revise => "vault_revise",
            Kind::WhereUsed => "vault_where_used",
            Kind::Impact => "vault_impact",
            Kind::History => "vault_history",
            Kind::Compare => "vault_compare",
        }
    }
    fn prompt(self) -> &'static str {
        match self {
            Kind::New => "prompt_vault_new",
            Kind::Open => "prompt_vault_open",
            Kind::Save => "prompt_vault_save",
            Kind::OpenItem => "prompt_vault_open_item",
            Kind::CheckOut => "prompt_vault_check_out",
            Kind::CheckIn => "prompt_vault_check_in",
            Kind::Undo => "prompt_vault_undo_check_out",
            Kind::Promote => "prompt_vault_promote",
            Kind::Demote => "prompt_vault_demote",
            Kind::Revise => "prompt_vault_revise",
            Kind::WhereUsed => "prompt_vault_where_used",
            Kind::Impact => "prompt_vault_impact",
            Kind::History => "prompt_vault_history",
            Kind::Compare => "prompt_vault_compare",
        }
    }
    /// Dialogs that pick one item from the list.
    fn picks_item(self) -> bool {
        !matches!(
            self,
            Kind::New | Kind::Open | Kind::Save | Kind::CheckIn | Kind::Undo
        )
    }
    /// Dialogs that need what `VOrder::Inspect` reports.
    fn inspects(self) -> bool {
        matches!(
            self,
            Kind::Promote
                | Kind::Demote
                | Kind::WhereUsed
                | Kind::Impact
                | Kind::History
                | Kind::Compare
        )
    }
}

fn state_text(s: State) -> String {
    tr(Lang::En, &format!("vault_state_{}", s.key())).to_owned()
}

fn dialog_request() -> Request {
    Request {
        pick: None,
        point: false,
        dialog: true,
    }
}

pub struct VaultDialog {
    kind: Kind,
    items: Vec<ItemRow>,
    docs: Vec<TreeRow>,
    chosen: Option<usize>,
    /// The directory (New, Open), comment or work folder being typed.
    directory: String,
    comment: String,
    folder: String,
    flag: bool,
    agents: bool,
    rule: usize,
    row: Option<usize>,
    from: Option<usize>,
    to: Option<usize>,
    /// What the workspace answered to the last Inspect and Compare
    /// (`sync` copies it from `cx.vault`).
    ins: Option<Inspect>,
    diff: Vec<kangal_vault::Change>,
    /// The two shapes of Compare.
    shapes: CompareView,
}

impl VaultDialog {
    pub fn new(kind: Kind) -> Self {
        VaultDialog {
            kind,
            items: Vec::new(),
            docs: Vec::new(),
            chosen: None,
            directory: String::new(),
            comment: String::new(),
            folder: String::new(),
            flag: false,
            agents: false,
            rule: 1,
            row: None,
            from: None,
            to: None,
            ins: None,
            diff: Vec::new(),
            shapes: CompareView::default(),
        }
    }

    fn item(&self) -> Option<&ItemRow> {
        self.chosen.and_then(|i| self.items.get(i))
    }

    fn inspect_chosen(&self, cx: &mut Cx) {
        if let Some(i) = self.item() {
            cx.vault
                .orders
                .retain(|o| !matches!(o, VOrder::Inspect { .. }));
            cx.vault.orders.push(VOrder::Inspect { id: i.id.clone() });
        }
    }

    /// Another pair was chosen: what was found of the last one goes.
    fn compare_anew(&mut self, cx: &mut Cx) {
        self.diff.clear();
        cx.vault.diff.clear();
        self.shapes.clear();
    }

    /// The two iterations chosen in Compare, the older first; the newer is
    /// `None` for the open document.
    fn compared<'a>(&self, ins: &'a Inspect) -> Option<(&'a str, Option<&'a str>)> {
        // The history lists the newest first.
        let from = self.from.filter(|&i| i < ins.history.len())?;
        let label = |i: usize| ins.history[i].label.as_str();
        // Row 0 of "With" is the open document; the rest are iterations.
        let to = self.to.and_then(|t| t.checked_sub(1));
        Some(match to.filter(|&t| t < ins.history.len()) {
            Some(to) => (label(from.max(to)), Some(label(from.min(to)))),
            None => (label(from), None),
        })
    }

    /// The revision of the row chosen in History, when it is one that a
    /// drawing has a paper of.
    fn paper_letter(&self) -> Option<&str> {
        self.item().filter(|i| i.kind == "drawing")?;
        let row = self.ins.as_ref()?.history.get(self.row?)?;
        let out = matches!(row.state, State::Released | State::Obsolete);
        let (letter, _) = kangal_vault::revision::split(&row.label)?;
        out.then_some(letter)
    }

    fn history_len(&self) -> usize {
        self.ins.as_ref().map_or(0, |i| i.history.len())
    }
    fn count(&self, f: impl Fn(&Inspect) -> usize) -> usize {
        self.ins.as_ref().map_or(0, f)
    }
}

fn doc_row_text(r: &TreeRow) -> String {
    let st = r.status.as_ref().map_or_else(
        || tr(Lang::En, "vault_not_in_vault").to_owned(),
        |s: &DocStatus| {
            let mut t = format!("{} {}", s.label, state_text(s.state));
            if let Some(u) = &s.lock {
                t.push_str(&format!(
                    ", {}",
                    if s.mine {
                        "checked out by you".to_owned()
                    } else {
                        format!("checked out by {u}")
                    }
                ));
            }
            t
        },
    );
    format!("{}{}  [{}]", r.name, if r.modified { " *" } else { "" }, st)
}

pub(crate) fn item_row_text(i: &ItemRow) -> String {
    let mut t = format!(
        "{}  {}  {}  {}",
        i.name,
        i.part_number.as_deref().unwrap_or("-"),
        i.label,
        state_text(i.state)
    );
    if let Some(u) = &i.lock {
        t.push_str(&format!(
            "  [checked out by {}]",
            if i.mine { "you" } else { u }
        ));
    }
    t
}

impl Command for VaultDialog {
    fn id(&self) -> &'static str {
        self.kind.id()
    }
    fn prompt(&self) -> &'static str {
        self.kind.prompt()
    }
    fn request(&self) -> Request {
        dialog_request()
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let b = &cx.vault;
        if self.kind.picks_item() || matches!(self.kind, Kind::Save | Kind::CheckIn | Kind::Undo) {
            if !b.open {
                return Err("err_no_vault");
            }
        }
        self.items = b.items.clone();
        self.folder = b.work_folder.clone();
        self.agents = b.agents_may_release;
        self.docs = b
            .tree
            .iter()
            .filter(|r| match self.kind {
                Kind::Save => r.status.is_none(),
                Kind::CheckIn | Kind::Undo => r.status.as_ref().is_some_and(|s| s.mine),
                _ => false,
            })
            .cloned()
            .collect();
        // The item of the active document, when it is one.
        let active_id = b
            .tree
            .iter()
            .find(|r| Some(r.doc) == b.active)
            .and_then(|r| r.status.as_ref())
            .map(|s| s.id.clone());
        if self.kind.picks_item() {
            self.chosen = active_id
                .and_then(|id| self.items.iter().position(|i| i.id == id))
                .or((!self.items.is_empty()).then_some(0));
            if self.kind.inspects() {
                self.inspect_chosen(cx);
            }
        }
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let list = |key, rows, selected| Field {
            key,
            value: FieldValue::List { rows, selected },
        };
        let edit = |key| Field {
            key,
            value: FieldValue::Edit,
        };
        let items = list("f_vd_items", self.items.len(), self.chosen);
        match self.kind {
            Kind::New | Kind::Open => vec![edit("f_vd_directory")],
            Kind::Save => vec![
                list("f_vd_docs", self.docs.len(), None),
                edit("f_vd_comment"),
                edit("f_vd_folder"),
            ],
            Kind::OpenItem => vec![
                items,
                Field {
                    key: "f_vd_rule",
                    value: FieldValue::Choice {
                        options: &Rule::KEYS,
                        selected: self.rule,
                    },
                },
                edit("f_vd_folder"),
            ],
            Kind::CheckOut | Kind::Revise => vec![items, edit("f_vd_folder")],
            Kind::CheckIn => vec![
                list("f_vd_docs", self.docs.len(), None),
                edit("f_vd_comment"),
                Field {
                    key: "f_vd_repin",
                    value: FieldValue::Bool(self.flag),
                },
            ],
            Kind::Undo => vec![list("f_vd_docs", self.docs.len(), None)],
            Kind::Promote => vec![
                items,
                list("f_vd_blockers", self.count(|i| i.blockers.len()), None),
                Field {
                    key: "f_vd_with_links",
                    value: FieldValue::Bool(self.flag),
                },
                Field {
                    key: "f_vd_agents",
                    value: FieldValue::Bool(self.agents),
                },
            ],
            Kind::Demote => vec![items],
            Kind::WhereUsed => vec![
                items,
                list("f_vd_used", self.count(|i| i.where_used.len()), None),
            ],
            Kind::Impact => vec![
                items,
                list("f_vd_impact", self.count(|i| i.impact.len()), None),
            ],
            Kind::History => vec![
                items,
                list("f_vd_history", self.history_len(), self.row),
                Field {
                    key: "f_vd_open_iteration",
                    value: FieldValue::Button {
                        enabled: self.row.is_some(),
                    },
                },
                Field {
                    key: "f_vd_promote_iteration",
                    value: FieldValue::Button {
                        enabled: self.row.is_some(),
                    },
                },
                Field {
                    key: "f_vd_paper",
                    value: FieldValue::Button {
                        enabled: self.paper_letter().is_some(),
                    },
                },
                edit("f_vd_folder"),
            ],
            Kind::Compare => {
                let mut out = vec![
                    items,
                    list("f_vd_from", self.history_len(), self.from),
                    list("f_vd_to", self.history_len() + 1, self.to),
                    Field {
                        key: "f_vd_compare",
                        value: FieldValue::Button {
                            enabled: self.from.is_some(),
                        },
                    },
                    list("f_vd_changes", self.diff.len(), None),
                ];
                out.extend(self.shapes.fields());
                out
            }
        }
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match key {
            "f_vd_directory" => self.directory.clone(),
            "f_vd_comment" => self.comment.clone(),
            "f_vd_folder" => self.folder.clone(),
            _ => self.shapes.text(key, lang).unwrap_or_default(),
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        match key {
            "f_vd_directory" => self.directory = text.to_owned(),
            "f_vd_comment" => self.comment = text.to_owned(),
            "f_vd_folder" => self.folder = text.to_owned(),
            _ => {}
        }
        Ok(())
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_vd_repin" | "f_vd_with_links", FieldValue::Bool(b)) => self.flag = b,
            ("f_vd_agents", FieldValue::Bool(b)) => self.agents = b,
            ("f_vd_rule", FieldValue::Choice { selected, .. }) => {
                self.rule = selected.min(Rule::ALL.len() - 1)
            }
            _ => self.shapes.set_field(key, value),
        }
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        let text = |t: String| ListRow {
            key: "",
            items: Vec::new(),
            text: Some(t),
        };
        match key {
            "f_vd_items" => return self.items.iter().map(|i| text(item_row_text(i))).collect(),
            "f_vd_docs" => return self.docs.iter().map(|r| text(doc_row_text(r))).collect(),
            "f_vd_changes" => return self.diff.iter().map(|c| text(change_text(c))).collect(),
            _ => {}
        }
        if let Some(rows) = self.shapes.rows(key) {
            return rows;
        }
        let Some(ins) = self.ins.as_ref() else {
            return Vec::new();
        };
        match key {
            "f_vd_blockers" => ins
                .blockers
                .iter()
                .map(|b| {
                    text(match (&b.label, b.state) {
                        (Some(l), Some(s)) => format!("{} {l}  [{}]", b.name, state_text(s)),
                        _ => format!("{}  [{}]", b.name, tr(Lang::En, "vault_not_in_vault")),
                    })
                })
                .collect(),
            "f_vd_used" => ins
                .where_used
                .iter()
                .map(|u| {
                    text(format!(
                        "{}  {}  [{}]  uses {}",
                        u.name,
                        u.label,
                        state_text(u.state),
                        u.pinned
                    ))
                })
                .collect(),
            "f_vd_impact" => ins
                .impact
                .iter()
                .map(|r| {
                    text(format!(
                        "{}{}  {}  [{}]",
                        "  ".repeat(r.depth - 1),
                        r.usage.name,
                        r.usage.label,
                        state_text(r.usage.state)
                    ))
                })
                .collect(),
            "f_vd_history" | "f_vd_from" => {
                ins.history.iter().map(|h| text(history_text(h))).collect()
            }
            "f_vd_to" => std::iter::once(text(tr(Lang::En, "vault_open_document").to_owned()))
                .chain(ins.history.iter().map(|h| text(history_text(h))))
                .collect(),
            _ => Vec::new(),
        }
    }

    fn list_columns(&self, key: &str, lang: Lang) -> Vec<String> {
        self.shapes.list_columns(key, lang)
    }

    fn scene(&self) -> Option<&Scene> {
        self.shapes.scene()
    }

    fn sheet_instead(&self) -> Option<&kangal_kernel::draw2d::Sheet> {
        self.shapes.sheet()
    }

    /// The colours of Compare are what its view says.
    fn paints_selection(&self) -> bool {
        self.shapes.scene().is_none()
    }

    fn sync(&mut self, cx: &mut Cx) {
        let id = self.item().map(|i| i.id.clone());
        self.ins = cx
            .vault
            .inspect
            .clone()
            .filter(|i| Some(&i.id) == id.as_ref());
        self.diff = cx.vault.diff.clone();
        if self.kind == Kind::Compare {
            self.shapes.sync(cx);
        }
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        match key {
            "f_vd_items" => {
                self.chosen = row.filter(|&i| i < self.items.len());
                self.row = None;
                self.from = None;
                self.to = None;
                self.ins = None;
                self.diff.clear();
                cx.vault.diff.clear();
                self.shapes.clear();
                if self.kind.inspects() {
                    self.inspect_chosen(cx);
                }
            }
            "f_vd_history" => self.row = row.filter(|&i| i < self.history_len()),
            "f_vd_from" => {
                self.from = row.filter(|&i| i < self.history_len());
                self.compare_anew(cx);
            }
            "f_vd_to" => {
                self.to = row.filter(|&i| i <= self.history_len());
                self.compare_anew(cx);
            }
            _ => self.shapes.select_row(key, row),
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        self.shapes.press(cx, key);
        let (Some(item), Some(ins)) = (self.item().cloned(), self.ins.clone()) else {
            return Ok(Flow::Continue);
        };
        match key {
            "f_vd_open_iteration" => {
                if let Some(h) = self.row.and_then(|r| ins.history.get(r)) {
                    cx.vault.orders.push(VOrder::OpenIteration {
                        id: item.id,
                        label: h.label.clone(),
                        folder: self.folder.trim().to_owned(),
                    });
                }
            }
            "f_vd_promote_iteration" => {
                if let Some(h) = self.row.and_then(|r| ins.history.get(r)) {
                    cx.vault.orders.push(VOrder::PromoteIteration {
                        id: item.id.clone(),
                        label: h.label.clone(),
                    });
                    self.inspect_chosen(cx);
                }
            }
            "f_vd_paper" => {
                if let Some(letter) = self.paper_letter() {
                    cx.vault.orders.push(VOrder::Paper {
                        id: item.id,
                        letter: Some(letter.to_owned()),
                    });
                }
            }
            "f_vd_compare" => {
                if let Some((from, to)) = self.compared(&ins) {
                    cx.vault.orders.push(VOrder::Compare {
                        id: item.id,
                        from: from.to_owned(),
                        to: to.map(str::to_owned),
                    });
                }
            }
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let folder = self.folder.trim().to_owned();
        let docs: Vec<_> = self.docs.iter().map(|r| r.doc).collect();
        match self.kind {
            Kind::New | Kind::Open => {
                if self.directory.trim().is_empty() {
                    return Err("err_vault_directory");
                }
                cx.vault.orders.push(VOrder::Attach {
                    directory: self.directory.trim().to_owned(),
                    create: self.kind == Kind::New,
                });
            }
            Kind::Save => {
                if !docs.is_empty() {
                    cx.vault.orders.push(VOrder::Save {
                        docs,
                        comment: self.comment.trim().to_owned(),
                        folder,
                    });
                }
            }
            Kind::CheckIn => {
                if !docs.is_empty() {
                    cx.vault.orders.push(VOrder::CheckIn {
                        docs,
                        comment: self.comment.trim().to_owned(),
                        repin: self.flag,
                    });
                }
            }
            Kind::Undo => {
                if !docs.is_empty() {
                    cx.vault.orders.push(VOrder::UndoCheckOut { docs });
                }
            }
            // Changing who may release is its own act: the OK that changes
            // it moves no revision (a Release cannot be taken back).
            Kind::Promote if self.agents != cx.vault.agents_may_release => {
                cx.vault.orders.push(VOrder::AgentsMayRelease(self.agents));
            }
            Kind::OpenItem | Kind::CheckOut | Kind::Revise | Kind::Promote | Kind::Demote => {
                // An empty selection does nothing, and is no error.
                if let Some(id) = self.item().map(|i| i.id.clone()) {
                    cx.vault.orders.push(match self.kind {
                        Kind::OpenItem => VOrder::OpenItem {
                            id,
                            rule: Rule::ALL[self.rule.min(2)],
                            folder,
                        },
                        Kind::CheckOut => VOrder::CheckOut { id, folder },
                        Kind::Revise => VOrder::Revise { id, folder },
                        Kind::Promote => VOrder::Promote {
                            id,
                            with_links: self.flag,
                        },
                        _ => VOrder::Demote { id },
                    });
                }
            }
            Kind::WhereUsed | Kind::Impact | Kind::History | Kind::Compare => {}
        }
        Ok(Flow::Finish)
    }
}

fn history_text(h: &crate::vault_bridge::HistoryRow) -> String {
    let mut t = format!(
        "{}  {}  {}  [{}]",
        h.label,
        h.author,
        h.date,
        state_text(h.state)
    );
    if let Some(a) = &h.agent {
        t.push_str(&format!("  (agent {a})"));
    }
    if !h.comment.is_empty() {
        t.push_str(&format!("  {}", h.comment));
    }
    t
}

fn change_text(c: &kangal_vault::Change) -> String {
    let what = tr(Lang::En, c.kind.key());
    if c.detail.is_empty() {
        format!("{what} {} {}", c.scope, c.name)
    } else {
        format!("{what} {} {}: {}", c.scope, c.name, c.detail)
    }
}
