// SPDX-License-Identifier: AGPL-3.0-or-later
//! Spline (Spline): a smooth curve through clicked points
//! (docs/design/spline.md).
//!
//! Every click adds an interpolation point. The spline is added to the
//! sketch with its second point and grows with each click, so Esc keeps what
//! was drawn; the whole spline is one undo step. A double-click ends it open;
//! clicking its first point again (with three points or more) closes it and
//! ends the command. A point clicked on an existing sketch point gets a
//! coincidence with it. The H and V fields of the tool place the next point
//! by its coordinates.

use super::sketch_tools::{point_at, typed_value, H, V};
use crate::command::{
    Command, Cx, Field, FieldValue, Flow, LiveField, Request, ToolMemory, ToolSettings,
};
use crate::kernel::spline_shape::{SplineForm, SplineShape, MAX_CONTROL_DEGREE};
use crate::sketch::{ConstraintKind, ElementId, ElementRole, Part, Ref, SketchEntity};
use glam::DVec2;

/// What the clicked points are (i18n keys), and the degree of the curve
/// they pull.
pub(super) const POINTS: &str = "sp_points";
pub(super) const POINT_KINDS: [&str; 2] = ["sp_through", "sp_control"];
pub(super) const DEGREE: &str = "sp_degree";

/// The degree row of control points.
pub(super) fn degree_row(degree: u32) -> Field {
    Field {
        key: DEGREE,
        value: FieldValue::Integer {
            value: i64::from(degree),
            min: 2,
            max: i64::from(MAX_CONTROL_DEGREE),
        },
    }
}

/// Points closer than this are the same click.
const SAME: f64 = 1.0e-9;

#[derive(Default)]
pub struct Spline {
    /// The points clicked so far.
    points: Vec<DVec2>,
    /// What the first point snapped to (constrained once the spline exists).
    first_snap: Option<Ref>,
    /// What the last point snapped to.
    last_snap: Option<Ref>,
    /// The snapping distance of the last click (none is known when a
    /// double-click ends the spline).
    tol: f64,
    /// The spline element, once it has two points.
    element: Option<ElementId>,
    cursor: DVec2,
    locks: Vec<(&'static str, f64)>,
    form: SplineForm,
    /// The degree used last, kept while the points are on the curve.
    degree: u32,
}

impl Spline {
    pub fn remembered(memory: &ToolMemory) -> Self {
        let degree = memory.spline_degree.clamp(2, MAX_CONTROL_DEGREE);
        Spline {
            form: if memory.spline_control {
                SplineForm::Control { degree }
            } else {
                SplineForm::Through
            },
            degree,
            ..Default::default()
        }
    }

    fn lock(&self, key: &str) -> Option<f64> {
        self.locks.iter().find(|l| l.0 == key).map(|l| l.1)
    }

    fn resolve(&self, cursor: DVec2) -> DVec2 {
        DVec2::new(
            self.lock(H).unwrap_or(cursor.x),
            self.lock(V).unwrap_or(cursor.y),
        )
    }

    /// The curve as it stands with `points`.
    fn curve(&self, points: Vec<DVec2>, closed: bool) -> SketchEntity {
        SketchEntity::Spline {
            points,
            closed,
            start_tangent: None,
            end_tangent: None,
            shape: SplineShape {
                form: self.form,
                ..Default::default()
            },
        }
    }

    fn commit(&mut self, cx: &mut Cx, q: DVec2, clicked: Option<Ref>) -> Flow {
        self.cursor = q;
        let typed = self.lock(H).is_some() && self.lock(V).is_some();
        self.locks.clear();
        // A snap to the spline being drawn is no coincidence to add.
        let snap = clicked
            .or_else(|| point_at(cx, q, typed))
            .filter(|r| r.element().is_none() || r.element() != self.element);
        let Some(sketch_id) = cx.active_sketch else {
            return Flow::Finish;
        };
        // The first click of a double-click, on the last point: nothing.
        if self.points.last().is_some_and(|p| p.distance(q) <= SAME) {
            return Flow::Continue;
        }
        self.last_snap = snap;
        let n = self.points.len();
        let closing = n >= 3 && self.points[0].distance(q) <= SAME;
        if n == 0 {
            self.points.push(q);
            self.first_snap = snap;
            return Flow::Continue;
        }
        let role = match cx.element_mode {
            ElementRole::Axis => ElementRole::Standard,
            role => role,
        };
        if self.element.is_none() {
            cx.doc.checkpoint();
        }
        let Some(s) = cx.doc.sketch_mut(sketch_id) else {
            return Flow::Finish;
        };
        match self.element {
            None => {
                self.points.push(q);
                let id = s.add(self.curve(self.points.clone(), false));
                s.set_role(id, role);
                self.element = Some(id);
                if let Some(target) = self.first_snap {
                    crate::auto_constraint::add(
                        s,
                        ConstraintKind::Coincident {
                            a: Ref::start(id),
                            b: target,
                        },
                    );
                }
                if let Some(target) = snap {
                    crate::auto_constraint::add(
                        s,
                        ConstraintKind::Coincident {
                            a: Ref::end(id),
                            b: target,
                        },
                    );
                }
            }
            Some(id) => {
                // The old last point becomes an interior one.
                let inner = Ref {
                    geom: crate::sketch::Geom::Element(id),
                    part: Part::Through(n as u32 - 1),
                };
                crate::spline::rename_ref(s, Ref::end(id), inner);
                if !closing {
                    self.points.push(q);
                }
                if let Some(e) = s.elements.iter_mut().find(|e| e.id == id) {
                    e.curve = self.curve(self.points.clone(), closing);
                }
                if closing {
                    return Flow::Finish;
                }
                if let Some(target) = snap {
                    crate::auto_constraint::add(
                        s,
                        ConstraintKind::Coincident {
                            a: Ref::end(id),
                            b: target,
                        },
                    );
                }
            }
        }
        Flow::Continue
    }
}

impl Command for Spline {
    fn id(&self) -> &'static str {
        "spline"
    }

    fn prompt(&self) -> &'static str {
        match self.points.len() {
            0 => "prompt_spline_start",
            1 | 2 => "prompt_spline_next",
            _ => "prompt_spline_more",
        }
    }

    fn request(&self) -> Request {
        Request {
            point: true,
            ..Default::default()
        }
    }

    fn settings(&self) -> ToolSettings {
        let control = self.form != SplineForm::Through;
        let mut rows = vec![Field {
            key: POINTS,
            value: FieldValue::Choice {
                options: &POINT_KINDS,
                selected: usize::from(control),
            },
        }];
        if control {
            rows.push(degree_row(self.degree));
        }
        ToolSettings {
            rows,
            more: Vec::new(),
        }
    }

    fn set_setting(&mut self, key: &str, value: FieldValue) -> bool {
        let control = match (key, value) {
            (POINTS, FieldValue::Choice { selected, .. }) => selected == 1,
            (DEGREE, FieldValue::Integer { value, .. }) => {
                self.degree = value.clamp(2, i64::from(MAX_CONTROL_DEGREE)) as u32;
                self.form != SplineForm::Through
            }
            _ => return false,
        };
        self.form = if control {
            SplineForm::Control {
                degree: self.degree,
            }
        } else {
            SplineForm::Through
        };
        true
    }

    fn remember(&self, memory: &mut ToolMemory) {
        memory.spline_control = self.form != SplineForm::Through;
        memory.spline_degree = self.degree;
    }

    /// Points selected before lead the curve, in the order they were picked;
    /// it goes on from the last one.
    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let picked: Vec<(Ref, DVec2)> = cx
            .active_sketch
            .and_then(|id| Some((id, cx.doc.sketch(id)?)))
            .map_or_else(Vec::new, |(id, s)| {
                let refs = cx.selected_refs(id).into_iter();
                refs.filter(|r| !crate::auto_constraint::is_curve(s, r))
                    .filter_map(|r| Some((r, s.point(&r)?)))
                    .collect()
            });
        if picked.len() >= 2 {
            cx.selection.clear();
            for (r, p) in picked {
                if matches!(self.commit(cx, p, Some(r)), Flow::Finish) {
                    return Ok(Flow::Finish);
                }
            }
        }
        Ok(Flow::Continue)
    }

    fn point(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        let q = self.resolve(p);
        let clicked = if q == p { cx.snapped } else { None };
        self.tol = cx.pick_tol;
        self.commit(cx, q, clicked)
    }

    fn hover(&mut self, p: DVec2) {
        self.cursor = p;
    }

    /// A double-click ends the spline open where it is.
    /// It is tangent to what its ends lie on where it leaves smoothly; part
    /// of the undo step that made it.
    fn finish(&mut self, cx: &mut Cx) -> Flow {
        let tol = self.tol;
        let sketch = cx.active_sketch.and_then(|s| cx.doc.sketch_mut(s));
        if let (Some(id), Some(s)) = (self.element, sketch) {
            let ends = [
                (Ref::start(id), self.first_snap),
                (Ref::end(id), self.last_snap),
            ];
            super::smooth_join::add(s, id, &ends, tol);
        }
        Flow::Finish
    }

    /// The spline through the points and the cursor.
    fn rubber(&self) -> Vec<SketchEntity> {
        let q = self.resolve(self.cursor);
        let mut pts = self.points.clone();
        if pts.last().is_some_and(|p| p.distance(q) > SAME) {
            pts.push(q);
        }
        if pts.len() < 2 {
            return Vec::new();
        }
        let curve = self.curve(pts, false);
        match curve.spline_curve() {
            Some(_) => vec![curve],
            None => Vec::new(),
        }
    }

    fn live_fields(&self) -> Vec<LiveField> {
        let p = self.resolve(self.cursor);
        [(H, p.x), (V, p.y)]
            .into_iter()
            .map(|(key, v)| LiveField {
                key,
                value: FieldValue::Length(v),
                locked: self.lock(key).is_some(),
            })
            .collect()
    }

    fn set_live(&mut self, cx: &mut Cx, key: &str, value: Option<FieldValue>) -> Flow {
        let Some(&key) = [H, V].iter().find(|k| **k == key) else {
            return Flow::Continue;
        };
        self.locks.retain(|l| l.0 != key);
        if let Some(v) = typed_value(value, true) {
            self.locks.push((key, v));
        }
        if self.lock(H).is_some() && self.lock(V).is_some() && !cx.live_hold {
            let p = self.resolve(self.cursor);
            return self.commit(cx, p, None);
        }
        Flow::Continue
    }
}
