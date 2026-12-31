// SPDX-License-Identifier: AGPL-3.0-or-later
//! What front ends read of a session: prompt, dialog, overlay, hints, which
//! commands are enabled.

use super::tool_settings::mode_row;
use super::Session;
use crate::command::{Field, LiveField, Request};
use crate::constrain;
use crate::doc::{FeatureId, FeatureKind};
use crate::i18n::tr;
use crate::sketch::{ConstraintId, ElementId, Ref, SketchEntity};
use crate::workbench::{command_info, tool_options, WorkbenchId};
use glam::DVec2;

impl Session {
    // ---- state read by front ends -------------------------------------------------

    pub fn active_id(&self) -> Option<&'static str> {
        self.active.as_ref().map(|c| c.id())
    }

    /// Would OK of the active command's dialog make its feature now: `Ok`,
    /// or the i18n key of why not; `None` when the command does not tell
    /// (or none runs). Agents read it as `can_ok` (docs/design/mcp.md).
    pub fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        self.active
            .as_ref()
            .and_then(|c| c.ok_ready())
            .filter(|r| *r != Err(""))
    }

    /// The existing feature the active command is redefining, if any.
    pub fn editing(&self) -> Option<FeatureId> {
        self.active.as_ref().and_then(|c| c.editing())
    }

    /// Is sketch `id` drawn and pickable? The sketch being edited and the
    /// one a running dialog shows are, whatever their hidden flag says.
    pub fn sketch_shown(&self, id: FeatureId, hidden: bool) -> bool {
        (self.space_shows(hidden) && !self.isolated_away(id))
            || self.cx.active_sketch == Some(id)
            || self
                .active
                .as_ref()
                .is_some_and(|c| c.shown_sketch() == Some(id))
    }

    /// Does Enter in the open dialog close it (`Command::enter_closes`)?
    pub fn enter_closes(&self) -> bool {
        self.active.as_ref().is_none_or(|c| c.enter_closes())
    }

    pub fn request(&self) -> Request {
        self.active
            .as_ref()
            .map(|c| c.request())
            .unwrap_or_default()
    }

    /// Status bar text.
    pub fn prompt(&self) -> &str {
        let idle = if self.blank {
            "prompt_no_document"
        } else {
            "prompt_idle"
        };
        tr(self.lang, self.active.as_ref().map_or(idle, |c| c.prompt()))
    }

    /// The command that restarts every time it finishes (double-click on its
    /// button), until Esc or another command.
    pub fn sticky(&self) -> Option<&'static str> {
        self.sticky
    }

    /// The values the running command shows for the point it waits for, with
    /// the ones the user typed marked as locked. Empty when there are none.
    pub fn live_fields(&self) -> Vec<LiveField> {
        self.active
            .as_ref()
            .map_or_else(Vec::new, |c| c.live_fields())
    }

    /// Fields of the open dialog, if the active command shows one.
    pub fn dialog(&self) -> Option<Vec<Field>> {
        let cmd = self.active.as_ref()?;
        if !cmd.request().dialog {
            return None;
        }
        let mut rows = cmd.fields();
        // A member of a mode family (Measure) shows the mode row at the top.
        rows.splice(0..0, mode_row(cmd.id()));
        Some(rows)
    }

    /// What the running command draws over the view (Measure: closest
    /// points, the distance line and its value), and the kept checks that
    /// are shown (standing.rs). Empty when there is none.
    pub fn overlay(&self) -> crate::command::Overlay {
        self.over_standing(self.command_overlay())
    }

    /// What the running command alone draws over the view.
    pub fn command_overlay(&self) -> crate::command::Overlay {
        self.active
            .as_ref()
            .map_or_else(Default::default, |c| c.overlay())
    }

    /// What the running command reads where `ray` meets the model
    /// (`Command::read_at`): text beside the cursor.
    pub fn read_at(&self, ray: &kangal_kernel::geom::Ray) -> Option<String> {
        self.active.as_ref()?.read_at(&self.cx, ray)
    }

    pub fn rubber(&self) -> Vec<SketchEntity> {
        self.active.as_ref().map_or_else(Vec::new, |c| c.rubber())
    }

    /// The constraint symbols to show beside the cursor: what SmartPick would
    /// add if the point were indicated there. Empty while SmartPick is off
    /// (Shift held).
    pub fn hints(&self) -> Vec<crate::command::Hint> {
        if self.smartpick_off {
            return Vec::new();
        }
        if let (Some(aim), Some(_)) = (self.aim(), &self.active) {
            return vec![aim.kind.hint()];
        }
        self.active.as_ref().map_or_else(Vec::new, |c| c.hints())
    }

    /// The name of a part of an axis system (`Axis System.1\X Axis`) or of
    /// an arrow of the part origin (`X Axis`), as boxes and the tree show it.
    pub fn frame_name(&self, frame: &crate::reference::FrameRef) -> String {
        let part = tr(self.lang, frame.part.name_key());
        match frame.system.and_then(|s| self.cx.doc.feature(s)) {
            Some(f) => format!("{}\\{part}", f.name),
            None => part.to_owned(),
        }
    }

    /// The name of what a selection box holds, as the dialog shows it:
    /// `Pad.1`, `Line.3`, `Line.3 (end)`, `Circle.5 (centre)`, `H Axis`.
    pub fn pick_name(&self, pick: &crate::command::Pick) -> String {
        use crate::command::Pick;
        use crate::sketch::{Geom, Part};
        if let Some(name) = self.drawing_pick_name(pick) {
            return name;
        }
        if let Some(name) = self.analysis_pick_name(pick) {
            return name;
        }
        match pick {
            // A component of a product, by its instance name.
            Pick::Feature(id) if self.cx.doc.is_product() => {
                self.component_name(*id).unwrap_or_default()
            }
            Pick::Feature(id) => self
                .cx
                .doc
                .feature(*id)
                .map_or_else(String::new, |f| f.name.clone()),
            // `Pad.1\EndCap.1`, the way a box shows a face; in a
            // product after its component.
            Pick::Face(face) => self.names_on(self.holder_of(face)).face(face),
            Pick::FaceOn(on, face) => self.names_on(*on).face(face),
            // `Sketch.1\Axis.5`, `Sketch.1\Line.3`.
            Pick::Element(sketch, id) => {
                let feature = self.cx.doc.feature(*sketch);
                let kind = match feature.map(|f| &f.kind) {
                    Some(FeatureKind::Sketch(s)) => match s.element(*id) {
                        Some(e) if e.role == crate::sketch::ElementRole::Axis => "name_axis",
                        Some(e) => match e.curve {
                            SketchEntity::Line { .. } => "name_line",
                            SketchEntity::Circle { .. } => "name_circle",
                            SketchEntity::Arc { .. } => "name_arc",
                            SketchEntity::Point { .. } => "name_point",
                            SketchEntity::Spline { .. } => "name_spline",
                            SketchEntity::Ellipse { .. } => "name_ellipse",
                        },
                        None => "name_line",
                    },
                    _ => "name_line",
                };
                let sketch = feature.map_or_else(String::new, |f| f.name.clone());
                format!("{sketch}\\{}.{}", tr(self.lang, kind), id.0)
            }
            // `Axis System.1\X Axis`; the part origin's `X Axis`.
            Pick::Frame(frame) => self.frame_name(frame),
            // `3 elements`, as multi-selection boxes show it.
            Pick::Several(1) => format!("1 {}", tr(self.lang, "name_element")),
            Pick::Several(n) => format!("{n} {}", tr(self.lang, "name_elements")),
            Pick::Point(p) => crate::command::FieldValue::ReadingPoint {
                v: p.to_array(),
                approx: false,
            }
            .reading_text_in(&self.cx.options.reading_format())
            .unwrap_or_default(),
            Pick::Sub(feature, sub) => {
                let names = self.names_on(*feature);
                // On a solid of another document `feature` is that solid.
                let shape = self.cx.build.shape(*feature);
                let owner = match shape.filter(|s| names.of_another() && s.has(*sub)) {
                    Some(shape) => shape.owner(&shape.name_of(*sub)),
                    None => *feature,
                };
                names.sub(owner, *sub)
            }
            Pick::Sketch(r) => {
                let element = |id: ElementId| {
                    let kind = self
                        .cx
                        .active_sketch
                        .and_then(|s| self.cx.doc.sketch(s))
                        .and_then(|s| s.element(id))
                        .map(|e| match e.curve {
                            SketchEntity::Line { .. } => "name_line",
                            SketchEntity::Circle { .. } => "name_circle",
                            SketchEntity::Arc { .. } => "name_arc",
                            SketchEntity::Point { .. } => "name_point",
                            SketchEntity::Spline { .. } => "name_spline",
                            SketchEntity::Ellipse { .. } => "name_ellipse",
                        })
                        .unwrap_or("name_line");
                    format!("{}.{}", tr(self.lang, kind), id.0)
                };
                match (r.geom, r.part) {
                    (Geom::Origin, _) => tr(self.lang, "name_origin").to_owned(),
                    (Geom::HAxis, _) => tr(self.lang, "name_h_axis").to_owned(),
                    (Geom::VAxis, _) => tr(self.lang, "name_v_axis").to_owned(),
                    (Geom::Element(id), Part::Curve) => element(id),
                    (Geom::Element(id), part) => {
                        let which = match part {
                            Part::Start => "name_start",
                            Part::End => "name_end",
                            Part::Through(k) => {
                                return format!(
                                    "{} ({} {k})",
                                    element(id),
                                    tr(self.lang, "name_through")
                                );
                            }
                            Part::Handle(k) => {
                                return format!(
                                    "{} ({} {k})",
                                    element(id),
                                    tr(self.lang, "name_handle")
                                );
                            }
                            Part::FarSide => "name_far_side",
                            _ => "name_center",
                        };
                        format!("{} ({})", element(id), tr(self.lang, which))
                    }
                }
            }
        }
    }

    /// The dimension the running command is about to place, with its current
    /// value, and where its value follows the cursor (sketch coordinates).
    pub fn dimension_preview(&self) -> Option<(crate::sketch::ConstraintKind, DVec2)> {
        let cmd = self.active.as_ref()?;
        let (kind, at) = cmd.dimension_preview()?;
        let sketch = self.cx.doc.sketch(self.cx.active_sketch?)?;
        // A dimension already made is shown as it stands.
        if let Some(c) = cmd.placing().and_then(|id| sketch.constraint(id)) {
            // An angle goes to the sector the cursor is in.
            let there = constrain::angle_sector::at(sketch, &c.kind, at);
            return Some((there.unwrap_or_else(|| c.kind.clone()), at));
        }
        let mut kind = constrain::on_current_branch(sketch, kind);
        if let Some(v) = constrain::measure(sketch, &kind) {
            kind.set_value(v);
        }
        Some((kind, at))
    }

    /// The dimension whose value the running command is placing, while it
    /// follows the cursor: the view draws it as the preview, not where it
    /// stands.
    pub fn placing_dimension(&self) -> Option<ConstraintId> {
        self.dimension_preview()?;
        self.active.as_ref()?.placing()
    }

    /// The document as text, for the front end to store on a `FileRequest::Save`.
    pub fn document_text(&self) -> String {
        self.cx.doc.to_json()
    }

    /// Lets the running command read what the workspace answered between
    /// events (the Data dialogs' lists).
    pub(crate) fn sync_active(&mut self) {
        if let Some(cmd) = self.active.as_mut() {
            cmd.sync(&mut self.cx);
        }
    }

    pub fn enabled(&self, id: &str) -> bool {
        let id = crate::workbench::aliases()
            .iter()
            .find(|a| a.0 == id)
            .map_or(id, |a| a.1);
        let Some(info) = command_info(id) else {
            return false;
        };
        if crate::interface::run::is_interface_command(id) {
            return self.interface_enabled(id);
        }
        if info.workbench.is_some_and(|w| w != self.cx.workbench) {
            return false;
        }
        if self.cx.read_only.is_some() && !crate::file_management::read_only_allows(id) {
            return false;
        }
        // The Data commands need a vault (File > New Vault and Open Vault make one).
        if crate::vault_bridge::needs_vault(id) && !self.cx.vault.open {
            return false;
        }
        if id == "asm_take_found" && !self.has_found_others() {
            return false;
        }
        if let Some(on) = self.workspace_enabled(id) {
            return on;
        }
        if info.in_every_document {
            return true;
        }
        if let Some(on) = self.product_enabled(id, info.workbench.is_some()) {
            return on;
        }
        if let Some(on) = self.drawing_enabled(id, info.workbench.is_some()) {
            return on;
        }
        if let Some(on) = self.analysis_enabled(id, info.workbench.is_some()) {
            return on;
        }
        if let Some(on) = self.graph_enabled(id, info.workbench.is_some()) {
            return on;
        }
        if let Some(on) = self.selection_command_enabled(id) {
            return on;
        }
        if let Some(on) = self.artisan_enabled(id) {
            return on;
        }
        if tool_options().contains(&id) {
            return self.option_row(id).is_some();
        }
        match id {
            // Not past the step that made a parked command's sketch.
            "undo" => {
                self.cx.doc.can_undo()
                    && self
                        .undo_floor()
                        .is_none_or(|floor| self.cx.doc.undo_depth() > floor)
            }
            "redo" => self.cx.doc.can_redo(),
            "delete" => match self.cx.active_sketch {
                Some(sketch) => {
                    !self.cx.selected_elements(sketch).is_empty()
                        || !self.cx.selected_constraints(sketch).is_empty()
                }
                None => self
                    .cx
                    .selected_features()
                    .any(|s| self.cx.doc.deletable(s)),
            },
            "update_diagnosis" => !self.cx.build.errors.is_empty(),
            "mend_picks" => {
                self.cx.doc.is_part()
                    && self.cx.active_sketch.is_none()
                    && !self.cx.build.errors.is_empty()
            }
            "update" => self.needs_update() || self.has_linked_files(),
            // Of a product: every part in it (workspace_kept.rs).
            "compute_again" => {
                (self.cx.doc.is_part() || self.is_product()) && self.cx.active_sketch.is_none()
            }
            // A graph is a feature of the part, not of the sketch being
            // edited; products and drawings refuse it above.
            "artisan_create" => self.cx.active_sketch.is_none(),
            "sketch_isolate" => self
                .cx
                .active_sketch
                .is_some_and(|s| !self.linked_selection(s).is_empty()),
            // Of Part Design and, above, of a product: not in a sketch.
            "hide_show" => {
                self.cx.workbench == WorkbenchId::PartDesign
                    && (self.cx.selected_features().next().is_some() || self.origin_axis_selected())
            }
            "center_graph" | "reframe_on" => self.cx.selected_features().next().is_some(),
            "object_properties" => crate::properties_target::targets(&self.cx).is_ok(),
            // Tree operations (features.md §15).
            "copy" => self.can_copy(),
            "cut" => {
                let set = self.cuttable();
                !set.is_empty() && set.iter().all(|&id| self.cx.doc.deletable(id))
            }
            "paste" => !self.cx.clipboard.is_empty(),
            // A copied solid alone (an Artisan body) pastes only As Result.
            "paste_special" => {
                !self.cx.clipboard.is_empty() || !self.cx.clipboard.results.is_empty()
            }
            "result_alone" | "result_release" => self.selected_of_result().is_some(),
            "parents_children" => self.cx.selected_features().next().is_some(),
            "replace_solid" => self.replaceable_solid().is_some(),
            "rename" => {
                self.cx.selected_features().count() == 1
                    && crate::properties_target::targets(&self.cx).is_ok()
            }
            "define_in_work_object" => self.cx.selected_features().any(|id| {
                self.cx.doc.container_of(id).is_some()
                    && self
                        .cx
                        .doc
                        .feature(id)
                        .is_some_and(|f| !matches!(f.kind, crate::doc::FeatureKind::Plane(_)))
            }),
            // With nothing selected the dialog opens with empty boxes; with
            // features selected, one of them must be a sketch (the tree's
            // contextual menu of a pad greys it out).
            "change_sketch_support" => {
                let mut selected = self.cx.selected_features().peekable();
                selected.peek().is_none() || selected.any(|id| self.cx.doc.sketch(id).is_some())
            }
            _ => true,
        }
    }

    /// Do the views paint the selection in the selection colour now? Not while
    /// the Properties window previews colours of the selected objects.
    pub fn paints_selection(&self) -> bool {
        self.active.as_ref().is_none_or(|c| c.paints_selection())
    }

    /// Why command `id` is greyed out now, as an i18n key, when the reason is
    /// worth telling (Properties without an object to work on).
    pub fn disabled_reason(&self, id: &str) -> Option<&'static str> {
        if self.cx.read_only.is_some() && !crate::file_management::read_only_allows(id) {
            return self.cx.read_only;
        }
        if let Some(why) = self.workspace_disabled_reason(id) {
            return Some(why);
        }
        match id {
            "object_properties" => crate::properties_target::targets(&self.cx).err(),
            "artisan_leave" | "fit_graph" if !self.enabled(id) => {
                Some(crate::artisan_workbench::NO_GRAPH)
            }
            _ => self.analysis_no_use(id),
        }
    }

    /// The point the cursor snaps to within `tol` (sketch units), or `p` itself.
    pub fn snap(&self, p: DVec2, tol: f64) -> DVec2 {
        self.snap_target(p, tol).0
    }

    /// The snapped point and the sketch point it snapped to, if any.
    /// Existing points win over the solid's corners and edges, and those
    /// over the grid (`snap_hit`).
    pub fn snap_target(&self, p: DVec2, tol: f64) -> (DVec2, Option<Ref>) {
        match self.snap_hit(p, tol) {
            (q, crate::session_projection::SnapTarget::Sketch(r)) => (q, Some(r)),
            (q, _) => (q, None),
        }
    }
}
