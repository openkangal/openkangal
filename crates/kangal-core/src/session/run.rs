// SPDX-License-Identifier: AGPL-3.0-or-later
//! Running a command: starting, restarting, sticky commands, view commands.

use super::{role_command, ConstraintGate, Session};
use crate::command::{FieldValue, FileRequest, Flow, SelItem, ViewRequest};
use crate::doc::{FeatureId, FeatureKind};
use crate::workbench::{command_info, mode_family};
use kangal_kernel::geom::Plane;

impl Session {
    // ---- events reported by front ends --------------------------------------------

    /// Starts a command. Returns false if it is unknown or not available now.
    pub fn run(&mut self, id: &str) -> bool {
        self.catch_up();
        self.sync_view();
        let id = self.repeated(id);
        // The commands of the Artisan workbench record the edits they make.
        if let Some(done) = self.run_artisan(id) {
            return done;
        }
        let rec = self.rec(|_| Self::run_step(id, false));
        let started = self.start(id);
        if !started {
            rec.discard();
        }
        if started {
            // A family button shows the command used last.
            self.ribbon.note_used(id);
            self.interface.note_used(id);
            crate::diag::breadcrumb(id);
            log::debug!(target: "kangal_core::command", "start {id}");
        }
        started
    }

    fn start(&mut self, id: &str) -> bool {
        if !self.enabled(id) {
            // A read-only document says why (the status bar shows it).
            if let Some(why) = self.cx.read_only.filter(|_| {
                command_info(id).is_some() && !crate::file_management::read_only_allows(id)
            }) {
                self.error = Some(why);
                self.rounds.1 += 1;
            }
            return false;
        }
        // The element type: the toggle flips it, the old ids set it.
        if let Some(role) = role_command(id) {
            self.set_element_role(role);
            return true;
        }
        if id == "element_toggle" {
            self.toggle_element_role();
            return true;
        }
        let Some(info) = command_info(id) else {
            return false;
        };
        // The interface's own commands leave the running command alone
        // (interface/run.rs).
        if let Some(done) = self.run_interface(id) {
            return done;
        }
        // Filters and display settings do not end the running command.
        if let Some(flag) = self.cx.filter.flag_mut(id) {
            *flag = !*flag;
            return true;
        }
        // A command that switches one of the user's settings.
        if let Some((row, _)) = crate::selecting::settings::switched_by(id) {
            let mut o = self.cx.options.clone();
            let on = !o.flag(row);
            match o.set(row, &crate::options::RowValue::Flag(on)) {
                Ok(()) => self.change_options(o),
                Err(why) => self.error = Some(why.key()),
            }
            return true;
        }
        if self.cx.display.apply(id)
            || self.cx.view.apply(id)
            || self.cx.trap.apply(id)
            || self.cx.selecting.apply(id)
            || self.cx.grid.apply(id)
        {
            // The rectangle trap is the plain one: a drag from corner to
            // corner.
            if id == "trap_rectangle" {
                self.cx.selecting.shape = Default::default();
            }
            self.follow_sketch_cut();
            // What is drawn depends on the space shown: draw again.
            self.generation += 1;
            return true;
        }
        // Selecting is transparent: a box of the running command goes on
        // waiting, and takes what a neighbour command finds.
        if self.selection_command(id) {
            return true;
        }
        // Another mode of the running dialog tool (Measure) switches to it.
        if self.active.as_ref().is_some_and(|c| {
            c.id() != id
                && c.request().dialog
                && mode_family(c.id()).is_some_and(|f| f.commands.contains(&id))
        }) {
            return self.switch_mode(id);
        }
        // An option of the running command changes it, it does not end it.
        if let Some((key, options, i, _)) = self.option_row(id) {
            self.set_setting(
                key,
                FieldValue::Choice {
                    options,
                    selected: i,
                },
            );
            return true;
        }
        // View commands are transparent : the camera turns, the
        // running command, its dialog and its selections stay.
        if let Some(done) = self.view_command(id) {
            if done {
                self.refresh();
            }
            return done;
        }
        // Hide/Show in a product is transparent too (session_asm_tree.rs).
        if id == "hide_show" && self.cx.doc.is_product() {
            return self.hide_show_selected();
        }
        // A bug report shows the session as it is: the running command and
        // its dialog stay (docs/design/diagnostics.md).
        if id == "save_bug_report" {
            self.bug_report_request();
            return true;
        }
        // So does the report to the site (site/session.rs).
        if id == "report_problem" && self.site_live() {
            self.open_problem_report();
            return true;
        }
        let left = self.active.as_ref().and_then(|c| c.abandoned());
        self.cancel();
        self.status_note = left;
        self.status_text = None;
        self.rounds.0 += 1;
        match id {
            // A session of its own has no other documents (workspace.rs).
            "close" | "window_next" | "window_previous" => return false,
            "new" | "open" | "exit" => {
                if self.cx.doc.is_modified() {
                    self.confirm = Some(info.id);
                } else {
                    self.proceed(info.id);
                }
            }
            "save" => {
                self.cx.file_request = Some(FileRequest::Save {
                    location: self.location.clone(),
                })
            }
            "save_as" => self.cx.file_request = Some(FileRequest::Save { location: None }),
            "save_as_new" => self.save_as_new_document(),
            "import" => self.request_import(),
            "replace_solid" => self.request_replace_solid(),
            "artisan_create" => {
                self.create_artisan();
            }
            "sm_fold_unfold" => self.toggle_unfold(),
            "undo" => {
                self.cx.doc.undo();
            }
            "redo" => {
                self.cx.doc.redo();
            }
            "delete" if self.cx.doc.is_drawing() => {
                if !self.delete_in_drawing() {
                    return false;
                }
            }
            "delete" if self.cx.doc.is_analysis() => {
                if !self.delete_in_analysis() {
                    return false;
                }
            }
            "ana_edit" => return self.edit_analysis_item(),
            "ana_switch" => {
                if !self.switch_analysis_items() {
                    return false;
                }
            }
            "ana_map" => self.show_study_map(),
            crate::analysis_session::DRAW => return self.draw_blocks(),
            crate::analysis_session::LEAVE => self.leave_blocks(),
            "delete" => {
                if let Some(sketch) = self.cx.active_sketch {
                    self.cx.doc.checkpoint();
                    let ids = self.cx.selected_elements(sketch);
                    let constraints = self.cx.selected_constraints(sketch);
                    if let Some(s) = self.cx.doc.sketch_mut(sketch) {
                        for id in constraints {
                            s.unconstrain(id);
                        }
                        for id in ids {
                            s.remove(id);
                        }
                    }
                    self.cx.selection.clear();
                } else {
                    // The Delete dialog opens for every delete of a feature,
                    // with or without children, unless the option "Always ask"
                    // is off and nothing depends on it.
                    let ask = self.cx.options.flag(&crate::options::table::DELETE_ASK);
                    let some = self
                        .cx
                        .selected_features()
                        .any(|id| self.cx.doc.deletable(id));
                    if (ask || !some || !self.delete_features()) && !self.begin_command("delete") {
                        return false;
                    }
                }
            }
            "copy" => self.copy_selection(),
            "cut" => {
                // Copy, then Delete of what was copied, with its rules.
                self.copy_selection();
                self.cx.selection = self.cuttable().into_iter().map(SelItem::Feature).collect();
                if !self.delete_features() && !self.begin_command("delete") {
                    return false;
                }
            }
            "paste" => self.paste_clipboard(),
            "parents_children" => self.open_parents_children(),
            "rename" => {
                // Properties, with the keyboard in its Name row.
                if !self.begin_command("rename") {
                    return false;
                }
                self.cx.field_focus = Some("p_name");
            }
            "hide_others" | "show_all" | "swap_hidden" => self.change_visibility(id),
            "hide_show" => {
                self.cx.doc.checkpoint();
                // A pad or pocket is shown through its body's solid: hiding
                // it hides the body (one solid per body), the standalone
                // body that shows it when its body is operated.
                let mut ids: Vec<FeatureId> = Vec::new();
                for id in self.cx.selected_features() {
                    let solid =
                        self.cx.doc.feature(id).is_some_and(|f| {
                            f.kind.is_solid_feature() || f.kind == FeatureKind::Body
                        });
                    let id = match self.cx.doc.body_of(id) {
                        Some(body) if solid => self.cx.build.home(body),
                        _ => id,
                    };
                    if !ids.contains(&id) {
                        ids.push(id);
                    }
                }
                for id in ids {
                    if let Some(f) = self.cx.doc.feature_mut(id) {
                        f.hidden = !f.hidden;
                    }
                }
                // An arrow of the part origin: the three go together,
                // since an axis system is hidden as a whole.
                if self.origin_axis_selected() {
                    let hidden = &mut self.cx.doc.state.origin_axes_hidden;
                    *hidden = !*hidden;
                }
            }
            "view_origin_axes" => {
                self.cx.doc.checkpoint();
                let hidden = &mut self.cx.doc.state.origin_axes_hidden;
                *hidden = !*hidden;
            }
            "exit_sketch" => {
                let problems = self
                    .cx
                    .active_sketch
                    .and_then(|s| crate::sketch_analysis::analyse_in(&self.cx.doc, s))
                    .is_some_and(|a| a.worth_a_note());
                let free = self.sketch_solved.as_ref().is_some_and(|s| s.dof > 0);
                self.cx.exit_sketch();
                self.status_note = problems.then_some("note_sketch_problems");
                use crate::options::sketcher::LEAVING_FREE;
                match self.cx.options.choice(&LEAVING_FREE) {
                    1 if free && !problems => self.status_note = Some("note_sketch_free"),
                    2 if free => {
                        self.give_notice("note_sketch_free", None);
                    }
                    _ => {}
                }
            }
            "shortcuts" => self.open_shortcut_editor(),
            "about" => self.about_open = true,
            "open_guide" if self.site_live() => self.open_site(crate::site::pages::GUIDE),
            "open_guide" => self.open_url = Some(crate::version::GUIDE_URL.to_owned()),
            "report_problem" => self.open_url = Some(crate::version::problem_report_url()),
            "journal_save" => self.journal_save_request(),
            id if crate::drawing_export::DRAWING_EXPORTS.contains(&id) => {
                if !self.drawing_export(id) {
                    return false;
                }
            }
            "view_picture" => {
                if !self.picture(false) {
                    return false;
                }
            }
            "journal_run" => self.cx.file_request = Some(FileRequest::Macro),
            "update_diagnosis" => self.open_update_diagnosis(),
            // A product's Update applies its constraints (asm_constraint.rs).
            // A drawing's Update projects its views again (drawing_session.rs).
            "update" if self.cx.doc.is_drawing() => {
                self.update_drawing();
                self.follow_linked_files();
            }
            "update" if self.cx.doc.is_product() => {
                if let Err(key) = crate::asm_constraint::update(&mut self.cx) {
                    self.give_notice(key, None);
                }
                self.take_note();
            }
            "update" => {
                self.update.force = true;
                self.follow_linked_files();
            }
            "result_alone" | "result_release" => {
                if !self.run_of_result(id) {
                    return false;
                }
            }
            "compute_again" => self.compute_again(),
            "sketch_isolate" => {
                if !self.isolate_selected() {
                    return false;
                }
            }
            _ => {
                if !self.begin_command(id) {
                    return false;
                }
            }
        }
        self.refresh();
        true
    }

    /// Carries out the pure view command `id` (the camera, the tree's
    /// focus) without touching the running command: `None` when `id` is not
    /// one, else whether it did something.
    fn view_command(&mut self, id: &str) -> Option<bool> {
        let request = match id {
            "normal_view" => {
                let cx = &self.cx;
                let plane = cx
                    .active_sketch
                    .and_then(|s| cx.sketch_plane(s))
                    .or_else(|| cx.selection.iter().find_map(|item| cx.plane_of(item)))
                    .or_else(|| {
                        cx.selected_features()
                            .find_map(|id| cx.plane_of(&SelItem::Feature(id)))
                    });
                match plane {
                    // Already looked at straight: from the other side.
                    Some(p) if self.cx.camera.is_some_and(|c| c.faces(&p)) => {
                        ViewRequest::NormalTo(Plane { x: -p.x, ..p })
                    }
                    Some(p) => ViewRequest::NormalTo(p),
                    None => return Some(false),
                }
            }
            "fit_all" => ViewRequest::FitAll,
            "center_graph" => {
                let first = self.cx.selected_features().next();
                self.cx.tree_focus = first;
                return Some(true);
            }
            "reframe_on" => {
                let first = self.cx.selected_features().next();
                if let Some(first) = first {
                    self.cx.request_view(ViewRequest::ReframeOn(first));
                }
                return Some(true);
            }
            "view_iso" => ViewRequest::Iso,
            "view_front" => ViewRequest::Front,
            "view_back" => ViewRequest::Back,
            "view_left" => ViewRequest::Left,
            "view_right" => ViewRequest::Right,
            "view_top" => ViewRequest::Top,
            "view_bottom" => ViewRequest::Bottom,
            _ => self.camera_command(id)?,
        };
        self.cx.request_view(request);
        Some(true)
    }

    /// The camera request of the turning, zooming and history commands.
    fn camera_command(&self, id: &str) -> Option<ViewRequest> {
        use glam::DVec3;
        let step = self.cx.view.turn_step.to_radians();
        let turn = |axis: DVec3, angle: f64| ViewRequest::TurnView { axis, angle };
        /// How much one step of Zoom In enlarges.
        const ZOOM: f64 = 1.25;
        Some(match id {
            "view_previous" => ViewRequest::Previous,
            "view_next" => ViewRequest::Next,
            "view_turn_left" => turn(DVec3::Y, -step),
            "view_turn_right" => turn(DVec3::Y, step),
            "view_turn_up" => turn(DVec3::X, -step),
            "view_turn_down" => turn(DVec3::X, step),
            "view_roll_left" => turn(DVec3::Z, step),
            "view_roll_right" => turn(DVec3::Z, -step),
            "view_reverse" => turn(DVec3::Y, std::f64::consts::PI),
            "view_zoom_in" => ViewRequest::Zoom(ZOOM),
            "view_zoom_out" => ViewRequest::Zoom(1.0 / ZOOM),
            _ => return None,
        })
    }

    /// Like `run`, for a command that normally ends after one use (a double-click
    /// on its button): it starts again every time it finishes, until Esc or
    /// another command. Not sticky: toggles, immediate commands, and commands
    /// that finish at once on the current selection (they consume it once).
    pub fn run_sticky(&mut self, id: &str) -> bool {
        let rec = self.rec(|_| Self::run_step(id, true));
        if !self.run(id) {
            rec.discard();
            return false;
        }
        if self.active_id() == Some(id) {
            self.sticky = self.active_id();
        }
        true
    }

    /// Creates command `id`, offers it the current selection and makes it the
    /// active command unless it finished at once. Every command is offered the
    /// selection here, but one that reads it itself in `begin`
    /// (`Command::reads_selection`): that would take it twice.
    fn begin_command(&mut self, id: &str) -> bool {
        self.cx.file_name = self
            .location
            .as_deref()
            .map(|l| l.rsplit(['/', '\\']).next().unwrap_or(l).to_owned());
        let Some(mut cmd) = crate::command::create(id, &self.cx) else {
            return false;
        };
        self.note_command_start();
        self.constraint_gate = self.cx.active_sketch.map(|sketch| ConstraintGate {
            sketch,
            next: self.cx.doc.sketch(sketch).map_or(1, |s| s.next_constraint),
            cmd: cmd.id(),
        });
        // A solid feature has no place in a geometrical set: with one in work,
        // the command says so and does not start (features.md §16). A feature
        // that acts on a Generative Texture result goes into the set that
        // holds one.
        let on_texture = cmd.acts_on_texture()
            && self
                .cx
                .doc
                .in_work_container()
                .and_then(|set| self.cx.doc.texture_in(set))
                .is_some();
        if cmd.needs_body() && self.cx.doc.set_is_in_work() && !on_texture {
            self.give_notice("err_in_work_set", None);
            return true;
        }
        let mut flow = match cmd.begin(&mut self.cx) {
            Ok(flow) => {
                if flow == Flow::Finish {
                    self.take_note();
                }
                flow
            }
            Err(key) => {
                self.give_notice(key, None);
                // What the refusal is about in words (an Update's
                // unsatisfied constraints and their residuals).
                self.take_note();
                Flow::Finish
            }
        };
        // Selection -> command: offer what is already selected, with the
        // point where it was clicked, if it was clicked in the 3D view.
        let offered = match cmd.reads_selection() {
            true => Vec::new(),
            false => self.cx.selection.clone(),
        };
        for sel in offered {
            if flow == Flow::Continue {
                let at = self.picked_point(&sel);
                let item = if self.is_context_pick(&sel) {
                    self.adopt_for(cmd.as_ref(), &sel)
                } else {
                    self.wanted(cmd.as_ref(), sel)
                };
                if let Some(item) = item {
                    self.cx.pick_at = at;
                    flow = cmd.pick(&mut self.cx, &item);
                    self.follow_pick_into_study();
                    self.cx.pick_at = None;
                }
            }
        }
        if flow == Flow::Continue {
            self.active = Some(cmd);
            self.begin_field_formulas();
        } else if let Flow::EditSketch(_) = flow {
            self.place_command(cmd, flow);
        }
        true
    }

    /// The sticky command `id` finished: start it again with an empty selection
    /// (it must not consume the same selection twice, or never stop). It ends
    /// when it cannot start again here or finishes at once.
    pub(super) fn restart(&mut self, id: &'static str) {
        self.cx.selection.clear();
        if self.enabled(id) {
            self.begin_command(id);
        }
        if self.active.is_none() {
            self.sticky = None;
        }
    }

    /// Is a toggle or choice command (a selection filter, a view mode) on?
    /// `None` for commands that are neither.
    pub fn checked(&self, id: &str) -> Option<bool> {
        self.cx
            .filter
            .flag(id)
            .or_else(|| self.cx.display.checked(id))
            .or_else(|| self.cx.view.checked(id))
            .or_else(|| self.cx.trap.checked(id))
            .or_else(|| self.cx.selecting.checked(id))
            .or_else(|| {
                let (row, on) = crate::selecting::settings::switched_by(id)?;
                Some(self.cx.options.flag(row) == on)
            })
            .or_else(|| self.cx.grid.checked(id))
            .or_else(|| (id == "element_toggle").then(|| self.construction_on()))
            .or_else(|| role_command(id).map(|role| role == self.cx.element_mode))
            .or_else(|| self.option_row(id).map(|(_, _, i, selected)| i == selected))
            .or_else(|| (id == "view_origin_axes").then_some(!self.cx.doc.state.origin_axes_hidden))
            // Fold/Unfold shows its state.
            .or_else(|| (id == "sm_fold_unfold").then_some(self.unfolded))
            .or_else(|| self.interface_checked(id))
    }

    /// Is an arrow of the part origin (its X, Y or Z axis, `FrameRef`
    /// without a system) in the selection? Hide/Show then hides or shows
    /// the three arrows.
    pub(super) fn origin_axis_selected(&self) -> bool {
        use crate::reference::FramePart;
        self.cx.selection.iter().any(|item| {
            matches!(item, SelItem::Frame(f) if f.system.is_none()
                && matches!(f.part, FramePart::X | FramePart::Y | FramePart::Z))
        })
    }
}
