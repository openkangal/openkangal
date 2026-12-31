// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pattern of sketch elements: copies in rows and columns or around a point,
//! in one dialog (docs/design/sketch-options.md).
//!
//! With Keep relation (the default) one constraint ties every copy to its
//! original: a change of the original, of a spacing dimension or of the angle
//! moves them all, and a double-click on its mark opens this dialog again.
//! Without it the copies are free elements with the constraints that held
//! among the originals.

mod along_curve;
mod half_rows;

use super::modify::{derived_role, ElementBox};
use super::transform::copy_constraints;
use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::constrain::measure;
use crate::doc::FeatureId;
use crate::geom2;
use crate::sketch::{
    Constraint, ConstraintId, ConstraintKind, ElementId, Geom, Part, PatternAlong, PatternCopy,
    PatternLayout, Ref, Sketch, SketchEntity,
};
use glam::DVec2;
use std::collections::HashMap;
use std::f64::consts::TAU;

const ELEMENTS: &str = "f_elements";
const COUNT: &str = "f_count";
const TYPE: &str = "skp_type";
const TYPES: [&str; 3] = ["skp_rows", "skp_circle", "skp_along"];
const CURVE: &str = "skp_curve";
const CURVE_NUMBER: &str = "skp_curve_number";
const WHOLE: &str = "skp_whole";
const CURVE_SPACING: &str = "skp_curve_spacing";
const CURVE_REVERSED: &str = "skp_curve_reversed";
const STAGGERED: &str = "skp_staggered";
const LINE: [&str; 2] = ["skp_line1", "skp_line2"];
const NUMBER: [&str; 2] = ["skp_number1", "skp_number2"];
const SPACING: [&str; 2] = ["skp_spacing1", "skp_spacing2"];
const REVERSED: [&str; 2] = ["skp_reversed1", "skp_reversed2"];
const CENTER: &str = "f_center";
const INSTANCES: &str = "f_instances";
const FULL: &str = "skp_full";
const ANGLE: &str = "skp_angle";
const TURNED: &str = "skp_turned";
const KEEP: &str = "skp_keep";

/// The most copies one pattern makes: each is solved with the sketch.
const MOST: i64 = 500;

type Step = [i32; 2];

/// One direction of the rows.
#[derive(Clone, Debug)]
struct Along {
    line: Option<Ref>,
    dir: DVec2,
    reversed: bool,
    number: i64,
    spacing: f64,
}

pub struct SketchPattern {
    sketch: Option<FeatureId>,
    editing: Option<ConstraintId>,
    elems: ElementBox,
    curves: Vec<(ElementId, SketchEntity)>,
    /// An infinite line is among the elements.
    infinite: bool,
    circle: bool,
    /// Along a curve, which `circle` is not then.
    on_curve: bool,
    path: along_curve::Path,
    /// Every second row stands half a spacing further. The steps along the
    /// first direction are half spacings then, so the relation kept is the
    /// ordinary one.
    staggered: bool,
    along: [Along; 2],
    center: Ref,
    centre: DVec2,
    instances: i64,
    full: bool,
    angle: f64,
    turned: bool,
    keep: bool,
    /// Places of an edited pattern whose copy was deleted: they stay empty.
    skipped: Vec<Step>,
    active: Option<&'static str>,
    preloaded: usize,
}

/// The point a pattern is measured from: the first one of its first element.
fn anchor(id: ElementId, curve: &SketchEntity) -> Option<(Ref, DVec2)> {
    match curve {
        SketchEntity::Line { a, .. } => Some((Ref::start(id), *a)),
        SketchEntity::Circle { center, .. }
        | SketchEntity::Arc { center, .. }
        | SketchEntity::Ellipse { center, .. } => Some((Ref::center(id), *center)),
        SketchEntity::Point { p } => Some((Ref::curve(id), *p)),
        SketchEntity::Spline { points, closed, .. } => {
            crate::spline::point_refs(id, points, *closed)
                .into_iter()
                .next()
        }
    }
}

fn anchor_of(s: &Sketch, id: ElementId) -> Option<(Ref, DVec2)> {
    anchor(id, &s.element(id)?.curve)
}

/// The direction of a line or sketch axis.
fn direction(s: &Sketch, at: &Ref) -> Option<DVec2> {
    match at.geom {
        Geom::HAxis => Some(DVec2::X),
        Geom::VAxis => Some(DVec2::Y),
        Geom::Element(id) if at.part == Part::Curve => match s.element(id)?.curve {
            SketchEntity::Line { a, b } => (b - a).try_normalize(),
            _ => None,
        },
        _ => None,
    }
}

/// The first copy of `list` that stands along direction `d` alone.
fn neighbour(list: &[PatternCopy], d: usize) -> Option<&PatternCopy> {
    list.iter().find(|c| c.step[d] != 0 && c.step[1 - d] == 0)
}

/// The dimension between points `a` and `b`, if the sketch has one.
fn spacing_dimension(s: &Sketch, a: Ref, b: Ref) -> Option<usize> {
    s.constraints.iter().position(|c| {
        matches!(&c.kind, ConstraintKind::Distance { a: p, b: q, .. }
            if (*p, *q) == (a, b) || (*p, *q) == (b, a))
    })
}

impl Default for SketchPattern {
    fn default() -> Self {
        let along = |line: Ref, dir, number| Along {
            line: Some(line),
            dir,
            reversed: false,
            number,
            spacing: 20.0,
        };
        SketchPattern {
            sketch: None,
            editing: None,
            elems: ElementBox::default(),
            curves: Vec::new(),
            infinite: false,
            circle: false,
            on_curve: false,
            path: Default::default(),
            staggered: false,
            along: [
                along(Ref::H_AXIS, DVec2::X, 2),
                along(Ref::V_AXIS, DVec2::Y, 1),
            ],
            center: Ref::ORIGIN,
            centre: DVec2::ZERO,
            instances: 6,
            full: true,
            angle: TAU / 6.0,
            turned: true,
            keep: true,
            skipped: Vec::new(),
            active: None,
            preloaded: 0,
        }
    }
}

impl SketchPattern {
    /// The dialog on a kept pattern of a sketch; `None` for any other
    /// constraint.
    pub fn of(sketch: FeatureId, s: &Sketch, c: &Constraint) -> Option<Self> {
        let ConstraintKind::Pattern {
            source,
            copies,
            layout,
        } = &c.kind
        else {
            return None;
        };
        let mut out = SketchPattern {
            sketch: Some(sketch),
            editing: Some(c.id),
            ..Default::default()
        };
        out.elems.ids = source.iter().filter_map(Ref::element).collect();
        out.take(s);
        match layout {
            PatternLayout::Rows { directions } => {
                let (from, at) = anchor_of(s, *out.elems.ids.first()?)?;
                // Rows of half steps: each step pair is even or odd together.
                out.staggered = copies.iter().all(|c| (c.step[0] + c.step[1]) % 2 == 0)
                    && copies.iter().any(|c| c.step[1] % 2 != 0);
                for (d, dir) in directions.iter().enumerate() {
                    let along = &mut out.along[d];
                    along.line = dir.line;
                    along.reversed = dir.reversed;
                    let most = copies.iter().map(|c| i64::from(c.step[d])).max()?;
                    let half = if out.staggered && d == 0 { 2 } else { 1 };
                    along.number = 1 + most / half;
                    if let Some(v) = dir.line.and_then(|l| direction(s, &l)) {
                        along.dir = v;
                    }
                    let Some(copy) = neighbour(copies, d) else {
                        // Two staggered rows: measured on the sketch.
                        if let Some(step) = half_rows::second_step(s, at, copies, d) {
                            along.spacing = step.length();
                            if along.line.is_none() {
                                along.dir = step.normalize_or(along.dir);
                            }
                        }
                        continue;
                    };
                    let (to, p) = anchor_of(s, copy.elements.first()?.element()?)?;
                    let k = f64::from(copy.step[d]);
                    let shown = spacing_dimension(s, from, to)
                        .and_then(|i| s.constraints[i].kind.value())
                        .unwrap_or_else(|| p.distance(at));
                    along.spacing = shown / k * half as f64;
                    if along.line.is_none() {
                        along.dir = (p - at).normalize_or(along.dir);
                    }
                }
            }
            PatternLayout::Circle {
                center,
                value,
                turned,
            } => {
                out.circle = true;
                out.center = *center;
                out.centre = s.point(center)?;
                out.instances = 1 + copies.iter().map(|c| i64::from(c.step[0])).max()?;
                out.angle = *value;
                out.full = (value * out.instances as f64 - TAU).abs() < 1.0e-9;
                out.turned = *turned;
            }
            PatternLayout::Curve { turned, .. } => {
                out.on_curve = true;
                out.turned = *turned;
                let most = copies.iter().map(|c| i64::from(c.step[0])).max()?;
                out.path.of(s, layout, most);
            }
        }
        out.skipped = out
            .steps()
            .into_iter()
            .filter(|step| !copies.iter().any(|c| c.step == *step))
            .collect();
        Some(out)
    }

    /// Takes the curves of the elements in the box from the sketch; those
    /// that are gone leave it.
    fn take(&mut self, s: &Sketch) {
        self.elems.ids.retain(|id| s.element(*id).is_some());
        self.curves = self
            .elems
            .ids
            .iter()
            .filter_map(|id| Some((*id, s.element(*id)?.curve.clone())))
            .collect();
        self.infinite = self.elems.ids.iter().any(|id| s.is_infinite(*id));
    }

    /// The angle from one copy to the next.
    fn turn(&self) -> f64 {
        if self.full {
            TAU / self.instances.max(1) as f64
        } else {
            self.angle
        }
    }

    /// The places of the copies (the original stands at `[0, 0]`), without
    /// those that were deleted.
    fn steps(&self) -> Vec<Step> {
        let (n, m) = if self.on_curve {
            (self.path.number, 1)
        } else if self.circle {
            (self.instances, 1)
        } else {
            (self.along[0].number, self.along[1].number)
        };
        let halves = self.staggered && !self.circle && !self.on_curve;
        (0..m as i32)
            .flat_map(|j| (0..n as i32).map(move |i| [if halves { 2 * i + j % 2 } else { i }, j]))
            .filter(|step| *step != [0, 0] && !self.skipped.contains(step))
            .collect()
    }

    /// How far one step goes along direction `d` of the rows.
    fn one_step(&self, d: usize) -> f64 {
        let half = if self.staggered && d == 0 { 0.5 } else { 1.0 };
        half * self.along[d].spacing
    }

    /// `curve` as the copy at `step` has it.
    fn image(&self, curve: &SketchEntity, step: Step) -> SketchEntity {
        if self.on_curve {
            return self.image_on_path(curve, step[0]);
        }
        if !self.circle {
            let shift: DVec2 = self
                .along
                .iter()
                .zip(step)
                .enumerate()
                .map(|(d, (a, k))| {
                    let sign = if a.reversed { -1.0 } else { 1.0 };
                    a.dir * (sign * self.one_step(d) * f64::from(k))
                })
                .sum();
            return geom2::map_curve(curve, |p| p + shift, false);
        }
        let turn = DVec2::from_angle(self.turn() * f64::from(step[0]));
        let around = |p: DVec2| self.centre + turn.rotate(p - self.centre);
        if self.turned {
            return geom2::map_curve(curve, around, false);
        }
        // Upright: all move as the first point does.
        let first = self.curves.first().and_then(|(id, c)| anchor(*id, c));
        let shift = first.map_or(DVec2::ZERO, |(_, p)| around(p) - p);
        geom2::map_curve(curve, |p| p + shift, false)
    }

    fn validate(&self) -> Result<(), &'static str> {
        if self.elems.ids.is_empty() {
            return Err("err_modify_elements");
        }
        if self.infinite {
            return Err("err_skp_infinite");
        }
        let steps = self.steps();
        if steps.is_empty() {
            return Err("err_skp_one");
        }
        if steps.len() as i64 > MOST {
            return Err("err_skp_many");
        }
        if self.on_curve {
            return self.path_refused().map_or(Ok(()), Err);
        }
        if self.circle {
            return if self.turn().abs() <= 1.0e-9 {
                Err("err_modify_value")
            } else {
                Ok(())
            };
        }
        let used = |a: &&Along| a.number > 1;
        if self
            .along
            .iter()
            .filter(used)
            .any(|a| a.spacing <= geom2::EPS)
        {
            return Err("err_modify_value");
        }
        let [a, b] = &self.along;
        if a.number > 1 && b.number > 1 && a.dir.perp_dot(b.dir).abs() <= 1.0e-9 {
            return Err("err_skp_parallel");
        }
        Ok(())
    }

    fn layout(&self) -> PatternLayout {
        let along = self.on_curve.then(|| self.path.layout(self.turned));
        if let Some(layout) = along.flatten() {
            layout
        } else if self.circle {
            PatternLayout::Circle {
                center: self.center,
                value: self.turn(),
                turned: self.turned,
            }
        } else {
            PatternLayout::Rows {
                directions: [0, 1].map(|d| PatternAlong {
                    line: self.along[d].line,
                    reversed: self.along[d].reversed,
                }),
            }
        }
    }

    /// Makes the pattern, or brings the edited one to what the dialog says:
    /// a copy that stays keeps its elements, and so what is tied to them.
    fn apply(&self, s: &mut Sketch) {
        let mut before: HashMap<(ElementId, Step), ElementId> = HashMap::new();
        let old = self.editing.and_then(|id| s.constraint(id)).cloned();
        if let Some(ConstraintKind::Pattern {
            source,
            copies,
            layout,
        }) = old.as_ref().map(|c| &c.kind)
        {
            for copy in copies {
                for (from, to) in source.iter().zip(&copy.elements) {
                    if let (Some(from), Some(to)) = (from.element(), to.element()) {
                        before.insert((from, copy.step), to);
                    }
                }
            }
            // The spacings it had, on copies that may go or a layout that
            // has none.
            if matches!(layout, PatternLayout::Rows { .. }) {
                self.drop_spacings(s, source, copies);
            }
        }
        let mut copies = Vec::new();
        for step in self.steps() {
            let mut made: HashMap<ElementId, ElementId> = HashMap::new();
            for (id, curve) in &self.curves {
                let curve = self.image(curve, step);
                let kept = before.remove(&(*id, step));
                let to = match kept.and_then(|k| s.elements.iter_mut().find(|e| e.id == k)) {
                    Some(e) => {
                        e.curve = curve;
                        e.id
                    }
                    None => {
                        let role = derived_role(s, *id);
                        let new = s.add(curve);
                        s.set_role(new, role);
                        new
                    }
                };
                made.insert(*id, to);
            }
            if !self.keep {
                copy_constraints(s, &self.elems.ids, &made, true, false);
            }
            copies.push(PatternCopy {
                elements: self
                    .elems
                    .ids
                    .iter()
                    .map(|id| Ref::curve(made[id]))
                    .collect(),
                step,
            });
        }
        // The relation first, so that what goes is no longer part of it.
        match (old, self.keep) {
            (Some(old), false) => {
                s.unconstrain(old.id);
            }
            (old, true) => {
                let kind = ConstraintKind::Pattern {
                    source: self.elems.ids.iter().map(|id| Ref::curve(*id)).collect(),
                    copies: copies.clone(),
                    layout: self.layout(),
                };
                match old.and_then(|o| s.constraints.iter_mut().find(|c| c.id == o.id)) {
                    Some(c) => c.kind = kind,
                    None => {
                        s.constrain(kind);
                    }
                }
                if !self.circle && !self.on_curve {
                    self.add_spacings(s, &copies);
                }
            }
            (None, false) => {}
        }
        let mut gone: Vec<ElementId> = before.into_values().collect();
        gone.sort();
        for id in gone {
            s.remove(id);
        }
    }

    fn drop_spacings(&self, s: &mut Sketch, source: &[Ref], copies: &[PatternCopy]) {
        let first = |refs: &[Ref]| refs.first().and_then(Ref::element);
        for d in 0..2 {
            let ends = neighbour(copies, d).and_then(|c| {
                let from = anchor_of(s, first(source)?)?.0;
                Some((from, anchor_of(s, first(&c.elements)?)?.0))
            });
            let Some((from, to)) = ends else {
                continue;
            };
            // One whose value the dialog keeps stays, with its formula and
            // place on the sheet.
            let stays = !self.circle
                && !self.on_curve
                && self.keep
                && self.elems.ids.first().copied() == first(source)
                && self.along[d].number > 1;
            if let (Some(i), false) = (spacing_dimension(s, from, to), stays) {
                s.constraints.remove(i);
            }
        }
        half_rows::drop_spacing(s, source, copies);
    }

    /// One dimension per direction: from the original to its neighbour.
    fn add_spacings(&self, s: &mut Sketch, copies: &[PatternCopy]) {
        let from = self.elems.ids.first().and_then(|id| anchor_of(s, *id));
        for d in 0..2 {
            let to = neighbour(copies, d).and_then(|c| {
                let id = c.elements.first()?.element()?;
                Some((anchor_of(s, id)?.0, f64::from(c.step[d])))
            });
            let (Some((a, _)), Some((b, k))) = (from, to) else {
                continue;
            };
            let value = self.one_step(d) * k;
            match spacing_dimension(s, a, b) {
                Some(i) if s.constraints[i].kind.value() != Some(value) => {
                    s.constraints[i].kind.set_value(value)
                }
                Some(_) => {}
                None => {
                    let mut kind = ConstraintKind::Distance {
                        a,
                        b,
                        value,
                        side: 0,
                    };
                    if measure(s, &kind).is_some() {
                        kind.normalize();
                        s.constrain(kind);
                    }
                }
            }
        }
        if let Some((from, _)) = from {
            half_rows::add_spacing(s, from, &self.along, copies);
        }
    }

    /// The box the next pick fills.
    fn current(&self) -> &'static str {
        self.active.unwrap_or(ELEMENTS)
    }

    fn slot(&self, key: &'static str, filled: Option<Ref>) -> Field {
        Field {
            key,
            value: FieldValue::Slot {
                filled: filled.map(Pick::Sketch),
                active: self.current() == key,
            },
        }
    }

    fn set_line(&mut self, s: &Sketch, d: usize, at: Ref) {
        if let Some(dir) = direction(s, &at) {
            self.along[d].line = Some(at);
            self.along[d].dir = dir;
            self.active = None;
        }
    }
}

impl Command for SketchPattern {
    fn id(&self) -> &'static str {
        "sketch_pattern"
    }

    fn prompt(&self) -> &'static str {
        match self.current() {
            CENTER => "prompt_center",
            CURVE => "prompt_skp_curve",
            ELEMENTS if self.elems.ids.is_empty() => "prompt_modify_elements",
            ELEMENTS => "prompt_modify_ok",
            _ => "prompt_skp_line",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::SketchGeometry),
            dialog: true,
            ..Default::default()
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if self.editing.is_some() {
            return Ok(Flow::Continue);
        }
        self.sketch = cx.active_sketch;
        let Some(s) = self.sketch.and_then(|id| cx.doc.sketch(id)) else {
            return Ok(Flow::Continue);
        };
        // The session offers the selected items again; `pick` skips those.
        for item in &cx.selection {
            match item {
                SelItem::Element { id, sketch } if Some(*sketch) == self.sketch => {
                    self.preloaded += 1;
                    if !self.elems.ids.contains(id) {
                        self.elems.ids.push(*id);
                    }
                }
                SelItem::Point { at, sketch } if Some(*sketch) == self.sketch => {
                    self.preloaded += 1;
                    // Elements and a point: around it.
                    if let Some(p) = s.point(at) {
                        self.circle = true;
                        self.center = *at;
                        self.centre = p;
                    }
                }
                _ => {}
            }
        }
        self.take(s);
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let number = |key, value, min| {
            row(
                key,
                FieldValue::Integer {
                    value,
                    min,
                    max: MOST,
                },
            )
        };
        let mut out = vec![
            self.elems.slot(ELEMENTS, self.current() == ELEMENTS),
            self.elems.count(COUNT),
            row(
                TYPE,
                FieldValue::Choice {
                    options: &TYPES,
                    selected: if self.on_curve {
                        2
                    } else {
                        usize::from(self.circle)
                    },
                },
            ),
        ];
        if self.on_curve {
            let filled = self.path.curve.as_ref().map(|(id, _)| Ref::curve(*id));
            out.push(self.slot(CURVE, filled));
            out.push(number(CURVE_NUMBER, self.path.number, 2));
            out.push(row(WHOLE, FieldValue::Bool(self.path.whole)));
            if !self.path.whole {
                out.push(row(CURVE_SPACING, FieldValue::Length(self.path.spacing)));
            }
            out.push(row(CURVE_REVERSED, FieldValue::Bool(self.path.reversed)));
            out.push(row(TURNED, FieldValue::Bool(self.turned)));
            out.push(row(KEEP, FieldValue::Bool(self.keep)));
            return out;
        }
        if self.circle {
            out.push(self.slot(CENTER, Some(self.center)));
            out.push(number(INSTANCES, self.instances, 2));
            out.push(row(FULL, FieldValue::Bool(self.full)));
            if !self.full {
                out.push(row(ANGLE, FieldValue::Angle(self.angle)));
            }
            out.push(row(TURNED, FieldValue::Bool(self.turned)));
        } else {
            for (d, a) in self.along.iter().enumerate() {
                out.push(self.slot(LINE[d], a.line));
                out.push(number(NUMBER[d], a.number, 1));
                out.push(row(SPACING[d], FieldValue::Length(a.spacing)));
                out.push(row(REVERSED[d], FieldValue::Bool(a.reversed)));
            }
            if self.along.iter().all(|a| a.number > 1) {
                out.push(row(STAGGERED, FieldValue::Bool(self.staggered)));
            }
        }
        out.push(row(KEEP, FieldValue::Bool(self.keep)));
        out
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        let at = |keys: [&'static str; 2]| keys.iter().position(|k| *k == key);
        match value {
            FieldValue::Slot { filled, .. } => {
                let empty = filled.is_none();
                if key == ELEMENTS {
                    self.active = None;
                    if empty {
                        self.elems.ids.clear();
                        self.curves.clear();
                        self.infinite = false;
                    }
                } else if key == CENTER {
                    self.active = Some(CENTER);
                    if empty {
                        self.center = Ref::ORIGIN;
                        self.centre = DVec2::ZERO;
                    }
                } else if key == CURVE {
                    self.active = Some(CURVE);
                    if empty {
                        self.path.curve = None;
                    }
                } else if let Some(d) = at(LINE) {
                    self.active = Some(LINE[d]);
                    if empty {
                        self.along[d].line = None;
                    }
                }
            }
            FieldValue::Choice { selected, .. } if key == TYPE => {
                let (circle, on_curve) = (selected == 1, selected == 2);
                if (self.circle, self.on_curve) != (circle, on_curve) {
                    (self.circle, self.on_curve) = (circle, on_curve);
                    // The curve is what is still missing then.
                    let missing = on_curve && self.path.curve.is_none();
                    self.active = (missing && !self.elems.ids.is_empty()).then_some(CURVE);
                    self.skipped.clear();
                }
            }
            FieldValue::Integer { value, .. } => {
                if key == INSTANCES {
                    self.instances = value.clamp(2, MOST);
                } else if key == CURVE_NUMBER {
                    self.path.number = value.clamp(2, MOST);
                } else if let Some(d) = at(NUMBER) {
                    self.along[d].number = value.clamp(1, MOST);
                }
            }
            FieldValue::Length(v) if v.is_finite() => {
                if key == CURVE_SPACING {
                    self.path.spacing = v;
                }
                if let Some(d) = at(SPACING) {
                    self.along[d].spacing = v;
                }
            }
            FieldValue::Angle(v) if v.is_finite() && key == ANGLE => self.angle = v,
            FieldValue::Bool(on) => match key {
                FULL => {
                    // The angle shown next is the one it had.
                    self.angle = self.turn();
                    self.full = on;
                }
                TURNED => self.turned = on,
                KEEP => self.keep = on,
                WHOLE => self.path.whole = on,
                CURVE_REVERSED => self.path.reversed = on,
                STAGGERED => {
                    self.staggered = on;
                    self.skipped.clear();
                }
                _ => {
                    if let Some(d) = at(REVERSED) {
                        self.along[d].reversed = on;
                    }
                }
            },
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if self.preloaded > 0 {
            self.preloaded -= 1;
            return Flow::Continue;
        }
        let Some(s) = self.sketch.and_then(|id| cx.doc.sketch(id)) else {
            return Flow::Continue;
        };
        let at = match item {
            SelItem::Element { id, .. } => Ref::curve(*id),
            SelItem::Point { at, .. } => *at,
            _ => return Flow::Continue,
        };
        let slot = self.current();
        if slot == ELEMENTS {
            // A copy of this pattern is not its original.
            let own = self
                .editing
                .and_then(|id| s.constraint(id))
                .is_some_and(|c| {
                    matches!(&c.kind, ConstraintKind::Pattern { copies, .. }
                    if copies.iter().any(|c| c.elements.contains(&at)))
                });
            if !own && self.elems.pick(item) {
                self.take(s);
                let ids = self.elems.ids.clone();
                cx.selection = ids
                    .into_iter()
                    .filter_map(|id| {
                        Some(SelItem::Element {
                            sketch: self.sketch?,
                            id,
                        })
                    })
                    .collect();
            }
        } else if slot == CENTER {
            if let Some(p) = s.point(&at) {
                self.center = at;
                self.centre = p;
                self.active = None;
            }
        } else if slot == CURVE {
            self.path.take(s, &at);
            if self.path.curve.is_some() {
                self.active = None;
            }
        } else if let Some(d) = LINE.iter().position(|k| *k == slot) {
            self.set_line(s, d, at);
        }
        Flow::Continue
    }

    fn rubber(&self) -> Vec<SketchEntity> {
        if self.validate().is_err() {
            return Vec::new();
        }
        self.steps()
            .into_iter()
            .flat_map(|step| self.curves.iter().map(move |(_, c)| self.image(c, step)))
            .collect()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if let Some(s) = self.sketch.and_then(|id| cx.doc.sketch(id)) {
            // What was picked may have been deleted since.
            self.take(s);
            if let Some((id, _)) = self.path.curve.take() {
                self.path.take(s, &Ref::curve(id));
            }
            for a in &mut self.along {
                a.line = a.line.filter(|l| direction(s, l).is_some());
            }
        }
        self.validate()?;
        let plain = (self.on_curve && self.keep).then(|| self.plain()).flatten();
        cx.doc.checkpoint();
        if let Some(s) = self.sketch.and_then(|id| cx.doc.sketch_mut(id)) {
            plain.as_ref().unwrap_or(self).apply(s);
        }
        cx.selection.clear();
        Ok(Flow::Finish)
    }
}
