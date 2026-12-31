// SPDX-License-Identifier: AGPL-3.0-or-later
//! Clicks, picks and hovering in the view and the tree, and the selection they
//! change.

use super::{Refusal, Session, ZOOM_AREA_MIN};
use crate::command::{Command, Flow, SelFilter, SelItem, ViewRequest};
use crate::doc::FeatureId;
use crate::journal::Step;
use crate::naming::SubRef;
use crate::sketch::{ConstraintId, ElementId, Ref};
use crate::workbench::WorkbenchId;
use glam::{DVec2, DVec3};

impl Session {
    /// Would a click on `item` in the 3D view do something: select it, or,
    /// while a command waits for a selection, be taken by that command? It must
    /// also pass the User Selection Filter. Front ends use this to pick and
    /// preselect only what can be picked.
    pub fn pickable(&self, item: &SelItem) -> bool {
        // What the view shows then is not of the document.
        if self.scene().is_some() {
            return false;
        }
        if !self.cx.filter.allows(&self.cx.doc, &self.cx.build, item)
            || !self.cx.selecting.scope.holds(&self.cx, item)
        {
            return false;
        }
        match &self.active {
            // Geometry of another component, while the part is edited in
            // context: what it would become is known once it is copied
            // (`adopt_for`, on the click).
            Some(cmd) if cmd.request().pick.is_some() && self.is_context_pick(item) => {
                self.context_geometry(item)
            }
            Some(cmd) if cmd.request().pick.is_some() => {
                self.wanted(cmd.as_ref(), item.clone()).is_some()
            }
            _ => true,
        }
    }

    /// Whether the running command's active box takes `item` without
    /// refusing it (`Command::prefers`); true when nothing asks.
    pub fn prefers(&self, item: &SelItem) -> bool {
        self.active
            .as_ref()
            .is_none_or(|c| c.request().pick.is_none() || c.prefers(&self.cx, item))
    }

    /// What `cmd` takes when `item` is offered to it: the item itself, or for a
    /// face, edge or vertex, the feature it belongs to.
    pub(crate) fn wanted(&self, cmd: &dyn Command, item: SelItem) -> Option<SelItem> {
        let filter = cmd.request().pick?;
        if self.cx.accepts(filter, &item) {
            return Some(item);
        }
        // An edge beside the face that was meant must not stand for the whole
        // body: the faces chosen so far would be lost.
        if filter == SelFilter::FaceOrBody {
            return None;
        }
        match item {
            SelItem::Sub { feature, .. } => {
                let owner = SelItem::Feature(feature);
                self.cx.accepts(filter, &owner).then_some(owner)
            }
            _ => None,
        }
    }

    /// Offers a clicked object to the active command, or selects it.
    pub(super) fn offer(&mut self, item: SelItem, additive: bool) {
        if let Some(mut cmd) = self.active.take() {
            // Geometry of another component becomes an external reference
            // of the part, when the command takes it (in-context.md).
            let item = if self.is_context_pick(&item) {
                match self.adopt_for(cmd.as_ref(), &item) {
                    Some(item) => item,
                    None => {
                        self.active = Some(cmd);
                        if self.is_kept_back(&item) {
                            self.error = Some("err_ref_external_only");
                        }
                        return;
                    }
                }
            } else {
                item
            };
            let (flow, refused) = match self.wanted(cmd.as_ref(), item.clone()) {
                Some(item) => {
                    let flow = cmd.pick(&mut self.cx, &item);
                    self.follow_pick_into_study();
                    (flow, cmd.take_refusal())
                }
                None => (Flow::Continue, cmd.refusal(&self.cx, &item)),
            };
            self.settle(cmd, flow);
            // A box that refuses a click says why.
            if refused.is_some() {
                self.error = refused;
            }
        } else if matches!(
            self.cx.workbench,
            WorkbenchId::PartDesign
                | WorkbenchId::Assembly
                | WorkbenchId::Drafting
                | WorkbenchId::Analysis
                | WorkbenchId::DesignGraph
        ) {
            // The user selects now: what the last OK made is no longer the
            // selection it left (Insert Geometrical Set takes a selection,
            // not that one).
            self.cx.committed = None;
            self.toggle(item, additive);
            // A row of another case makes that case the current one.
            self.follow_selected_study();
        }
    }

    /// An object was clicked in the tree or the 3D view.
    pub fn click(&mut self, id: FeatureId, additive: bool) {
        let _rec = self.rec(|s| {
            (!s.journal_quiet()).then_some(Step::Click {
                feature: id,
                additive,
                at: None,
            })
        });
        self.offer(SelItem::Feature(id), additive);
    }

    /// A face, edge or vertex of a feature's result was clicked in the 3D view.
    pub fn click_sub(&mut self, feature: FeatureId, sub: SubRef, additive: bool) {
        // A mesh has no faces to name: the click takes it whole.
        if let Some(shape) = self.cx.build.shape(feature).filter(|s| s.is_mesh()) {
            let id = shape.feature;
            return self.click(id, additive);
        }
        let _rec = self.rec(|s| s.sub_step(feature, sub, additive, None));
        if let Some(item) = self.sub_item(feature, sub) {
            self.offer(item, additive);
        }
    }

    /// Like `click`, with the model point `at` where the cursor ray meets the
    /// object (a plane): a command that places something at the click
    /// (Hole) uses it.
    pub fn click_at(&mut self, id: FeatureId, at: DVec3, additive: bool) {
        let _rec = self.rec(|_| {
            Some(Step::Click {
                feature: id,
                additive,
                at: Some(at.to_array()),
            })
        });
        self.cx.pick_at = Some(at);
        self.click(id, additive);
        self.cx.pick_at = None;
    }

    /// Like `click_sub`, with the model point `at` where the cursor ray meets
    /// the face. The front end may give it from the display mesh: commands
    /// project it onto the exact surface.
    pub fn click_sub_at(&mut self, feature: FeatureId, sub: SubRef, at: DVec3, additive: bool) {
        let _rec = self.rec(|s| s.sub_step(feature, sub, additive, Some(at)));
        self.cx.pick_at = Some(at);
        self.click_sub(feature, sub, additive);
        self.cx.pick_at = None;
    }

    /// The selectable object for a face, edge or vertex of the solid that
    /// holds `feature`'s result (a body, or any pad or pocket in it): it
    /// belongs to the feature that made it (`Shape::owner`), so the tree
    /// highlights that feature.
    pub fn sub_item(&self, feature: FeatureId, sub: SubRef) -> Option<SelItem> {
        let shape = self.cx.build.shape(feature)?;
        if shape.is_mesh() {
            return Some(SelItem::Feature(shape.feature));
        }
        let name = shape.name_of(sub);
        // In a product (or an analysis of one) a face stands for its
        // component: the names inside are the part's.
        let of_product = self.cx.doc.is_product()
            || (self.cx.analysis.source.as_ref()).is_some_and(|s| s.is_product());
        let feature = if of_product || crate::product::is_context_item(shape.feature) {
            shape.feature
        } else {
            shape.owner(&name)
        };
        Some(SelItem::Sub { feature, name })
    }

    /// An element of the sketch being edited was clicked.
    /// While a command waits for sketch geometry, the click goes to it.
    pub fn click_element(&mut self, id: ElementId, additive: bool) {
        let Some(sketch) = self.cx.active_sketch else {
            return;
        };
        let _rec = self.rec(|s| {
            (!s.journal_quiet()).then_some(Step::ClickElement {
                sketch,
                element: id,
                additive,
            })
        });
        let item = SelItem::Element { sketch, id };
        if self.active.is_some() {
            self.offer(item, additive);
        } else {
            self.toggle(item, additive);
        }
    }

    /// An element of a sketch shown in Part Design (not being edited) was
    /// clicked: a running command that waits for one (Shaft's Axis) takes
    /// it; otherwise the click stands for the sketch. In the Sketcher it is
    /// `click_element`.
    pub fn click_sketch_element(&mut self, sketch: FeatureId, id: ElementId, additive: bool) {
        let _rec = self.rec(|_| {
            Some(Step::ClickElement {
                sketch,
                element: id,
                additive,
            })
        });
        if self.cx.active_sketch == Some(sketch) {
            return self.click_element(id, additive);
        }
        let item = SelItem::Element { sketch, id };
        let taken = self
            .active
            .as_ref()
            .is_some_and(|c| self.wanted(c.as_ref(), item.clone()).is_some());
        if taken {
            self.offer(item, additive);
        } else {
            self.click(sketch, additive);
        }
    }

    /// A part of an axis system (its origin, an axis, a plane) was clicked
    /// in the tree or the 3D view, or an arrow of the part origin
    /// (features.md §18): offered to the running command, else selected.
    pub fn click_frame(&mut self, frame: crate::reference::FrameRef, additive: bool) {
        let _rec = self.rec(|_| Some(Step::ClickFrame { frame, additive }));
        if frame
            .system
            .is_some_and(|s| self.cx.doc.feature(s).is_none())
        {
            return;
        }
        self.offer(SelItem::Frame(frame), additive);
    }

    /// A point the running command offers in the view (its overlay
    /// handles: a pattern's instance, removed or restored by the click) was
    /// clicked, by its index.
    pub fn click_handle(&mut self, index: usize) {
        self.catch_up();
        let rec = self.rec(|s| {
            (s.active.is_some() && !s.journal_quiet()).then_some(Step::ClickHandle { index })
        });
        let Some(mut cmd) = self.active.take() else {
            return;
        };
        let taken = cmd.click_handle(&mut self.cx, index);
        self.active = Some(cmd);
        if taken {
            self.error = None;
            self.refresh();
        } else {
            rec.discard();
        }
    }

    /// Does the running command move its overlay handles by drags in the
    /// view (Control Points)?
    pub fn drags_handles(&self) -> bool {
        self.active.as_ref().is_some_and(|c| c.drags_handles())
    }

    /// A point the running command offers in the view (its overlay
    /// handles) was dragged by `by` mm, in the plane through it square to
    /// the view: Control Points moves the control point by it.
    pub fn drag_handle(&mut self, index: usize, by: DVec3) {
        self.catch_up();
        let rec = self.rec(|s| {
            (s.active.is_some() && !s.journal_quiet()).then_some(Step::DragHandle {
                index,
                by: by.to_array(),
            })
        });
        if !by.is_finite() {
            rec.discard();
            return;
        }
        let Some(mut cmd) = self.active.take() else {
            return;
        };
        let taken = cmd.drag_handle(&mut self.cx, index, by);
        self.active = Some(cmd);
        if taken {
            self.error = None;
            self.refresh();
        } else {
            rec.discard();
        }
    }

    /// Moves what the running command has picked in the view by one of its
    /// steps, the way `way` points (an arrow key): kept as the drag it stands
    /// for. Returns whether there was such a step.
    pub fn step_handle(&mut self, way: DVec3) -> bool {
        self.catch_up();
        let step = (self.active.as_ref()).and_then(|c| c.step_handle(way));
        if let Some((index, by)) = step.filter(|s| s.1.is_finite()) {
            self.drag_handle(index, by);
            return true;
        }
        false
    }

    /// Does the running command follow its handle while it is dragged
    /// (`Command::drags_live`)?
    pub fn drags_live(&self) -> bool {
        self.active.as_ref().is_some_and(|c| c.drags_live())
    }

    /// A step of a live drag of a handle by `by`: nothing is recorded and
    /// nothing updated, only the picture follows.
    pub fn drag_live(&mut self, index: usize, by: DVec3) {
        if by.is_finite() && self.drags_live() {
            self.with_command(|c, cx| c.drag_handle(cx, index, by));
        }
    }

    /// A point of the sketch being edited (a line end, a circle centre) was
    /// clicked.
    pub fn click_point(&mut self, at: Ref, additive: bool) {
        let Some(sketch) = self.cx.active_sketch else {
            return;
        };
        let _rec = self.rec(|_| Some(Step::ClickPoint { at, additive }));
        let item = SelItem::Point { sketch, at };
        if self.active.is_some() {
            self.offer(item, additive);
        } else {
            self.toggle(item, additive);
        }
    }

    /// The value of a dimension was dragged to `at` (sketch coordinates).
    /// Part of a drag started with `drag_start`.
    pub fn drag_label(&mut self, id: ConstraintId, at: DVec2) {
        let _rec = self.rec(|_| {
            Some(Step::DragLabel {
                constraint: id,
                x: at.x,
                y: at.y,
            })
        });
        // Kept relative to the measured geometry, so it moves with it.
        if let Some(sketch) = self
            .cx
            .active_sketch
            .and_then(|s| self.cx.doc.sketch_mut(s))
        {
            sketch.place_label(id, at);
        }
    }

    /// The symbol of a constraint of the sketch being edited was clicked.
    pub fn click_constraint(&mut self, id: ConstraintId, additive: bool) {
        if let (None, Some(sketch)) = (&self.active, self.cx.active_sketch) {
            let _rec = self.rec(|_| {
                Some(Step::ClickConstraint {
                    constraint: id,
                    additive,
                })
            });
            self.toggle(SelItem::Constraint { sketch, id }, additive);
        }
    }

    /// [`Self::click_constraint`] that says why nothing happened: constraints
    /// are selected only while no command runs.
    pub fn try_click_constraint(
        &mut self,
        id: ConstraintId,
        additive: bool,
    ) -> Result<(), Refusal> {
        if self.active_id().is_some() {
            return Err(Refusal {
                key: "refuse_constraint_while_command",
                command: None,
            });
        }
        self.click_constraint(id, additive);
        Ok(())
    }

    /// [`Self::edit_constraint`] that says why nothing happened: a set held
    /// together has no definition to edit.
    pub fn try_edit_constraint(&mut self, id: ConstraintId) -> Result<(), Refusal> {
        self.edit_constraint(id);
        if matches!(self.active_id(), Some("dimension_edit" | "sketch_pattern")) {
            Ok(())
        } else {
            Err(Refusal {
                key: "refuse_not_a_dimension",
                command: None,
            })
        }
    }

    /// An element of the sketch being edited (`at` its curve or a point of
    /// it) was double-clicked: its definition opens. An element that follows
    /// the 3D geometry, the origin and the axes do nothing.
    pub fn edit_point(&mut self, at: Ref) {
        let Some(sketch) = self.cx.active_sketch else {
            return;
        };
        if self.active.is_some() {
            return;
        }
        let Some(cmd) = (crate::registry::openers().edit_point)(&self.cx, sketch, at) else {
            return;
        };
        let _rec = self.rec(|_| Some(Step::EditPoint { at }));
        self.note_command_start();
        self.cx.selection = vec![SelItem::Point { sketch, at }];
        self.active = Some(cmd);
        self.begin_field_formulas();
        self.refresh();
    }

    /// [`Self::edit_point`] that says why nothing happened.
    pub fn try_edit_point(&mut self, at: Ref) -> Result<(), Refusal> {
        self.edit_point(at);
        if matches!(
            self.active_id(),
            Some("point_edit" | "element_edit" | "spline_edit")
        ) {
            Ok(())
        } else {
            Err(Refusal {
                key: "refuse_not_a_point",
                command: None,
            })
        }
    }

    /// [`Self::command_drag_start`] that says why the running command (or the
    /// lack of one) does not take the drag.
    pub fn try_command_drag_start(&mut self, p: DVec2, tol: f64) -> Result<(), Refusal> {
        if self.command_drag_start(p, tol) {
            return Ok(());
        }
        Err(match self.active_id() {
            None => Refusal {
                key: "refuse_drag_no_command",
                command: None,
            },
            Some(id) => Refusal {
                key: "refuse_drag_not_taken",
                command: Some(id),
            },
        })
    }

    fn toggle(&mut self, item: SelItem, additive: bool) {
        // The click's point, if the front end gave one, goes with the item.
        self.picked_at
            .retain(|(s, _)| *s != item && self.cx.selection.contains(s));
        if !additive {
            self.picked_at.clear();
        }
        if let Some(at) = self.cx.pick_at {
            self.picked_at.push((item.clone(), at));
        }
        if !additive {
            self.cx.selection = vec![item];
        } else if let Some(i) = self.cx.selection.iter().position(|s| *s == item) {
            self.cx.selection.remove(i);
            self.picked_at.retain(|(s, _)| *s != item);
        } else {
            self.cx.selection.push(item);
        }
    }

    /// Where a selected item was clicked in the 3D view, while it stays
    /// selected.
    pub(super) fn picked_point(&self, item: &SelItem) -> Option<DVec3> {
        if !self.cx.selection.contains(item) {
            return None;
        }
        self.picked_at
            .iter()
            .find(|(s, _)| s == item)
            .map(|(_, at)| *at)
    }

    /// A selection trap caught `items` (features in Part Design, elements of
    /// the sketch being edited in the Sketcher). Replaces the selection, or adds
    /// to it when `additive`; items the User Selection Filter refuses are left
    /// out. While a command's box waits for objects they go into the box
    /// ([`Self::select_items`]).
    pub fn select_trapped(&mut self, items: Vec<SelItem>, additive: bool) {
        let op = if additive {
            crate::selecting::SelectOp::Add
        } else {
            crate::selecting::SelectOp::Replace
        };
        self.select_items(items, op);
    }

    /// Forgets where `items` were clicked, and what is selected no more.
    pub(super) fn forget_points(&mut self, items: &[SelItem]) {
        self.picked_at
            .retain(|(s, _)| !items.contains(s) && self.cx.selection.contains(s));
    }

    /// Empty space was clicked.
    pub fn click_empty(&mut self) {
        if self.active.is_none() {
            let _rec = self.rec(|_| Some(Step::ClickEmpty));
            self.cx.selection.clear();
            self.cx.committed = None;
        }
    }

    /// The running command waits for a rectangle dragged in the view (Zoom
    /// Area): front ends take a primary drag as that rectangle.
    pub fn wants_area(&self) -> bool {
        self.active.as_ref().is_some_and(|c| c.wants_area())
    }

    /// A rectangle was dragged in the view for the running command that waits
    /// for one (Zoom Area): `a` and `b` are two opposite corners as fractions
    /// of the view (0..1, origin at the top left). The command ends. A
    /// rectangle smaller than [`ZOOM_AREA_MIN`] of the view in either
    /// direction (a click) only ends it. Camera moves are not journalled.
    /// Returns whether the camera was asked to move.
    pub fn drag_area(&mut self, a: DVec2, b: DVec2) -> bool {
        if !self.wants_area() {
            return false;
        }
        let min = a.min(b).clamp(DVec2::ZERO, DVec2::ONE);
        let max = a.max(b).clamp(DVec2::ZERO, DVec2::ONE);
        let big = (max - min).min_element() >= ZOOM_AREA_MIN;
        self.cancel();
        if big {
            self.cx.request_view(ViewRequest::ZoomArea { min, max });
        }
        big
    }

    /// A double-click on the sketch plane, after the clicks it consists of
    /// were reported as `point`s: ends a command that takes any number of
    /// points (Profile).
    pub fn double_click(&mut self) {
        let _rec = self.rec(|s| s.active.is_some().then_some(Step::DoubleClick));
        if let Some(mut cmd) = self.active.take() {
            let flow = cmd.finish(&mut self.cx);
            self.settle(cmd, flow);
        }
    }

    /// The cursor moved on the sketch plane.
    pub fn hover(&mut self, p: DVec2, tol: f64) {
        let tol = self.smartpick_tol(tol);
        let p = self.snap(p, tol);
        if let Some(cmd) = &mut self.active {
            cmd.hover_within(p, tol);
        }
    }
}
