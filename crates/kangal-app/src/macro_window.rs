// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tools > Macros... (docs/design/macros.md): the user's macros as text,
//! with the mistake at its line, and their runs: all at once, line by line,
//! with the values they ask for. What a macro does is `kangal_macro::Run`.

use super::App;
use eframe::egui::{self, RichText};
use kangal_core::i18n::tr;
use kangal_core::interface::macros::SLOTS;
use kangal_core::plugin_script::ScriptCall;
use kangal_core::workspace::DocumentKind;
use kangal_macro::{Progress, Question, Run, Waits};
use kangal_script::Value;

/// How much of a run is done in one frame.
const SLICE: u64 = 3000;

#[derive(Default)]
pub(super) struct MacroDesk {
    open: bool,
    /// The macro shown, by the command that runs it.
    chosen: Option<&'static str>,
    /// The macro of the open part that is shown instead, by its name.
    of_part: Option<String>,
    /// A macro of the part waits for that, to do this then.
    asks_trust: Option<Trusted>,
    /// The line the cursor is on, from 1.
    cursor: u32,
    run: Option<Run>,
    /// It goes on by itself, without waiting for Next Line.
    going: bool,
    /// The questions that are open, with what is typed.
    asked: Vec<(Question, String)>,
    /// What the last action said.
    note: String,
}

/// What is done with a macro of a part once the user has agreed to it. A
/// copy needs it as a run does: among the user's own nothing asks any more.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Trusted {
    Start { by_line: bool },
    KeepForMe,
}

impl MacroDesk {
    /// Closed as by its cross; a run goes on.
    pub(super) fn close(&mut self) {
        self.open = false;
    }

    /// The generator the run waits for, by name, with what it says.
    pub(super) fn waits(&self) -> Option<(String, Waits)> {
        let run = self.run.as_ref()?;
        Some((run.name().to_owned(), run.waits_for()?))
    }

    /// Does `then` have to wait until the user agrees to the text shown,
    /// unless they have (`agreed`)? The window asks for it.
    fn waits_for_trust(&mut self, agreed: bool, then: Trusted) -> bool {
        let waits = self.of_part.is_some() && !agreed;
        self.asks_trust = waits.then_some(then);
        waits
    }
}

/// What a button of the window asks for; done once everything is drawn.
enum Asked {
    Start { by_line: bool },
    Answered,
    NextLine,
    GoOn,
    Stop,
    AskForValue,
    Trust(Trusted),
    KeepInPart,
    KeepForMe,
    TakeOut,
}

impl App {
    /// Once a frame: opens the window when it was asked for, starts the
    /// macro a button or shortcut called, and goes on with a run.
    pub(super) fn macro_work(&mut self, ctx: &egui::Context) {
        if let Some(id) = self.session.interface_mut().take_macro_window() {
            self.macros.open = true;
            if id.is_some() {
                self.macros.chosen = id;
                self.macros.of_part = None;
            }
        }
        if let Some(id) = self.session.interface_mut().take_macro_call() {
            self.macros.open = true;
            self.macros.chosen = Some(id);
            self.macros.of_part = None;
            self.start_macro(false);
        }
        if let Some(call) = self.session.cx.script.take() {
            self.start_plugin(&call);
        }
        if self.macros.run.is_some() && self.macros.going {
            self.macro_slice();
            ctx.request_repaint();
        }
        self.generator_window(ctx);
        self.macro_window(ctx);
    }

    /// The name and text of the macro the window shows.
    fn shown_macro(&self) -> Option<(String, String)> {
        if let Some(name) = &self.macros.of_part {
            let m = self.session.kept_macro(name)?;
            return Some((m.name.clone(), m.text.clone()));
        }
        let m = self.session.interface().macro_of(self.macros.chosen?)?;
        Some((m.name.clone(), m.text.clone()))
    }

    fn start_macro(&mut self, by_line: bool) {
        if self.generator_works() {
            return;
        }
        let Some((name, text)) = self.shown_macro() else {
            return;
        };
        let start = Trusted::Start { by_line };
        let agreed = self.session.interface().trusts_macro(&text);
        if self.macros.waits_for_trust(agreed, start) {
            return;
        }
        let lang = self.session.lang;
        if !self.session.has_document() {
            self.macros.note = tr(lang, "mw_no_document").to_owned();
            return;
        }
        if let Some(mut old) = self.macros.run.take() {
            old.stop(&mut self.session);
        }
        match Run::new(&self.session, &name, &text) {
            Ok(mut run) => {
                run.set_by_line(by_line);
                self.macros.going = !by_line;
                self.macros.run = Some(run);
                self.macros.note.clear();
                self.take_questions();
                if self.macros.asked.is_empty() && by_line {
                    self.macro_slice();
                }
            }
            Err(e) => self.macros.note = e.to_string(),
        }
    }

    /// The script of a plugin's command runs as a macro does; what went wrong
    /// stands in the status bar.
    fn start_plugin(&mut self, call: &ScriptCall) {
        if self.generator_works() {
            return;
        }
        if let Some(mut old) = self.macros.run.take() {
            old.stop(&mut self.session);
        }
        match Run::of_plugin(&self.session, call) {
            Ok(mut run) => {
                run.be_polite();
                self.macros.run = Some(run);
                self.macros.going = true;
                self.take_questions();
                // It asks in this window.
                self.macros.open |= !self.macros.asked.is_empty();
            }
            Err(e) => {
                let text = format!("{}: {e}", call.name);
                self.session.set_status_message(text, false);
            }
        }
    }

    /// One run at a time: another one does not end a generator unasked.
    fn generator_works(&mut self) -> bool {
        let works = self.macros.waits().is_some();
        if works {
            let text = tr(self.session.lang, "gen_busy").to_owned();
            self.session.set_status_message(text, false);
        }
        works
    }

    pub(super) fn stop_generator(&mut self) {
        if let Some(run) = &mut self.macros.run {
            run.stop(&mut self.session);
        }
        self.macros.going = false;
    }

    /// The open questions of the run, with their first values typed in.
    fn take_questions(&mut self) {
        let open = self.macros.run.as_ref().map(Run::open_questions);
        let typed = |q: Question| {
            let text = q.value.written(&|_| String::new());
            (q, text)
        };
        self.macros.asked = open.unwrap_or_default().into_iter().map(typed).collect();
        if !self.macros.asked.is_empty() {
            self.macros.going = false;
        }
    }

    /// The typed answers go to the run, or a note says which is none.
    fn answer_questions(&mut self) {
        let style = self.session.number_format().style;
        let mut answers = Vec::new();
        for (q, text) in &self.macros.asked {
            let answer = match &q.value {
                Value::Number(_) => {
                    let n = style.plain_number(text).trim().parse::<f64>().ok();
                    n.filter(|n| n.is_finite())
                        .map_or(Value::Nil, Value::Number)
                }
                Value::Bool(_) => Value::Bool(text == "true"),
                _ => Value::from(text.as_str()),
            };
            if let Some(why) = q.refusal(&answer) {
                self.macros.note = why;
                return;
            }
            answers.push((q.text.clone(), answer));
        }
        if let Some(run) = &mut self.macros.run {
            for (question, answer) in answers {
                run.answer(&question, answer);
            }
        }
        self.macros.asked.clear();
        self.macros.note.clear();
        self.macros.going = true;
    }

    /// Goes on with the run for one slice, or to the next line.
    fn macro_slice(&mut self) {
        let Some(mut run) = self.macros.run.take() else {
            return;
        };
        let lang = self.session.lang;
        let progress = run.advance(&mut self.session, SLICE);
        self.macros.going &= progress == Progress::Running;
        self.macros.note = match &progress {
            Progress::Running => tr(lang, "mw_running").to_owned(),
            Progress::Paused(line) => tr(lang, "mw_at_line").replace("{}", &line.to_string()),
            Progress::Asking => String::new(),
            Progress::Done => tr(lang, "mw_done").to_owned(),
            Progress::Failed(e) => e.to_string(),
        };
        // An ended run stays for what it printed.
        self.macros.run = Some(run);
        if progress == Progress::Asking {
            self.take_questions();
        }
    }

    fn macro_window(&mut self, ctx: &egui::Context) {
        if !self.macros.open {
            return;
        }
        let lang = self.session.lang;
        let view = self.viewport.rect();
        let mut open = true;
        let mut asked = None;
        egui::Window::new(tr(lang, "macro_window_title"))
            .id(egui::Id::unique("macro_window"))
            .open(&mut open)
            .collapsible(true)
            .resizable(true)
            .default_size([680.0, 440.0])
            .default_pos(view.left_top() + egui::vec2(80.0, 50.0))
            .show(ctx, |ui| {
                egui::Panel::left("macro_list")
                    .default_size(150.0)
                    .show(ui, |ui| self.macro_list(ui));
                asked = self.macro_text(ui);
            });
        self.macros.open = open;
        match asked {
            Some(Asked::Start { by_line }) => self.start_macro(by_line),
            Some(Asked::Answered) => self.answer_questions(),
            Some(Asked::NextLine) => self.macro_slice(),
            Some(Asked::GoOn) => {
                if let Some(run) = &mut self.macros.run {
                    run.set_by_line(false);
                    self.macros.going = true;
                }
            }
            Some(Asked::Stop) => {
                if let Some(run) = &mut self.macros.run {
                    run.stop(&mut self.session);
                }
                self.macros.asked.clear();
                self.macros.going = false;
            }
            Some(Asked::AskForValue) => self.ask_for_value(),
            Some(Asked::Trust(then)) => {
                if let Some((_, text)) = self.shown_macro() {
                    self.session.interface_mut().trust_macro(&text);
                }
                match then {
                    Trusted::Start { by_line } => self.start_macro(by_line),
                    Trusted::KeepForMe => self.copy_to_mine(),
                }
            }
            Some(Asked::KeepInPart) => {
                if let Some((name, text)) = self.shown_macro() {
                    // The user's own: it need not be asked for again.
                    self.session.interface_mut().trust_macro(&text);
                    self.keep_macro(&name, Some(&text));
                }
            }
            Some(Asked::KeepForMe) => self.copy_to_mine(),
            Some(Asked::TakeOut) => {
                if let Some(name) = self.macros.of_part.take() {
                    self.keep_macro(&name, None);
                }
            }
            None => {}
        }
    }

    /// The macro shown, one of the part, becomes one of the user's own.
    fn copy_to_mine(&mut self) {
        let Some((name, text)) = self.shown_macro() else {
            return;
        };
        let agreed = self.session.interface().trusts_macro(&text);
        if self.macros.waits_for_trust(agreed, Trusted::KeepForMe) {
            return;
        }
        match self.session.interface_mut().add_macro(&name, &text) {
            Some(id) => {
                self.macros.chosen = Some(id);
                self.macros.of_part = None;
            }
            None => self.macros.note = tr(self.session.lang, "macro_full").to_owned(),
        }
    }

    fn keep_macro(&mut self, name: &str, text: Option<&str>) {
        self.macros.note = match self.session.keep_macro(name, text) {
            Ok(()) => String::new(),
            Err(key) => tr(self.session.lang, key).to_owned(),
        };
    }

    /// Is the open document a part, which can keep macros?
    fn keeps_macros(&self) -> bool {
        self.session.has_document() && DocumentKind::of(&self.session.cx.doc) == DocumentKind::Part
    }

    fn macro_list(&mut self, ui: &mut egui::Ui) {
        let lang = self.session.lang;
        self.command(ui, "macro_record");
        if ui.button(tr(lang, "mw_new")).clicked() {
            let number = self.session.interface().macros().len() + 1;
            let name = tr(lang, "macro_new_name").replace("{}", &number.to_string());
            let text = format!("{}{}\n", kangal_macro::HEADER, kangal_macro::VERSION);
            match self.session.interface_mut().add_macro(&name, &text) {
                Some(id) => {
                    self.macros.chosen = Some(id);
                    self.macros.of_part = None;
                }
                None => self.macros.note = tr(lang, "macro_full").to_owned(),
            }
        }
        ui.separator();
        ui.weak(tr(lang, "mw_mine"));
        for m in self.session.interface().macros() {
            let id = SLOTS[m.slot];
            let chosen = self.macros.chosen == Some(id) && self.macros.of_part.is_none();
            if ui.selectable_label(chosen, &m.name).clicked() && !chosen {
                self.macros.chosen = Some(id);
                self.macros.of_part = None;
                self.macros.asks_trust = None;
                self.macros.note.clear();
            }
        }
        if !self.keeps_macros() {
            self.macros.of_part = None;
            return;
        }
        let kept = &self.session.cx.doc.state.macros;
        if !kept.is_empty() {
            ui.separator();
            ui.weak(tr(lang, "mw_in_document"));
        }
        for m in kept {
            let chosen = self.macros.of_part.as_ref() == Some(&m.name);
            if ui.selectable_label(chosen, &m.name).clicked() && !chosen {
                self.macros.of_part = Some(m.name.clone());
                self.macros.asks_trust = None;
                self.macros.note.clear();
            }
        }
    }

    /// The chosen macro: buttons, questions, text and what is wrong with it.
    fn macro_text(&mut self, ui: &mut egui::Ui) -> Option<Asked> {
        let lang = self.session.lang;
        let Some((_, mut text)) = self.shown_macro() else {
            ui.weak(tr(lang, "mw_choose"));
            return None;
        };
        let of_part = self.macros.of_part.is_some();
        let mut asked = self.macro_buttons(ui);
        if let Some(then) = self.macros.asks_trust {
            ui.label(tr(lang, "mw_trust"));
            let yes = match then {
                Trusted::Start { .. } => "mw_trust_yes",
                Trusted::KeepForMe => "mw_trust_copy",
            };
            if ui.button(tr(lang, yes)).clicked() {
                asked = Some(Asked::Trust(then));
            }
        }
        if !self.macros.asked.is_empty() {
            ui.label(RichText::new(tr(lang, "mw_values")).strong());
            for (q, typed) in &mut self.macros.asked {
                ui.horizontal(|ui| {
                    ui.label(&q.text);
                    if let Value::Bool(_) = q.value {
                        let mut on = typed.as_str() == "true";
                        ui.checkbox(&mut on, "");
                        *typed = on.to_string();
                    } else {
                        let edit = ui.add(egui::TextEdit::singleline(typed).desired_width(120.0));
                        let label = q.text.clone();
                        edit.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::Role::TextInput, true, &label)
                        });
                    }
                });
            }
            if ui.button(tr(lang, "mw_start")).clicked() {
                asked = Some(Asked::Answered);
            }
        }
        // While a run stands at a line its text stays as it is.
        let busy = self.macros.run.as_ref().is_some_and(|r| !r.ended());
        // Steps in the journal's form (an older macro) are shown, and run.
        let journal = text.trim_start().starts_with('{');
        if !self.macros.note.is_empty() {
            ui.label(&self.macros.note);
        } else if !journal {
            match kangal_macro::check(&text) {
                Ok(_) => ui.weak(tr(lang, "mw_fine")),
                Err(e) => ui.colored_label(ui.visuals().error_fg_color, e.to_string()),
            };
        }
        let mut changed = false;
        egui::ScrollArea::both()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let edit = egui::TextEdit::multiline(&mut text)
                    .code_editor()
                    .interactive(!busy && !of_part)
                    .desired_width(f32::INFINITY);
                let shown = edit.show(ui);
                changed = shown.response.response.changed();
                if let Some(range) = shown.cursor_range {
                    let before = text.chars().take(range.primary.index.0);
                    self.macros.cursor = 1 + before.filter(|c| *c == '\n').count() as u32;
                }
                let printed = self.macros.run.as_ref().map(Run::printed);
                if let Some(lines) = printed.filter(|p| !p.is_empty()) {
                    ui.label(RichText::new(tr(lang, "mw_printed")).strong());
                    for (line, text) in lines {
                        ui.label(format!("{line}: {text}"));
                    }
                }
            });
        if let Some(id) = self.macros.chosen.filter(|_| changed && !of_part) {
            self.session.interface_mut().set_macro_text(id, &text);
            self.macros.note.clear();
        }
        asked
    }

    fn macro_buttons(&self, ui: &mut egui::Ui) -> Option<Asked> {
        let lang = self.session.lang;
        let desk = &self.macros;
        let busy = desk.run.as_ref().is_some_and(|r| !r.ended());
        let waits = busy && !desk.going && desk.asked.is_empty();
        let mut asked = None;
        ui.horizontal_wrapped(|ui| {
            let mut button = |on: bool, key: &str, what: Asked| {
                let button = ui.add_enabled(on, egui::Button::new(tr(lang, key)));
                if button.clicked() {
                    asked = Some(what);
                }
                button
            };
            if waits {
                button(true, "mw_go_on", Asked::GoOn);
                button(true, "mw_step", Asked::NextLine);
            } else {
                button(!busy, "mw_run", Asked::Start { by_line: false });
                button(!busy, "mw_step", Asked::Start { by_line: true });
            }
            button(busy, "mw_stop", Asked::Stop);
            if desk.of_part.is_some() {
                button(!busy, "mw_keep_for_me", Asked::KeepForMe);
                button(!busy, "mw_take_out", Asked::TakeOut);
            } else {
                button(!busy, "mw_ask", Asked::AskForValue).on_hover_text(tr(lang, "mw_ask_tip"));
                button(
                    !busy && self.keeps_macros(),
                    "mw_keep_in_part",
                    Asked::KeepInPart,
                );
            }
        });
        asked
    }

    /// The number on the line of the cursor becomes a question.
    fn ask_for_value(&mut self) {
        let Some(id) = self.macros.chosen else { return };
        let text = self.session.interface().macro_of(id);
        let text = text.and_then(|m| kangal_macro::ask_instead(&m.text, self.macros.cursor));
        match text {
            Some(text) => {
                self.session.interface_mut().set_macro_text(id, &text);
                self.macros.note.clear();
            }
            None => self.macros.note = tr(self.session.lang, "mw_no_number").to_owned(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_macro_of_a_part_is_copied_only_after_it_was_read() {
        let mut desk = MacroDesk {
            of_part: Some("Rib".into()),
            ..MacroDesk::default()
        };
        assert!(desk.waits_for_trust(false, Trusted::KeepForMe));
        assert_eq!(desk.asks_trust, Some(Trusted::KeepForMe));
        assert!(!desk.waits_for_trust(true, Trusted::KeepForMe));
        assert_eq!(desk.asks_trust, None);
        // The user's own need nothing.
        desk.of_part = None;
        assert!(!desk.waits_for_trust(false, Trusted::Start { by_line: false }));
    }
}
