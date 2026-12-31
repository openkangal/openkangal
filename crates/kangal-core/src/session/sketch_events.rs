// SPDX-License-Identifier: AGPL-3.0-or-later
//! Events of the Sketcher: element roles, constraints, dragging, the cursor
//! point and SmartPick (docs/design/sketch-inference.md).

use super::Session;
use crate::command::{Flow, SelItem};
use crate::constrain::{self, Drag};
use crate::journal::Step;
use crate::sketch::ConstraintId;
use glam::DVec2;

impl Session {
    /// Sketch Tools: with sketch elements selected, gives them `role`; with none,
    /// makes it the role of the elements drawn next (Construction / Standard
    /// Element).
    pub(super) fn set_element_role(&mut self, role: crate::sketch::ElementRole) {
        let Some(sketch) = self.cx.active_sketch else {
            return;
        };
        let ids = self.cx.selected_elements(sketch);
        if ids.is_empty() {
            self.cx.element_mode = role;
            return;
        }
        self.cx.doc.checkpoint();
        if let Some(s) = self.cx.doc.sketch_mut(sketch) {
            for id in ids {
                s.set_role(id, role);
            }
        }
        self.refresh();
    }

    /// Construction / Standard Element: with sketch elements selected, turns
    /// them all to Standard when they are all Construction and to Construction
    /// otherwise; with none, flips the type of the elements drawn next.
    pub(super) fn toggle_element_role(&mut self) {
        use crate::sketch::ElementRole;
        let to = if self.construction_on() {
            ElementRole::Standard
        } else {
            ElementRole::Construction
        };
        self.set_element_role(to);
    }

    /// Is the Construction / Standard toggle "on" (Construction)? The selected
    /// elements decide when there are some, the mode for the next ones if not.
    pub(super) fn construction_on(&self) -> bool {
        use crate::sketch::ElementRole;
        let Some(sketch) = self.cx.active_sketch else {
            return self.cx.element_mode == ElementRole::Construction;
        };
        let ids = self.cx.selected_elements(sketch);
        match self.cx.doc.sketch(sketch) {
            Some(sk) if !ids.is_empty() => ids.iter().all(|id| {
                sk.element(*id)
                    .is_some_and(|e| e.role == ElementRole::Construction)
            }),
            _ => self.cx.element_mode == ElementRole::Construction,
        }
    }

    /// A dimension of the sketch being edited was double-clicked: edit its value.
    pub fn edit_constraint(&mut self, id: ConstraintId) {
        let Some(sketch) = self.cx.active_sketch else {
            return;
        };
        let edit = crate::registry::openers().edit_constraint;
        let Some(cmd) = self.cx.doc.sketch(sketch).and_then(|s| edit(sketch, s, id)) else {
            return;
        };
        {
            let _rec = self.rec(|_| Some(Step::EditConstraint { constraint: id }));
            self.cancel();
            self.note_command_start();
            self.cx.selection = vec![SelItem::Constraint { sketch, id }];
            self.active = Some(cmd);
            self.begin_field_formulas();
            self.refresh();
        }
    }

    /// Edit formula on a dimension: its edit dialog opens with the formula
    /// line of the value row open (`Cx::formula_open`).
    pub fn edit_constraint_formula(&mut self, id: ConstraintId) {
        self.edit_constraint(id);
        if self.active_id() == Some("dimension_edit") {
            self.cx.formula_open = Some("f_value");
        }
    }

    /// Deactivate / Activate of a constraint of the sketch being
    /// edited (its contextual menu): a deactivated constraint stays in the
    /// sketch but is not solved. One undo step; returns whether the constraint
    /// exists.
    pub fn set_constraint_deactivated(&mut self, id: ConstraintId, deactivated: bool) -> bool {
        let Some(sketch) = self.cx.active_sketch else {
            return false;
        };
        let now = self
            .cx
            .doc
            .sketch(sketch)
            .and_then(|s| s.constraint(id))
            .map(|c| c.deactivated);
        match now {
            None => false,
            Some(d) if d == deactivated => true,
            Some(_) if self.refuses_edit() => false,
            Some(_) => {
                self.cx.doc.checkpoint();
                if let Some(c) = self
                    .cx
                    .doc
                    .sketch_mut(sketch)
                    .and_then(|s| s.constraints.iter_mut().find(|c| c.id == id))
                {
                    c.deactivated = deactivated;
                }
                self.refresh();
                true
            }
        }
    }

    /// A drag of sketch geometry begins (no command running, Sketcher only).
    /// The whole drag is one undo step. Returns whether dragging is possible.
    pub fn drag_start(&mut self) -> bool {
        if self.active.is_some() || self.cx.active_sketch.is_none() || self.refuses_edit() {
            return false;
        }
        let _rec = self.rec(|_| Some(Step::DragStart));
        self.cx.doc.checkpoint();
        true
    }

    /// The dragged points moved: solve the sketch being edited pulling them
    /// towards their targets, as far as the constraints allow.
    pub fn drag(&mut self, targets: &[Drag]) {
        if self.active.is_some() {
            return;
        }
        let _rec = self.rec(|_| Some(Self::drag_step(targets)));
        if let Some(sketch) = self
            .cx
            .active_sketch
            .and_then(|id| self.cx.doc.sketch_mut(id))
        {
            constrain::solve(sketch, targets);
        }
    }

    /// The drag ended: full solve with diagnosis and update.
    pub fn drag_end(&mut self) {
        let _rec = self.rec(|_| Some(Step::DragEnd));
        self.refresh();
    }

    /// Shift while sketching: SmartPick is off, so a creation tool
    /// neither snaps (to geometry or the grid) nor detects alignments and
    /// tangencies: the point lands where it was indicated. Front ends report
    /// the key's state with every frame.
    pub fn set_smartpick_off(&mut self, off: bool) {
        self.smartpick_off = off;
    }

    /// The snapping distance a point indicated now is used with: none for a
    /// creation tool while SmartPick is off. Tools that pick a curve by the
    /// click (trims, Break, Corner) keep it, as they find the curve with it.
    /// Resolved before the journal records the point, so a replay places
    /// it the same way.
    pub(super) fn smartpick_tol(&self, tol: f64) -> f64 {
        let creating = self.active_id().is_some_and(|id| GATED_TOOLS.contains(&id));
        if self.smartpick_off && creating {
            0.0
        } else {
            tol
        }
    }

    /// A point was indicated on the sketch plane; `tol` is the snapping distance.
    pub fn point(&mut self, p: DVec2, tol: f64) {
        let tol = self.smartpick_tol(tol);
        self.record_forced_snap();
        let _rec = self.rec(|s| {
            (s.active.is_some() && !s.journal_quiet()).then_some(Step::Point {
                x: p.x,
                y: p.y,
                tol,
            })
        });
        let (p, target) = self.snap_hit(p, tol);
        let aim = self.aim();
        self.free_snap();
        if let Some(mut cmd) = self.active.take() {
            let mut refused = None;
            let flow = if cmd.request().point {
                // A point or a curve of the sketch is handed to the tool to
                // constrain to; a corner or edge of the solid only places
                // the point (sketch-projection.md, "Snapping").
                self.cx.snapped = self.snap_ref(target);
                self.cx.aim = aim;
                self.cx.pick_tol = tol;
                let flow = cmd.point(&mut self.cx, p);
                refused = cmd.take_refusal();
                self.cx.snapped = None;
                self.cx.aim = None;
                self.cx.pick_tol = 0.0;
                flow
            } else {
                Flow::Continue
            };
            self.settle(cmd, flow);
            // A click that could not be taken says why.
            if refused.is_some() {
                self.error = refused;
            }
        }
    }

    /// The button was pressed at `p` on the sketch plane and dragged while a
    /// command runs; `tol` is the snapping distance. Returns whether the
    /// command takes the drag (Profile: a tangent arc from the end of its
    /// chain). If it does, report the cursor with `hover` and the release
    /// with `command_drag_end`; if not, the drag means nothing.
    pub fn command_drag_start(&mut self, p: DVec2, tol: f64) -> bool {
        let rec = self.rec(|_| {
            Some(Step::CommandDragStart {
                x: p.x,
                y: p.y,
                tol,
            })
        });
        let taken = match self.active.as_mut() {
            Some(cmd) if cmd.request().point => cmd.drag_start(&self.cx, p, tol),
            _ => false,
        };
        if taken {
            self.hover(p, tol);
        } else {
            rec.discard();
        }
        taken
    }

    /// The button of a drag the running command took was released at `p`.
    pub fn command_drag_end(&mut self, p: DVec2, tol: f64) {
        let _rec = self.rec(|s| {
            s.active.is_some().then_some(Step::CommandDragEnd {
                x: p.x,
                y: p.y,
                tol,
            })
        });
        let (p, target) = self.snap_hit(p, tol);
        if let Some(mut cmd) = self.active.take() {
            self.cx.snapped = self.snap_ref(target);
            let flow = cmd.drag_end(&mut self.cx, p);
            self.cx.snapped = None;
            self.settle(cmd, flow);
        }
    }

    /// The Geometrical and Dimensional Constraints toggles: with one off,
    /// the constraints of that kind a creation tool made in the sketch being
    /// edited since it started are taken out again, so every creation tool
    /// obeys the toggles through one rule. The constraint tools and the tools
    /// that rework existing constraints (trims, transformations, corners) are
    /// not creation tools.
    pub(super) fn gate_constraints(&mut self) {
        let Some(gate) = self.constraint_gate else {
            return;
        };
        if self.active_id() != Some(gate.cmd) {
            // The tool ended: this is its last change.
            self.constraint_gate = None;
        }
        let grid = self.cx.grid;
        if (grid.geometric && grid.dimensional)
            || !GATED_TOOLS.contains(&gate.cmd)
            || self.cx.active_sketch != Some(gate.sketch)
        {
            return;
        }
        let Some(s) = self.cx.doc.sketch_mut(gate.sketch) else {
            return;
        };
        s.constraints.retain(|c| {
            c.id.0 < gate.next
                || match c.kind.value() {
                    Some(_) => grid.dimensional,
                    None => grid.geometric,
                }
        });
    }
}

/// The creation tools the Geometrical / Dimensional Constraints toggles
/// govern, and SmartPick's Shift: the tools of the Sketcher's create groups
/// and Offset.
const GATED_TOOLS: &[&str] = &[
    "line",
    "rectangle",
    "circle",
    "profile",
    "arc",
    "point",
    "arc_3pt",
    "arc_3pt_limits",
    "circle_3pt",
    "rectangle_centered",
    "rectangle_oriented",
    "parallelogram",
    "elongated_hole",
    "cylindrical_elongated_hole",
    "polygon",
    "ellipse",
    "axis",
    "spline",
    "profile_line",
    "profile_tangent_arc",
    "profile_arc_3pt",
    "point_coordinates",
    "circle_coordinates",
    "circle_tritangent",
    "line_bitangent",
    "line_normal",
    "offset",
    "line_infinite",
    "line_bisecting",
    "parallelogram_centered",
    "keyhole_profile",
    "sketch_connect",
    "conic",
    "parabola",
    "hyperbola",
    "conic_5pt",
    "conic_4pt",
    "ellipse_box",
    "ellipse_foci",
];
