// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Data dialogs that look over the whole vault (docs/design/vault.md):
//! Search, Baselines, Change Requests and Verify Vault. Like the dialogs of
//! `vault.rs` they show what the workspace put in `cx.vault` and leave their
//! orders there. Their buttons act at once; OK closes, making the baseline or
//! the request that was filled in.

use crate::command::{Command, Cx, Field, FieldValue, Flow, ListRow, Request};
use crate::commands::vault::item_row_text;
use crate::i18n::{tr, Lang};
use crate::vault_bridge::{ItemRow, VOrder};
use kangal_vault::{Baseline, ChangeOrder, ChangeState, Fault, Query, Rule, State};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stage {
    Search,
    Baselines,
    Changes,
    Verify,
}

/// The states a search can ask for; the first is any.
const STATES: [&str; 5] = [
    "vault_any_state",
    "vault_state_in_work",
    "vault_state_frozen",
    "vault_state_released",
    "vault_state_obsolete",
];

pub struct StageDialog {
    stage: Stage,
    query: Query,
    /// The query the list answers.
    asked: Query,
    /// What can be picked: what was found, or every item of the vault.
    items: Vec<ItemRow>,
    item: Option<usize>,
    baselines: Vec<Baseline>,
    changes: Vec<ChangeOrder>,
    /// The row picked in the list of baselines or change requests.
    record: Option<usize>,
    /// The items a new change request is about.
    affected: Vec<ItemRow>,
    name: String,
    comment: String,
    folder: String,
    verified: Option<(usize, Vec<Fault>)>,
}

fn row(text: String) -> ListRow {
    ListRow {
        key: "",
        items: Vec::new(),
        text: Some(text),
    }
}

fn edit(key: &'static str) -> Field {
    Field {
        key,
        value: FieldValue::Edit,
    }
}

fn button(key: &'static str, enabled: bool) -> Field {
    Field {
        key,
        value: FieldValue::Button { enabled },
    }
}

fn list(key: &'static str, rows: usize, selected: Option<usize>) -> Field {
    Field {
        key,
        value: FieldValue::List { rows, selected },
    }
}

fn change_state(s: ChangeState) -> &'static str {
    match s {
        ChangeState::Draft => "change_draft",
        ChangeState::Submitted => "change_submitted",
        ChangeState::Approved => "change_approved",
        ChangeState::Rejected => "change_rejected",
        ChangeState::Implemented => "change_implemented",
        ChangeState::Closed => "change_closed",
    }
}

fn baseline_text(b: &Baseline) -> String {
    let top = b
        .top()
        .map(|t| format!("{} {}", t.name, t.label))
        .unwrap_or_default();
    format!("{}  {top}  {}  {}", b.name, b.author, b.date)
}

impl StageDialog {
    pub fn new(stage: Stage) -> Self {
        StageDialog {
            stage,
            query: Query::default(),
            asked: Query::default(),
            items: Vec::new(),
            item: None,
            baselines: Vec::new(),
            changes: Vec::new(),
            record: None,
            affected: Vec::new(),
            name: String::new(),
            comment: String::new(),
            folder: String::new(),
            verified: None,
        }
    }

    fn chosen(&self) -> Option<&ItemRow> {
        self.items.get(self.item?)
    }

    fn baseline(&self) -> Option<&Baseline> {
        self.baselines.get(self.record?)
    }

    fn change(&self) -> Option<&ChangeOrder> {
        self.changes.get(self.record?)
    }

    fn contents(&self) -> Vec<String> {
        let Some(b) = self.baseline() else {
            return Vec::new();
        };
        let held = b.entries.iter().map(|e| format!("{} {}", e.name, e.label));
        let absent = tr(Lang::En, "vault_not_in_vault");
        let missing = b.missing.iter().map(|n| format!("{n}  [{absent}]"));
        held.chain(missing).collect()
    }

    /// What a change request says: its items, then the way it went.
    fn steps(&self) -> Vec<String> {
        let Some(c) = self.change() else {
            return Vec::new();
        };
        let mut out = vec![c.problem.clone()];
        out.extend(c.items.iter().map(|a| format!("{} {}", a.name, a.from)));
        out.extend(c.steps.iter().map(|s| {
            let mut t = format!(
                "{}  {}  {}",
                tr(Lang::En, change_state(s.state)),
                s.user,
                s.date
            );
            if let Some(a) = &s.agent {
                t.push_str(&format!("  (agent {a})"));
            }
            if !s.comment.is_empty() {
                t.push_str(&format!("  {}", s.comment));
            }
            t
        }));
        out.retain(|t| !t.is_empty());
        out
    }

    fn verdict(&self) -> Vec<String> {
        let Some((looked, faults)) = &self.verified else {
            return Vec::new();
        };
        if faults.is_empty() {
            let sound = tr(Lang::En, "vault_is_sound");
            return vec![sound.replace("{}", &looked.to_string())];
        }
        let text = |f: &Fault| {
            let (key, about) = f.text();
            format!("{}: {about}", tr(Lang::En, key))
        };
        faults.iter().map(text).collect()
    }
}

impl Command for StageDialog {
    fn id(&self) -> &'static str {
        match self.stage {
            Stage::Search => "vault_search",
            Stage::Baselines => "vault_baselines",
            Stage::Changes => "vault_changes",
            Stage::Verify => "vault_verify",
        }
    }

    fn prompt(&self) -> &'static str {
        match self.stage {
            Stage::Search => "prompt_vault_search",
            Stage::Baselines => "prompt_vault_baselines",
            Stage::Changes => "prompt_vault_changes",
            Stage::Verify => "prompt_vault_verify",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if !cx.vault.open {
            return Err("err_no_vault");
        }
        self.items = cx.vault.items.clone();
        self.baselines = cx.vault.baselines.clone();
        self.changes = cx.vault.changes.clone();
        let b = &cx.vault;
        // The item of the active document, when it is one.
        let active = b.tree.iter().find(|r| Some(r.doc) == b.active);
        let id = active.and_then(|r| Some(&r.status.as_ref()?.id));
        self.item = self.items.iter().position(|i| Some(&i.id) == id);
        if self.stage == Stage::Verify {
            cx.vault.orders.push(VOrder::Verify);
        }
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let items = |key| list(key, self.items.len(), self.item);
        let picked = self.item.is_some();
        match self.stage {
            Stage::Search => vec![
                edit("f_vs_words"),
                Field {
                    key: "f_vs_state",
                    value: FieldValue::Choice {
                        options: &STATES,
                        selected: self.query.state.map_or(0, |s| s as usize + 1),
                    },
                },
                edit("f_vs_author"),
                edit("f_vs_from"),
                edit("f_vs_to"),
                items("f_vs_found"),
                button("f_vs_open", picked),
                button("f_vs_check_out", picked),
                edit("f_vd_folder"),
            ],
            Stage::Baselines => vec![
                list("f_vs_baselines", self.baselines.len(), self.record),
                list("f_vs_contents", self.contents().len(), None),
                button("f_vs_open", self.record.is_some()),
                edit("f_vd_folder"),
                items("f_vs_item"),
                edit("f_vs_name"),
                edit("f_vd_comment"),
            ],
            Stage::Changes => {
                let state = self.change().map(ChangeOrder::state);
                vec![
                    list("f_vs_changes", self.changes.len(), self.record),
                    list("f_vs_steps", self.steps().len(), None),
                    button("f_vs_move", state.is_some_and(|s| s.next().is_some())),
                    button("f_vs_reject", state == Some(ChangeState::Submitted)),
                    items("f_vs_item"),
                    button("f_vs_add", picked),
                    list("f_vs_affected", self.affected.len(), None),
                    edit("f_vs_name"),
                    edit("f_vd_comment"),
                ]
            }
            Stage::Verify => vec![list("f_vs_faults", self.verdict().len(), None)],
        }
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        match key {
            "f_vs_words" => self.query.text.clone(),
            "f_vs_author" => self.query.author.clone(),
            "f_vs_from" => self.query.from.clone(),
            "f_vs_to" => self.query.to.clone(),
            "f_vs_name" => self.name.clone(),
            "f_vd_comment" => self.comment.clone(),
            "f_vd_folder" => self.folder.clone(),
            _ => String::new(),
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        let place = match key {
            "f_vs_words" => &mut self.query.text,
            "f_vs_author" => &mut self.query.author,
            "f_vs_from" => &mut self.query.from,
            "f_vs_to" => &mut self.query.to,
            "f_vs_name" => &mut self.name,
            "f_vd_comment" => &mut self.comment,
            "f_vd_folder" => &mut self.folder,
            _ => return Ok(()),
        };
        *place = text.to_owned();
        Ok(())
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let ("f_vs_state", FieldValue::Choice { selected, .. }) = (key, value) {
            self.query.state = match selected {
                1 => Some(State::InWork),
                2 => Some(State::Frozen),
                3 => Some(State::Released),
                4 => Some(State::Obsolete),
                _ => None,
            };
        }
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        let texts: Vec<String> = match key {
            "f_vs_found" | "f_vs_item" => self.items.iter().map(item_row_text).collect(),
            "f_vs_affected" => self.affected.iter().map(item_row_text).collect(),
            "f_vs_baselines" => self.baselines.iter().map(baseline_text).collect(),
            "f_vs_contents" => self.contents(),
            "f_vs_changes" => {
                let text = |c: &ChangeOrder| {
                    let state = tr(Lang::En, change_state(c.state()));
                    format!("{}  [{state}]  {}", c.name, c.problem)
                };
                self.changes.iter().map(text).collect()
            }
            "f_vs_steps" => self.steps(),
            "f_vs_faults" => self.verdict(),
            _ => Vec::new(),
        };
        texts.into_iter().map(row).collect()
    }

    /// Takes over what the workspace answered, and asks again when the
    /// search changed.
    fn sync(&mut self, cx: &mut Cx) {
        match self.stage {
            Stage::Search => {
                if self.query != self.asked {
                    self.asked = self.query.clone();
                    let orders = &mut cx.vault.orders;
                    orders.retain(|o| !matches!(o, VOrder::Search(_)));
                    orders.push(VOrder::Search(self.query.clone()));
                }
                if self.items != cx.vault.found {
                    let id = self.chosen().map(|i| i.id.clone());
                    self.items = cx.vault.found.clone();
                    self.item = self.items.iter().position(|i| Some(&i.id) == id.as_ref());
                }
            }
            Stage::Baselines => {
                if self.baselines != cx.vault.baselines {
                    self.baselines = cx.vault.baselines.clone();
                    self.record = None;
                }
            }
            Stage::Changes => {
                if self.changes != cx.vault.changes {
                    // The one moved comes to the top: it stays picked.
                    let name = self.change().map(|c| c.name.clone());
                    self.changes = cx.vault.changes.clone();
                    self.record = self
                        .changes
                        .iter()
                        .position(|c| Some(&c.name) == name.as_ref());
                }
            }
            Stage::Verify => self.verified = cx.vault.verified.clone(),
        }
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        match key {
            "f_vs_found" | "f_vs_item" => self.item = row.filter(|&i| i < self.items.len()),
            "f_vs_baselines" => self.record = row.filter(|&i| i < self.baselines.len()),
            "f_vs_changes" => self.record = row.filter(|&i| i < self.changes.len()),
            _ => {}
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        let folder = self.folder.trim().to_owned();
        let order = match key {
            "f_vs_open" if self.stage == Stage::Baselines => {
                let name = self.baseline().map(|b| b.name.clone());
                name.map(|name| VOrder::OpenBaseline { name, folder })
            }
            "f_vs_open" => self.chosen().map(|i| VOrder::OpenItem {
                id: i.id.clone(),
                rule: Rule::Latest,
                folder,
            }),
            "f_vs_check_out" => self.chosen().map(|i| VOrder::CheckOut {
                id: i.id.clone(),
                folder,
            }),
            "f_vs_add" => {
                if let Some(i) = self.chosen().cloned() {
                    if !self.affected.iter().any(|a| a.id == i.id) {
                        self.affected.push(i);
                    }
                }
                None
            }
            "f_vs_move" | "f_vs_reject" => self.change().map(|c| VOrder::MoveChange {
                name: c.name.clone(),
                reject: key == "f_vs_reject",
                comment: self.comment.trim().to_owned(),
            }),
            _ => None,
        };
        // Opening a document puts another one in front: the dialog, which
        // belongs to this one, is done.
        let opens = key == "f_vs_open" || key == "f_vs_check_out";
        let done = opens && order.is_some();
        cx.vault.orders.extend(order);
        Ok(if done { Flow::Finish } else { Flow::Continue })
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let name = self.name.trim().to_owned();
        let comment = self.comment.trim().to_owned();
        match self.stage {
            // No name: nothing new was filled in, the dialog only closes.
            _ if name.is_empty() => {}
            Stage::Baselines => {
                let id = self.chosen().ok_or("err_vault_no_item")?.id.clone();
                cx.vault.orders.push(VOrder::Baseline { id, name, comment });
            }
            Stage::Changes => {
                if self.affected.is_empty() {
                    return Err("err_vault_no_item");
                }
                cx.vault.orders.push(VOrder::RequestChange {
                    name,
                    problem: comment,
                    ids: self.affected.iter().map(|i| i.id.clone()).collect(),
                });
            }
            Stage::Search | Stage::Verify => {}
        }
        Ok(Flow::Finish)
    }
}
