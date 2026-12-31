// SPDX-License-Identifier: AGPL-3.0-or-later
//! One frame of the window: keyboard shortcuts, remote calls and the
//! layout of the bars, the view and the dialogs.

use super::*;
use kangal_core::name::SHOWN;

impl App {
    /// Window title (document name, `*` when modified) and closing the window.
    pub(super) fn window(&mut self, ctx: &egui::Context) {
        let doc = &self.session.cx.doc;
        let mark = if doc.is_modified() { "*" } else { "" };
        let title = if self.session.has_document() {
            format!("{}{mark} - {SHOWN}", doc.state.name)
        } else {
            SHOWN.to_owned()
        };
        if title != self.title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
        #[cfg(not(target_arch = "wasm32"))]
        self.leave_update();
        if self.session.quit || self.reopen.as_ref().is_some_and(|r| r.wanted) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else if ctx.input(|i| i.viewport().close_requested()) {
            // Closing the window is Exit: it asks about unsaved work first.
            // With nothing to ask it closes now, not in a next frame: a
            // window behind others may not get one for long.
            self.session.run("exit");
            if !self.session.quit {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                ctx.request_repaint();
            }
        }
    }

    /// The keyboard. Command shortcuts come from the session's table
    /// (`Session::shortcuts`, docs/design/shortcuts.md); the keys below are
    /// not commands and stay here (and are reserved): Esc, Enter, M, and F2 /
    /// Ctrl+K in the tool library and the search box.
    pub(super) fn shortcuts(&mut self, ctx: &egui::Context) {
        close_popup_first(ctx);
        self.keyboard_to_tool(ctx);
        // The shortcut editor records the next key instead of running it.
        if self.shortcut_capture(ctx) {
            return;
        }
        let waited = self.session.shortcut_wait_text().is_some();
        self.search_keys(ctx);
        self.library_keys(ctx);
        self.tree_filter_keys(ctx);
        // Enter in a command dialog is OK, whatever has the keyboard.
        self.dialog_enter(ctx);
        // A number typed with nothing focused: into the dialog's first value
        // (or, on the frame after, replayed into it).
        let into_dialog = self.dialog_typing(ctx);
        if ctx.egui_wants_keyboard_input() {
            self.session.end_shortcut_wait();
            return;
        }
        // Over the graph canvas the keys are the canvas's (Delete, Tab,
        // Esc, Ctrl+A); only Undo and Redo still reach the session.
        if self.artisan_canvas.takes_keys() {
            self.run_shortcuts(ctx, false, &["undo", "redo"]);
            return;
        }
        self.start_typing(ctx);
        // Digits belong to the value fields of a running tool, and to the
        // dialog field they were just typed into.
        let typing = into_dialog || !self.session.live_fields().is_empty();
        // A paste brings the system clipboard's text: what another OpenKangal
        // window copied becomes the clipboard before Paste runs.
        let pasted: Vec<String> = ctx.input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Paste(text) => Some(text.clone()),
                    _ => None,
                })
                .collect()
        });
        for text in pasted {
            self.session.offer_system_clipboard(&text);
        }
        self.run_shortcuts(ctx, typing, &[]);
        // Ctrl+PageDown / Ctrl+PageUp: the next or previous ribbon tab
        // (reserved keys, `Shortcut::reserved`).
        // The modifiers of the key event itself, as the shortcuts read them.
        let steps: Vec<bool> = ctx.input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } if modifiers.command && !modifiers.shift && !modifiers.alt => match key {
                        Key::PageDown => Some(true),
                        Key::PageUp => Some(false),
                        _ => None,
                    },
                    _ => None,
                })
                .collect()
        });
        for forward in steps {
            self.session.step_ribbon_tab(forward);
        }
        // Esc in the wait for a second key ends only that.
        let esc = !waited && ctx.input(|i| i.key_pressed(Key::Escape));
        // The next mode of the running tool (its settings window's first row).
        let cycle = Key::from_name(kangal_core::workbench::MODE_CYCLE_KEY);
        if cycle.is_some_and(|k| ctx.input(|i| i.modifiers.is_none() && i.key_pressed(k))) {
            self.session.cycle_mode();
        }
        if esc
            && !self.library_takes_esc()
            && !self.shortcut_takes_esc()
            && !self.viewport.grip_takes_esc(&mut self.session)
            && !self.session.end_polygon_trap()
            && !self.leave_full_screen()
            && !self.customize_takes_esc()
        {
            self.cancel_command();
        }
    }
}

/// Escape with a menu or a list open closes only that: the command, the
/// dialog or the window under it does not see the key.
fn close_popup_first(ctx: &egui::Context) {
    if egui::Popup::is_any_open(ctx)
        && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape))
    {
        egui::Popup::close_all(ctx);
    }
}

/// How many waiting MCP messages a minimized or covered window takes in one
/// pass (remote.rs): enough for a burst of calls, bounded so the window
/// still runs its passes.
const HIDDEN_CALLS_PER_PASS: usize = 64;

impl App {
    /// The input of this frame, before anything reads it: what is typed or
    /// clicked while a preview is computed stops it and waits for the
    /// workspace, as it does while a command runs that no panel tells of yet,
    /// and what comes after a Tab or Enter waits for the next
    /// frame (held_input.rs). A Tab that would lead to the menus while a
    /// tool or a dialog waits for values goes there instead.
    pub(crate) fn take_input(&mut self, ctx: &egui::Context, events: &mut Vec<egui::Event>) {
        if events.iter().any(held_input::asks) {
            self.jobs.hands_at_work(ctx.input(|i| i.time));
            self.jobs.view_follows = false;
        }
        self.held_input.answer_once(events, !self.jobs.away());
        if self.jobs.drops_input() {
            self.held_input.keep_releases(events);
            return;
        }
        if self.jobs.waits_unseen() {
            let esc = |e: &egui::Event| {
                let key = egui::Key::Escape;
                matches!(e, egui::Event::Key { key: k, pressed: true, .. } if *k == key)
            };
            if self.jobs.esc_stops() && events.iter().any(esc) {
                events.retain(|e| !esc(e));
                self.stop_work();
            }
            self.held_input.keep(events);
            return;
        }
        if self.jobs.take_unshown_result() && events.iter().any(held_input::asks) {
            self.held_input.keep(events);
            ctx.request_repaint();
            return;
        }
        if self.held_input.split(events) {
            ctx.request_repaint();
        }
        if !self.jobs.busy() {
            self.take_tab(ctx, events);
        }
    }

    /// Handles the next MCP message waiting, if any. A screenshot ends the
    /// camera animation at once, so the picture shows where a view command
    /// lands. Both entry points take messages through here: the window's
    /// `logic`, which runs first in every frame of the real app, once lost
    /// that step, so screenshots caught the camera halfway.
    pub(crate) fn serve_remote(&mut self, ctx: &egui::Context) {
        self.serve_call(ctx);
        self.await_more_calls(ctx);
    }

    /// Handles the next waiting call: on the worker when it may take long
    /// (long_ops.rs), else here. False when there is none, and when no other
    /// can follow it now (it runs still, or waits for its picture).
    fn serve_call(&mut self, ctx: &egui::Context) -> bool {
        if let Some(runs) = self.call_away(ctx) {
            return !runs;
        }
        let Some(remote) = &mut self.remote else {
            return false;
        };
        let pictured = remote.serve_one(ctx, &mut self.session);
        if pictured == Some(true) {
            self.viewport.end_animation();
        }
        pictured == Some(false)
    }

    /// An agent fills a dialog call by call: its preview starts once no more
    /// calls come, as it does for the user's hands.
    fn await_more_calls(&mut self, ctx: &egui::Context) {
        // Decision: a call that still runs is asked about when the workspace is
        // back. Asked now, its preview would not be known, and would start at
        // once after it, before the agent's next value.
        if self.jobs.away() {
            return;
        }
        // Only after a call: this runs in every frame.
        if !self.remote.as_mut().is_some_and(|r| r.take_served()) {
            return;
        }
        let now = ctx.input(|i| i.time);
        self.jobs.agent_at_work(now);
        if self.session.preview_due() {
            self.jobs.rest_from(now);
        }
    }

    /// The window's `logic`: a minimized or covered window shows no frame,
    /// so it takes every waiting MCP message at once instead of one per
    /// frame (remote.rs), and so does one whose frames come slowly; a shown
    /// window takes one.
    pub(crate) fn serve_remote_logic(&mut self, ctx: &egui::Context) {
        let unseen = ctx.input(|i| {
            let v = i.viewport();
            v.minimized == Some(true) || v.occluded == Some(true)
        });
        // Without frames nothing else takes the workspace back; with them,
        // `root` does it where the input of the frame is lost on purpose.
        if unseen || !self.jobs.drops_input() {
            self.poll_jobs(ctx, std::time::Duration::ZERO);
        }
        // The workspace is away on a long operation: messages wait.
        if self.jobs.busy() {
            // But a preview the next one makes out of date is given up.
            let given_up = |r: &mut crate::remote::Remote| r.outdates_preview();
            if self.jobs.previewing() && self.remote.as_mut().is_some_and(given_up) {
                self.jobs.hands_at_work(ctx.input(|i| i.time));
            }
            return;
        }
        let late = self.remote.as_mut().is_some_and(|remote| remote.late());
        if !late && !unseen {
            self.serve_remote(ctx);
            return;
        }
        if let Some(remote) = &mut self.remote {
            remote.begin_pass();
        }
        for _ in 0..HIDDEN_CALLS_PER_PASS {
            if !self.serve_call(ctx) {
                break;
            }
            if let Some(remote) = &mut self.remote {
                remote.stay();
            }
        }
        self.await_more_calls(ctx);
    }

    /// The active document: a drawing's sheet or the 3D view.
    fn active_view(
        &mut self,
        ui: &mut egui::Ui,
        sheet: Option<&kangal_core::kernel::draw2d::Sheet>,
    ) {
        self.drop_old_map_pictures();
        if self.session.shows_study_map() {
            return self.study_map_page(ui);
        }
        let Some(sheet) = sheet else {
            self.viewport.show(ui, &mut self.session);
            if let Some(item) = self.viewport.take_opened() {
                self.event(long_ops::Kind::Command, "definition", move |ws| {
                    ws.open_shown(item);
                });
            }
            return;
        };
        sheet_canvas::show_for_session(&mut self.sheet_canvas, ui, &mut self.session, sheet);
        self.viewport.set_rect(self.sheet_canvas.rect());
    }

    /// The whole window. Also the entry point of the GUI behaviour tests.
    pub fn root(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        crate::fonts::install(&ctx);
        click_without_time_limit(&ctx);
        // Decision: the frame in which the workspace comes back is still one of
        // waiting. Its input was pressed under the panel, and must not reach
        // what has just come back.
        if self.jobs.drops_input() {
            self.busy_frame(ui);
            self.poll_jobs(&ctx, std::time::Duration::ZERO);
            return;
        }
        // A long operation running: its panel only (long_ops.rs).
        if self.poll_jobs(&ctx, std::time::Duration::ZERO) {
            self.busy_frame(ui);
            return;
        }
        self.serve_remote(&ctx);
        // A call an agent made that takes long.
        if self.jobs.away() {
            self.busy_frame(ui);
            return;
        }
        self.hold_previews();
        self.check_gpu();
        self.apply_look(&ctx);
        self.shortcuts(&ctx);
        // A simulation plays on (kinematics.md); a slow frame does not
        // make it jump.
        let passed = ctx.input(|i| f64::from(i.stable_dt)).min(0.1);
        if self.session.tick(passed) {
            ctx.request_repaint();
        }

        self.docking.frame.bars.clear();
        let full = self.full_screen(&ctx) || self.picture.is_some();
        if full {
            self.docking.frame.ribbon = None;
        } else {
            egui::Panel::top("menu").show(ui, |ui| self.menu_bar(ui));
            let ribbon = egui::Panel::top("ribbon").show(ui, |ui| self.ribbon(ui));
            self.docking.frame.ribbon = Some(ribbon.response.rect);
        }

        // On the full screen the prompt shows while a command runs.
        let waits = self.session.shortcut_wait_text();
        if !full || waits.is_some() || self.session.active_id().is_some() {
            egui::Panel::bottom("status").show(ui, |ui| {
                ui.horizontal(|ui| {
                    // A key was pressed that starts shortcuts of two.
                    match &waits {
                        Some(text) => ui.strong(text),
                        None => ui.label(self.session.prompt()),
                    };
                    // A note that asks nothing (leaving a sketch with problems).
                    if let Some(key) = self.session.status_note {
                        ui.separator();
                        let colour = crate::tree_icons::warned_text(ui.visuals().dark_mode);
                        ui.colored_label(colour, tr(self.session.lang, key));
                    }
                    // Where the tool search found a tool without a button in sight.
                    if let Some(text) = &self.session.status_text {
                        ui.separator();
                        let colour = crate::tree_icons::warned_text(ui.visuals().dark_mode);
                        ui.colored_label(colour, self.session.said(text));
                    }
                    // What the last macro did: done, or where it stopped and why.
                    if let Some((text, ok)) = self.session.macro_message() {
                        ui.separator();
                        let color = if ok {
                            crate::tree_icons::done_text(ui.visuals().dark_mode)
                        } else {
                            crate::tree_icons::failed_text(ui.visuals().dark_mode)
                        };
                        ui.colored_label(color, text);
                    }
                    // The GPU failed: the view draws without it; the log says why.
                    if let Some(key) = self.session.display_note {
                        ui.separator();
                        let colour = crate::tree_icons::failed_text(ui.visuals().dark_mode);
                        let note = ui.colored_label(colour, tr(self.session.lang, key));
                        if let Some(file) = crate::logger::file() {
                            note.on_hover_text(file);
                        }
                    }
                    // A file shows what it was saved with.
                    if self.session.shows_earlier() {
                        ui.separator();
                        let lang = self.session.lang;
                        ui.weak(tr(lang, "kept_earlier"))
                            .on_hover_text(tr(lang, "kept_earlier_hover"));
                    }
                    if self.session.shows_refused() {
                        ui.separator();
                        let lang = self.session.lang;
                        ui.weak(tr(lang, "kept_refused"))
                            .on_hover_text(tr(lang, "kept_refused_hover"));
                    }
                    self.filling_note(ui);
                    if let Some(key) = self.viewport.word() {
                        ui.separator();
                        ui.weak(tr(self.session.lang, key));
                    }
                    self.runs_note(ui);
                    self.not_loaded_note(ui);
                    self.status_readings(ui);
                    // The tool search box at the right end, the MCP address left
                    // of it in the room that is left.
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        self.tool_search_box(ui);
                        if let Some(remote) = &self.remote {
                            remote.status_bar(ui, self.session.lang);
                        }
                    });
                });
            });
        }

        let covered = if self.dialog_rect.is_positive() {
            self.dialog_rect
        } else {
            self.settings.rect
        };
        self.viewport.set_covered(Some(covered), self.bar.tree);
        // The side docks are panels beside the view: the view, the tree, the
        // compass and the dialogs keep clear of them.
        if !full {
            self.side_dock(ui, Dock::Left);
            self.side_dock(ui, Dock::Right);
        }
        self.follow_active_document();
        self.tree_panel(ui);
        self.artisan_panel(ui);
        // A drawing shows its sheet instead of the 3D view; the overlays
        // that sit on the view (tree, bottom bar) sit on the sheet then.
        let mut sheet = self.session.drawing_sheet();
        if let Some(sheet) = &mut sheet {
            // For the eye only: not printed, not exported.
            sheet.strokes.extend(self.session.drawing_screen_marks());
        }
        egui::CentralPanel::no_frame().show(ui, |ui| {
            let live = self.document_panes(ui);
            let place = egui::UiBuilder::new().max_rect(live);
            ui.scope_builder(place, |ui| self.active_view(ui, sheet.as_ref()));
        });
        // A right click on a solid in the view: the menu of the feature
        // that made the face, edge or vertex under the cursor, as in the tree.
        if let Some((resp, id)) = self.viewport.feature_menu() {
            let face = self.viewport.outline_menu();
            resp.context_menu(|ui| {
                self.outline_entry(ui, face);
                self.feature_menu(ui, id);
            });
        }
        self.empty_workspace_logo(&ctx);

        // The bottom bar floats over the bottom centre of the 3D view: light,
        // semi-transparent, and inside the view; floating toolbars too.
        let view = self.viewport.rect();
        if !full && !self.session.shows_study_map() {
            self.bottom_bar(&ctx, view);
            self.floating_toolbars(&ctx, view);
        }

        self.tree_over_view(&ctx);
        self.tree_window(&ctx);
        self.tool_settings(&ctx);
        self.tool_library(&ctx);
        self.shortcut_window(&ctx);
        self.customize_window(&ctx);
        self.show_command_menu(&ctx);
        self.macro_work(&ctx);
        self.plugin_work(&ctx);
        self.about_window(&ctx);
        self.site_work(&ctx);
        let print = self.print_url.take();
        if let Some(url) = print.or_else(|| self.session.take_open_url()) {
            ctx.open_url(egui::OpenUrl::new_tab(url));
        }
        self.update_diagnosis_window(&ctx);
        self.parents_children_window(&ctx);
        self.dialog(&ctx);
        self.recovery_window(&ctx);
        self.questions(&ctx);
        self.message_work(&ctx);
        self.file_work();
        self.follow_table_files(&ctx);
        self.window(&ctx);
        self.program_window(&ctx);
        self.toolbar_drag(&ctx, self.viewport.rect());
        self.paint_found(&ctx);
        // After Copy or Cut, by whatever path: the system clipboard holds
        // text, so the system reports the next Ctrl+V as a paste.
        if let Some(text) = self.session.take_system_clipboard() {
            ctx.copy_text(text);
        }
        self.store_prefs();
        self.recovery_sync(&ctx);
        self.follow_picture(&ctx);
        // Last: what this frame asked for leaves with the workspace.
        self.queue_preview(&ctx);
        self.follow_filling(&ctx);
        self.follow_run_list(&ctx);
        self.jobs.keep_picture(&ctx);
        self.start_jobs(&ctx);
    }
}
