// SPDX-License-Identifier: AGPL-3.0-or-later
//! Spline Definition (double-click a spline or a conic in the Sketcher):
//! what its points are, whether it closes, and for each point its place, its
//! tangent direction and its curvature; points are added and removed here
//! (docs/design/sketch-options.md).

use super::element_edit::dimensions_follow;
use super::spline::{degree_row, DEGREE, POINTS, POINT_KINDS};
use crate::auto_constraint;
use crate::command::{Command, Cx, Field, FieldValue, Flow, Request, SelFilter, SelItem};
use crate::doc::FeatureId;
use crate::kernel::spline_shape::{natural_handle, SplineForm, SplineHandle, SplineShape, WEIGHTS};
use crate::sketch::{ConstraintKind, ElementId, ElementRole, Ref, Sketch, SketchEntity};
use crate::spline::{handle_ref, point_refs, rename_ref};
use glam::DVec2;

const CLOSED: &str = "sp_closed";
const POINT: &str = "sp_point";
const H: &str = "sp_h";
const V: &str = "sp_v";
const TANGENT: &str = "sp_tangent";
const ANGLE: &str = "sp_angle";
const TENSION: &str = "sp_tension";
const CURVED: &str = "sp_curved";
const RADIUS: &str = "sp_radius";
const ADD: &str = "sp_add";
const REMOVE: &str = "sp_remove";
const WEIGHT: &str = "sp_weight";
const RHO: &str = "conic_rho";
const CONSTRUCTION: &str = "ee_construction";

pub struct SplineEdit {
    sketch: FeatureId,
    id: ElementId,
    points: Vec<DVec2>,
    /// Which point of the stored spline each one is.
    from: Vec<Option<usize>>,
    /// The point of the sketch each one was led through here.
    onto: Vec<Option<Ref>>,
    closed: bool,
    ends: [Option<DVec2>; 2],
    shape: SplineShape,
    degree: u32,
    construction: bool,
    /// The point the rows show.
    current: usize,
}

impl SplineEdit {
    pub fn new(cx: &Cx, sketch: FeatureId, at: Ref) -> Option<Self> {
        let s = cx.doc.sketch(sketch)?;
        let e = s.element(at.element()?)?;
        let SketchEntity::Spline {
            points,
            closed,
            start_tangent,
            end_tangent,
            shape,
        } = &e.curve
        else {
            return None;
        };
        if s.is_linked(e.id) {
            return None;
        }
        let current = crate::spline::point_index(at.part, points.len(), *closed).unwrap_or(0);
        Some(SplineEdit {
            sketch,
            id: e.id,
            points: points.clone(),
            from: (0..points.len()).map(Some).collect(),
            onto: vec![None; points.len()],
            closed: *closed,
            ends: [*start_tangent, *end_tangent],
            shape: shape.clone(),
            degree: match shape.form {
                SplineForm::Control { degree } => degree,
                _ => 3,
            },
            construction: e.role == ElementRole::Construction,
            current,
        })
    }

    fn conic(&self) -> bool {
        matches!(self.shape.form, SplineForm::Conic { .. })
    }

    fn curve(&self) -> SketchEntity {
        SketchEntity::Spline {
            points: self.points.clone(),
            closed: self.closed,
            start_tangent: self.ends[0].filter(|_| !self.closed),
            end_tangent: self.ends[1].filter(|_| !self.closed),
            shape: self.shape.clone(),
        }
    }

    fn handle(&mut self) -> Option<&mut SplineHandle> {
        let k = self.current as u32;
        self.shape.handles.iter_mut().find(|h| h.point == k)
    }

    /// The direction and curvature the curve has at the shown point.
    fn standing(&self) -> (DVec2, f64) {
        let Some(curve) = self.curve().spline_curve() else {
            return (DVec2::X, 0.0);
        };
        let [a, b] = curve.domain();
        let p = self.points[self.current];
        let t = match self.current {
            0 => a,
            k if k + 1 == self.points.len() && !self.closed => b,
            _ => (0..=2000)
                .map(|k| a + (b - a) * f64::from(k) / 2000.0)
                .min_by(|s, t| {
                    let far = |t: f64| curve.eval(t).distance_squared(p);
                    far(*s).total_cmp(&far(*t))
                })
                .unwrap_or(a),
        };
        let [_, first, second] = curve.ders(t);
        let speed = first.length().max(1.0e-300);
        (first / speed, first.perp_dot(second) / speed.powi(3))
    }

    fn natural(&self) -> f64 {
        natural_handle(&self.points, self.closed, self.current)
    }

    /// Moves the shown point, its handle with it.
    fn move_to(&mut self, p: DVec2) {
        let d = p - self.points[self.current];
        self.points[self.current] = p;
        self.onto[self.current] = None;
        if let Some(h) = self.handle() {
            h.tip += d;
        }
    }

    /// A point after the shown one, on the curve half way to the next.
    fn add(&mut self) {
        let n = self.points.len();
        let k = self.current;
        let next = if k + 1 < n {
            self.points[k + 1]
        } else if self.closed {
            self.points[0]
        } else {
            // Beyond the end, as far as the last two are apart.
            self.points[k] + (self.points[k] - self.points[k - 1])
        };
        let mut p = (self.points[k] + next) / 2.0;
        if self.shape.form == SplineForm::Through && (k + 1 < n || self.closed) {
            if let Some(curve) = self.curve().spline_curve() {
                let [a, b] = curve.domain();
                if let Some(q) = (0..=2000)
                    .map(|i| curve.eval(a + (b - a) * f64::from(i) / 2000.0))
                    .min_by(|s, t| s.distance_squared(p).total_cmp(&t.distance_squared(p)))
                {
                    p = q;
                }
            }
        }
        self.insert(p, None);
    }

    /// Puts `p` after the shown point and shows it.
    fn insert(&mut self, p: DVec2, onto: Option<Ref>) {
        let (n, k) = (self.points.len(), self.current);
        self.points.insert(k + 1, p);
        self.from.insert(k + 1, None);
        self.onto.insert(k + 1, onto);
        if !self.shape.weights.is_empty() {
            self.shape.weights.resize(n, 1.0);
            self.shape.weights.insert(k + 1, 1.0);
        }
        for h in &mut self.shape.handles {
            if h.point as usize > k {
                h.point += 1;
            }
        }
        self.current = k + 1;
    }

    fn fewest(&self) -> usize {
        if self.closed {
            3
        } else {
            2
        }
    }

    fn remove(&mut self) {
        let k = self.current as u32;
        self.points.remove(self.current);
        self.from.remove(self.current);
        self.onto.remove(self.current);
        if self.current < self.shape.weights.len() {
            self.shape.weights.remove(self.current);
        }
        self.shape.handles.retain(|h| h.point != k);
        for h in &mut self.shape.handles {
            if h.point > k {
                h.point -= 1;
            }
        }
        self.current = self.current.min(self.points.len() - 1);
    }
}

impl Command for SplineEdit {
    fn id(&self) -> &'static str {
        "spline_edit"
    }

    fn prompt(&self) -> &'static str {
        "prompt_spline_edit"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::SketchGeometry),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let p = self.points[self.current];
        let mut rows = Vec::new();
        if let SplineForm::Conic { rho } = self.shape.form {
            rows.push(row(RHO, FieldValue::Number(rho)));
        } else {
            let control = self.shape.form != SplineForm::Through;
            rows.push(row(
                POINTS,
                FieldValue::Choice {
                    options: &POINT_KINDS,
                    selected: usize::from(control),
                },
            ));
            if control {
                rows.push(degree_row(self.degree));
            }
            rows.push(row(CLOSED, FieldValue::Bool(self.closed)));
        }
        rows.push(row(
            POINT,
            FieldValue::Integer {
                value: self.current as i64 + 1,
                min: 1,
                max: self.points.len() as i64,
            },
        ));
        rows.push(row(H, FieldValue::Length(p.x)));
        rows.push(row(V, FieldValue::Length(p.y)));
        if matches!(self.shape.form, SplineForm::Control { .. }) {
            rows.push(row(
                WEIGHT,
                FieldValue::Number(self.shape.weight(self.current)),
            ));
        }
        if self.shape.form == SplineForm::Through {
            let handle = self.shape.handle(self.current);
            rows.push(row(TANGENT, FieldValue::Bool(handle.is_some())));
            if let Some(h) = handle {
                let d = h.tip - p;
                rows.push(row(ANGLE, FieldValue::Angle(d.y.atan2(d.x))));
                rows.push(row(
                    TENSION,
                    FieldValue::Number(d.length() / self.natural()),
                ));
                rows.push(row(CURVED, FieldValue::Bool(h.curvature.is_some())));
                if let Some(k) = h.curvature {
                    // A radius of 0 stands for a straight point.
                    let r = if k.abs() < 1.0e-12 { 0.0 } else { 1.0 / k };
                    rows.push(row(RADIUS, FieldValue::Length(r)));
                }
            }
        }
        if !self.conic() {
            rows.push(row(ADD, FieldValue::Button { enabled: true }));
            rows.push(row(
                REMOVE,
                FieldValue::Button {
                    enabled: self.points.len() > self.fewest(),
                },
            ));
        }
        rows.push(row(CONSTRUCTION, FieldValue::Bool(self.construction)));
        rows
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        let here = self.points[self.current];
        match (key, value) {
            (RHO, FieldValue::Number(v)) if self.conic() && v > 0.0 && v < 1.0 => {
                self.shape.form = SplineForm::Conic { rho: v };
            }
            (POINTS, FieldValue::Choice { selected, .. }) if !self.conic() => {
                self.shape.form = if selected == 1 {
                    self.shape.handles.clear();
                    SplineForm::Control {
                        degree: self.degree,
                    }
                } else {
                    self.shape.weights.clear();
                    SplineForm::Through
                };
            }
            (DEGREE, FieldValue::Integer { value, .. }) => {
                self.degree = value.clamp(2, 5) as u32;
                if let SplineForm::Control { degree } = &mut self.shape.form {
                    *degree = self.degree;
                }
            }
            (WEIGHT, FieldValue::Number(v))
                if matches!(self.shape.form, SplineForm::Control { .. })
                    && (WEIGHTS[0]..=WEIGHTS[1]).contains(&v) =>
            {
                self.shape.set_weight(self.current, self.points.len(), v);
            }
            (CLOSED, FieldValue::Bool(on)) if !self.conic() => {
                self.closed = on && self.points.len() >= 3;
            }
            (POINT, FieldValue::Integer { value, .. }) => {
                self.current = (value.max(1) as usize - 1).min(self.points.len() - 1);
            }
            (H, FieldValue::Length(v)) if v.is_finite() => self.move_to(DVec2::new(v, here.y)),
            (V, FieldValue::Length(v)) if v.is_finite() => self.move_to(DVec2::new(here.x, v)),
            (TANGENT, FieldValue::Bool(on)) if self.shape.form == SplineForm::Through => {
                let k = self.current as u32;
                if on && self.handle().is_none() {
                    // It starts as the curve stands.
                    let tip = here + self.standing().0 * self.natural();
                    self.shape.handles.push(SplineHandle {
                        point: k,
                        tip,
                        curvature: None,
                    });
                    self.shape.handles.sort_by_key(|h| h.point);
                } else if !on {
                    self.shape.handles.retain(|h| h.point != k);
                }
            }
            (ANGLE, FieldValue::Angle(v)) if v.is_finite() => {
                if let Some(h) = self.handle() {
                    h.tip = here + DVec2::from_angle(v) * h.tip.distance(here);
                }
            }
            (TENSION, FieldValue::Number(v)) if v.is_finite() && v > 0.0 => {
                let length = v.clamp(0.01, 100.0) * self.natural();
                if let Some(h) = self.handle() {
                    h.tip = here + (h.tip - here).normalize_or(DVec2::X) * length;
                }
            }
            (CURVED, FieldValue::Bool(on)) => {
                let k = self.standing().1;
                if let Some(h) = self.handle() {
                    h.curvature = on.then_some(k);
                }
            }
            (RADIUS, FieldValue::Length(v)) if v.is_finite() => {
                if let Some(h) = self.handle().filter(|h| h.curvature.is_some()) {
                    h.curvature = Some(if v.abs() < 1.0e-9 { 0.0 } else { 1.0 / v });
                }
            }
            (CONSTRUCTION, FieldValue::Bool(on)) => self.construction = on,
            _ => {}
        }
    }

    fn press(&mut self, _cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            ADD if !self.conic() => self.add(),
            REMOVE if !self.conic() && self.points.len() > self.fewest() => self.remove(),
            _ => {}
        }
        Ok(Flow::Continue)
    }

    /// A click on one of the spline's points shows it; one on another point
    /// of the sketch leads the spline through that, after the shown point.
    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let SelItem::Point { at, .. } = item else {
            return Flow::Continue;
        };
        let place = cx.doc.sketch(self.sketch).and_then(|s| s.point(at));
        let near = |p: DVec2| self.points.iter().position(|q| q.distance(p) < 1.0e-6);
        match (place, place.and_then(near)) {
            (_, Some(k)) => self.current = k,
            (Some(p), None) if !self.conic() && at.element() != Some(self.id) => {
                self.insert(p, Some(*at));
            }
            _ => {}
        }
        Flow::Continue
    }

    fn held(&self) -> Vec<SelItem> {
        vec![SelItem::Element {
            sketch: self.sketch,
            id: self.id,
        }]
    }

    fn rubber(&self) -> Vec<SketchEntity> {
        vec![
            self.curve(),
            SketchEntity::Point {
                p: self.points[self.current],
            },
        ]
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(match self.curve().spline_curve() {
            Some(_) => Ok(()),
            None => Err("err_spline_points"),
        })
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if self.curve().spline_curve().is_none() {
            return Err("err_spline_points");
        }
        cx.doc.checkpoint();
        if let Some(s) = cx.doc.sketch_mut(self.sketch) {
            self.write(s);
        }
        cx.selection.clear();
        Ok(Flow::Finish)
    }
}

impl SplineEdit {
    /// Stores the spline; constraints on its points follow them, those on
    /// removed points and handles go.
    fn write(&self, s: &mut Sketch) {
        let Some(SketchEntity::Spline {
            points,
            closed,
            shape,
            ..
        }) = s.element(self.id).map(|e| e.curve.clone())
        else {
            return;
        };
        let before = point_refs(self.id, &points, closed);
        let after = point_refs(self.id, &self.points, self.closed);
        // Old and new names, through names nothing else has, so no two meet
        // on the way.
        let mut names: Vec<(Ref, Option<Ref>)> = Vec::new();
        let place = |old: usize| self.from.iter().position(|f| *f == Some(old));
        for (k, (old, _)) in before.iter().enumerate() {
            names.push((*old, place(k).map(|n| after[n].0)));
        }
        for h in &shape.handles {
            let new = place(h.point as usize)
                .filter(|n| self.shape.handle(*n).is_some())
                .map(|n| handle_ref(self.id, n as u32));
            names.push((handle_ref(self.id, h.point), new));
        }
        let between = |k: usize| handle_ref(self.id, u32::MAX - k as u32);
        for (k, (old, _)) in names.iter().enumerate() {
            rename_ref(s, *old, between(k));
        }
        for (k, (_, new)) in names.iter().enumerate() {
            match new {
                Some(new) => rename_ref(s, between(k), *new),
                None => s
                    .constraints
                    .retain(|c| !c.kind.refs().contains(&between(k))),
            }
        }
        if let Some(e) = s.elements.iter_mut().find(|e| e.id == self.id) {
            e.curve = self.curve();
            e.role = if self.construction {
                ElementRole::Construction
            } else {
                ElementRole::Standard
            };
        }
        for ((own, _), target) in after.iter().zip(&self.onto) {
            if let Some(b) = *target {
                auto_constraint::add(s, ConstraintKind::Coincident { a: *own, b });
            }
        }
        dimensions_follow(s, self.id);
    }
}
