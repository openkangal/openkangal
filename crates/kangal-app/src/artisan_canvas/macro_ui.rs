// SPDX-License-Identifier: AGPL-3.0-or-later
//! The window of a Macro block (docs/design/artisan-core.md, "Macro"): its
//! inputs, its outputs and its text, with a mistake said at its line while it
//! is typed. The graph gets it with one button, not letter by letter.

use super::*;
use kangal_core::artisan::engine::{Node, Value};
use kangal_core::artisan_macro::{check, of_node, EXAMPLES, INPUTS, MACRO, OUTPUTS, TEXT};

/// The open window: what is typed in it.
#[derive(Debug)]
pub(super) struct Script {
    node: NodeId,
    inputs: String,
    outputs: String,
    text: String,
    /// The line the cursor is on, from 1.
    line: usize,
    /// What is wrong with it as it stands.
    wrong: Option<String>,
}

impl Script {
    fn of(node: &Node) -> Script {
        let [inputs, outputs, text] = of_node(node).map(str::to_owned);
        let mut out = Script {
            node: node.id,
            inputs,
            outputs,
            text,
            line: 1,
            wrong: None,
        };
        out.look();
        out
    }

    fn look(&mut self) {
        self.wrong = check(&self.inputs, &self.outputs, &self.text).err();
    }

    /// Does the block have it so already?
    fn is_in(&self, node: &Node) -> bool {
        of_node(node) == [&self.inputs, &self.outputs, &self.text]
    }

    fn edits(&self) -> Vec<ArtisanEdit> {
        let all = [
            (INPUTS, &self.inputs),
            (OUTPUTS, &self.outputs),
            (TEXT, &self.text),
        ];
        let set = |(name, text): (&str, &String)| ArtisanEdit::SetOption {
            node: self.node,
            name: name.to_owned(),
            value: Value::Text(text.clone()),
        };
        all.map(set).to_vec()
    }
}

/// Whether `node` has a macro to write.
pub(super) fn has_macro(node: &Node) -> bool {
    node.ty == MACRO
}

impl ArtisanCanvas {
    pub(super) fn open_macro(&mut self, graph: &GraphDoc, node: NodeId) {
        let own = graph.graph.node(node).filter(|n| has_macro(n));
        self.script = own.map(Script::of);
    }

    /// The window, while it is open.
    pub(super) fn show_macro(
        &mut self,
        ui: &egui::Ui,
        session: &Session,
        graph: &GraphDoc,
        batches: &mut Vec<Vec<ArtisanEdit>>,
    ) {
        if let Some(node) = self.bufs.script.take() {
            self.open_macro(graph, node);
        }
        let Some(script) = &mut self.script else {
            return;
        };
        let own = graph.graph.node(script.node).filter(|n| has_macro(n));
        let Some(own) = own else {
            self.script = None;
            return;
        };
        let lang = session.lang;
        let (mut open, mut done) = (true, false);
        egui::Window::new(tr(lang, "mac_title"))
            .id(egui::Id::unique("artisan_macro"))
            .open(&mut open)
            .default_size([560.0, 420.0])
            .default_pos(self.rect.left_top() + egui::vec2(60.0, 40.0))
            .show(ui.ctx(), |ui| {
                let mut changed = starts(ui, session, script);
                changed |= ports(ui, lang, script);
                changed |= text(ui, script);
                if changed {
                    script.look();
                }
                done = foot(ui, lang, script, own);
            });
        if done {
            batches.push(script.edits());
        }
        if !open {
            self.script = None;
        }
    }
}

/// The macros to start from: the examples, those of the part, the user's.
/// True when one was taken.
fn starts(ui: &mut egui::Ui, session: &Session, script: &mut Script) -> bool {
    let lang = session.lang;
    let mut taken = false;
    ui.menu_button(tr(lang, "mac_start"), |ui| {
        for e in EXAMPLES {
            if ui.button(e.name).clicked() {
                script.inputs = e.inputs.to_owned();
                script.outputs = e.outputs.to_owned();
                script.text = e.text.to_owned();
                taken = true;
                ui.close();
            }
        }
        let of_part = session.cx.doc.state.macros.iter();
        let of_part = of_part.map(|m| (&m.name, &m.text));
        let own = session.interface().macros().iter();
        let kept: Vec<_> = of_part.chain(own.map(|m| (&m.name, &m.text))).collect();
        if kept.is_empty() {
            return;
        }
        ui.separator();
        ui.weak(tr(lang, "mac_kept"));
        for (name, text) in kept {
            if ui.button(name).clicked() {
                script.text.clone_from(text);
                taken = true;
                ui.close();
            }
        }
    });
    taken
}

/// The lines of the inputs and outputs. True when one was changed.
fn ports(ui: &mut egui::Ui, lang: Lang, script: &mut Script) -> bool {
    let mut changed = false;
    egui::Grid::new("artisan_macro_ports")
        .num_columns(2)
        .show(ui, |ui| {
            let rows = [
                ("mac_inputs", "mac_inputs_tip", &mut script.inputs),
                ("mac_outputs", "mac_outputs_tip", &mut script.outputs),
            ];
            for (name, tip, text) in rows {
                let label = ui.label(tr(lang, name)).on_hover_text(tr(lang, tip));
                let line = egui::TextEdit::singleline(text).code_editor();
                let line = ui.add(line.desired_width(f32::INFINITY));
                let line = line.labelled_by(label.id).on_hover_text(tr(lang, tip));
                changed |= line.changed();
                ui.end_row();
            }
        });
    changed
}

/// The macro itself. True when it was changed.
fn text(ui: &mut egui::Ui, script: &mut Script) -> bool {
    let room = (ui.available_height() - 64.0).max(120.0);
    let area = egui::ScrollArea::both()
        .id_salt("artisan_macro_text")
        .max_height(room)
        .show(ui, |ui| {
            let area = egui::TextEdit::multiline(&mut script.text).code_editor();
            area.desired_width(f32::INFINITY).desired_rows(14).show(ui)
        });
    if let Some(range) = area.inner.cursor_range {
        let before = script.text.chars().take(range.primary.index.0);
        script.line = 1 + before.filter(|c| *c == '\n').count();
    }
    area.inner.response.response.changed()
}

/// What is wrong, the line of the cursor, and the button. True when the
/// graph is to have the macro.
fn foot(ui: &mut egui::Ui, lang: Lang, script: &Script, node: &Node) -> bool {
    match &script.wrong {
        Some(why) => {
            let dark = ui.visuals().dark_mode;
            ui.colored_label(crate::tree_icons::failed_text(dark), why);
        }
        None => {
            ui.weak(tr(lang, "mac_right"));
        }
    }
    let ready = script.wrong.is_none() && !script.is_in(node);
    let mut done = false;
    ui.horizontal(|ui| {
        let button = egui::Button::new(tr(lang, "mac_use"));
        done = ui.add_enabled(ready, button).clicked();
        ui.weak(tr(lang, "mac_line").replacen("{}", &script.line.to_string(), 1));
    });
    done
}
