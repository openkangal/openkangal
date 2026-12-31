// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Parameters and Relations nodes of the specification tree
//! (docs/design/parameters.md §8): after the origin planes, each shown when it
//! is not empty. A user parameter shows `name = value`, a relation `target =
//! formula`; a double-click opens the Formula dialog on it, the contextual
//! menu has Edit, Rename (the dialog's Name row) and Delete. Everything is
//! read from and reported to the session.

use super::App;
use eframe::egui::{self, RichText};
use kangal_core::doc::FeatureId;
use kangal_core::i18n::tr;
use kangal_core::params::{ParamId, ParamRef};
use kangal_core::session::Session;

/// Marks the tree row of a folder of parameters; no feature id and no group
/// (`organisation::group_row`) has it.
const FOLDER_BIT: u64 = 1 << 58;

/// The parameter whose folder the tree row `row` is.
pub(super) fn folder_of_row(row: FeatureId) -> Option<ParamNode> {
    let id = row.0 & !FOLDER_BIT;
    (row.0 >> 57 == 2).then_some(ParamNode::Folder(ParamId(id)))
}

/// A row of the parameter part of the tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ParamNode {
    /// The Parameters node.
    Parameters,
    /// The Relations node.
    Relations,
    /// A folder of user parameters, by one parameter in it.
    Folder(ParamId),
    User(ParamId),
    Relation(ParamId),
    Table(ParamId),
    Rule(ParamId),
    Check(ParamId),
}

impl ParamNode {
    /// The key the tree keeps a node's collapsed state under: ids no
    /// feature ever has.
    pub(super) fn folder_key(self) -> Option<Option<FeatureId>> {
        match self {
            ParamNode::Parameters => Some(Some(FeatureId(u64::MAX))),
            ParamNode::Relations => Some(Some(FeatureId(u64::MAX - 1))),
            ParamNode::Folder(id) => Some(Some(FeatureId(FOLDER_BIT | id.0))),
            _ => None,
        }
    }
}

/// The parameter rows with their depth below the part node: the
/// Parameters node with the user parameters, the Relations node with the
/// relations; a node with nothing under it is not shown.
pub(super) fn rows(s: &Session) -> Vec<(ParamNode, usize)> {
    let table = &s.cx.doc.state.parameters;
    let mut out = Vec::new();
    if !table.user.is_empty() {
        out.push((ParamNode::Parameters, 1));
        // The important ones on top, then folder by folder.
        let mut folder = "";
        for p in table.in_order() {
            let own = if p.shown { "" } else { p.folder.as_str() };
            if own != folder {
                out.push((ParamNode::Folder(p.id), 2));
                folder = own;
            }
            out.push((ParamNode::User(p.id), 2 + usize::from(!own.is_empty())));
        }
    }
    let knowledge = !(table.tables.is_empty() && table.rules.is_empty() && table.checks.is_empty());
    if !table.relations.is_empty() || knowledge {
        out.push((ParamNode::Relations, 1));
        out.extend(
            table
                .relations
                .iter()
                .map(|r| (ParamNode::Relation(r.id), 2)),
        );
        out.extend(table.tables.iter().map(|t| (ParamNode::Table(t.id), 2)));
        out.extend(table.rules.iter().map(|r| (ParamNode::Rule(r.id), 2)));
        out.extend(table.checks.iter().map(|c| (ParamNode::Check(c.id), 2)));
    }
    out
}

/// A node's text: the node names, `name = value` (`= formula` when one
/// drives it), `target = formula`.
pub(super) fn text(s: &Session, node: ParamNode) -> String {
    let doc = &s.cx.doc;
    let table = &doc.state.parameters;
    match node {
        ParamNode::Parameters => tr(s.lang, "tree_parameters").to_owned(),
        ParamNode::Relations => tr(s.lang, "tree_relations").to_owned(),
        ParamNode::Folder(id) => match table.user(id) {
            Some(p) => p.folder.clone(),
            None => String::new(),
        },
        ParamNode::User(id) => match table.user(id) {
            Some(p) => format!("{} = {}", p.name, s.held_text(&ParamRef::User(id))),
            None => String::new(),
        },
        ParamNode::Relation(id) => match table.relation(id) {
            Some(r) => format!(
                "{} = {}",
                doc.param_label(&r.target),
                doc.formula_text(&r.formula)
            ),
            None => String::new(),
        },
        ParamNode::Table(id) => match doc.design_table(id) {
            Some(t) => format!(
                "{} (configuration {} of {})",
                t.name,
                doc.table_row(id).unwrap_or(0),
                t.rows.len()
            ),
            None => String::new(),
        },
        ParamNode::Rule(id) => match table.rules.iter().find(|r| r.id == id) {
            Some(r) => r.name.clone(),
            None => String::new(),
        },
        ParamNode::Check(id) => match table.checks.iter().find(|c| c.id == id) {
            Some(c) => format!("{}: {}", c.name, doc.knowledge_text(id)),
            None => String::new(),
        },
    }
}

impl App {
    /// One row of the parameter part of the tree.
    pub(super) fn param_row(&mut self, ui: &mut egui::Ui, node: ParamNode, text_size: f32) {
        let lang = self.session.lang;
        let errors = self.session.cx.doc.relation_errors();
        let error = match node {
            ParamNode::Relation(id) | ParamNode::Table(id) | ParamNode::Rule(id) => {
                errors.iter().find(|e| e.0 == id).map(|e| e.1.text(lang))
            }
            ParamNode::Check(id) => {
                let results = self.session.cx.doc.check_results();
                results
                    .into_iter()
                    .find(|r| r.0 == id)
                    .and_then(|r| match r.1 {
                        Ok(true) => None,
                        Ok(false) => Some(tr(lang, "check_violated").to_owned()),
                        Err(e) => Some(e.text(lang)),
                    })
            }
            ParamNode::User(id) => self
                .session
                .cx
                .doc
                .state
                .parameters
                .relation_of(&ParamRef::User(id))
                .and_then(|r| errors.iter().find(|e| e.0 == r.id))
                .map(|e| e.1.text(lang)),
            _ => None,
        };
        let icon = match node {
            ParamNode::Parameters | ParamNode::Folder(_) => crate::tree_icons::PARAMETERS,
            ParamNode::User(_) => crate::tree_icons::PARAMETER,
            ParamNode::Relations | ParamNode::Relation(_) => crate::tree_icons::RELATION,
            ParamNode::Table(_) => "know_design_table",
            ParamNode::Rule(_) => "know_rule",
            ParamNode::Check(_) => "know_check",
        };
        let marks = crate::tree_icons::Marks {
            failed: error.is_some(),
            ..Default::default()
        };
        let name = self.fitted(ui, &text(&self.session, node), text_size);
        let mut label = RichText::new(&name.text).size(text_size);
        if let Some(c) = self.tree_text_color() {
            label = label.color(c);
        }
        if error.is_some() {
            label = label.color(crate::tree_icons::failed_text(self.tree_is_dark(ui)));
        }
        let atom = egui::Atom::paint(egui::vec2(text_size, text_size), move |ui, args| {
            let fg = ui.visuals().text_color();
            crate::tree_icons::paint(ui.painter(), args.rect, icon, fg, marks);
        });
        let resp = name.told(ui.add(egui::Button::selectable(false, (atom, label))));
        if let ParamNode::User(id) = node {
            let source = kangal_core::artisan_workbench::Source::Parameter(ParamRef::User(id));
            self.carry_from(&resp, source);
        }
        let resp = match &error {
            Some(e) => resp.on_hover_text(e),
            None => resp,
        };
        let target = match node {
            ParamNode::User(id) => Some(ParamRef::User(id)),
            ParamNode::Relation(id) => self
                .session
                .cx
                .doc
                .state
                .parameters
                .relation(id)
                .map(|r| r.target.clone()),
            _ => None,
        };
        let knowledge = match node {
            ParamNode::Table(id) | ParamNode::Rule(id) | ParamNode::Check(id) => Some(id),
            _ => None,
        };
        if resp.double_clicked() || resp.triple_clicked() {
            if let Some(id) = knowledge {
                self.session.edit_knowledge(id);
            }
            match &target {
                Some(t) => {
                    self.session.edit_parameter(t);
                }
                None if knowledge.is_none() => {
                    self.session.run("formula");
                }
                None => {}
            }
        }
        let id = match node {
            ParamNode::User(id) | ParamNode::Relation(id) => Some(id),
            ParamNode::Table(id) | ParamNode::Rule(id) | ParamNode::Check(id) => Some(id),
            _ => None,
        };
        resp.context_menu(|ui| {
            if ui.button(tr(lang, "definition")).clicked() {
                match (&target, knowledge) {
                    (_, Some(id)) => self.session.edit_knowledge(id),
                    (Some(t), None) => self.session.edit_parameter(t),
                    (None, None) => self.session.run("formula"),
                };
                ui.close();
            }
            if let (ParamNode::User(_), Some(t)) = (node, &target) {
                if ui.button(tr(lang, "rename")).clicked() {
                    self.session.edit_parameter(t);
                    self.session.cx.field_focus = Some("f_fx_name");
                    ui.close();
                }
            }
            if let (ParamNode::Relation(_), Some(t)) = (node, &target) {
                if ui.button(tr(lang, "rename")).clicked() {
                    self.session.edit_parameter(t);
                    self.session.set_more_open(true);
                    self.session.cx.field_focus = Some("f_fx_relation");
                    ui.close();
                }
            }
            if let Some(id) = id {
                if ui.button(tr(lang, "delete")).clicked() {
                    let _ = self.session.ask_delete_parameter(id);
                    ui.close();
                }
            }
        });
    }
}
