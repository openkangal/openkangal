// SPDX-License-Identifier: AGPL-3.0-or-later
//! Equidistant Points: points at equal steps along a curve of the sketch
//! (docs/design/sketch-options.md). They lie on the curve; on lines, circles
//! and arcs each inner one is held as far from the one before as from the one
//! after, on ellipses and splines they are a pattern along the curve: the
//! spacing stays even when the curve changes. The same window places points
//! where two curves cross and at the foot of a point (`points_at`).

use super::points_at::{PointsAt, Way};
use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::constrain::on_current_branch;
use crate::curve_steps::Run;
use crate::sketch::{
    ConstraintKind, CurveStep, ElementId, ElementRole, PatternCopy, PatternLayout, Ref, Sketch,
    SketchEntity,
};
use glam::DVec2;

const CURVE: &str = "poc_curve";
const NUMBER: &str = "poc_number";
const BY: &str = "poc_by";
const BYS: [&str; 4] = [
    "poc_by_number",
    "poc_by_spacing",
    "poc_by_crossing",
    "poc_by_foot",
];
const SPACING: &str = "poc_spacing";
const ENDS: &str = "poc_ends";
const REVERSED: &str = "poc_reversed";
const TIED: &str = "poc_tied";
const NOTE: &str = "poc_note";
/// The most points made at once: each is solved with the sketch.
const MOST: i64 = 200;

pub struct PointsOnCurve {
    /// Not in steps but at certain places.
    way: Option<Way>,
    at: PointsAt,
    curve: Option<(ElementId, SketchEntity)>,
    number: i64,
    by_spacing: bool,
    spacing: f64,
    ends: bool,
    reversed: bool,
    tied: bool,
}

impl Default for PointsOnCurve {
    fn default() -> Self {
        PointsOnCurve {
            way: None,
            at: PointsAt::default(),
            curve: None,
            number: 5,
            by_spacing: false,
            spacing: 10.0,
            ends: true,
            reversed: false,
            tied: true,
        }
    }
}

/// A point to make, and the end of the curve it stands on.
struct Place {
    p: DVec2,
    end: Option<bool>,
}

impl PointsOnCurve {
    fn take(&mut self, sketch: &Sketch, id: ElementId) {
        let Some(e) = sketch.element(id) else {
            return;
        };
        if !sketch.is_infinite(id) && Run::of(&e.curve).is_some() {
            self.curve = Some((id, e.curve.clone()));
        }
    }

    /// Chooses one of [`BYS`].
    fn go_by(&mut self, selected: usize) {
        self.by_spacing = selected == 1;
        self.way = match selected {
            2 => Some(Way::Crossing),
            3 => Some(Way::Foot),
            _ => None,
        };
        if self.way.is_some() {
            let held = self.curve.as_ref();
            self.at
                .start_with(held.map(|(id, c)| (Ref::curve(*id), c.clone())));
        }
    }

    fn by(&self) -> usize {
        match self.way {
            None => usize::from(self.by_spacing),
            Some(Way::Crossing) => 2,
            Some(Way::Foot) => 3,
        }
    }

    fn places(&self) -> Vec<Place> {
        let Some(run) = self.curve.as_ref().and_then(|c| Run::of(&c.1)) else {
            return Vec::new();
        };
        let l = run.length();
        let lengths: Vec<f64> = if self.by_spacing {
            // From the start, as many as the curve holds; a closed one ends
            // before it comes back.
            let n = (l / self.spacing.max(1.0e-6) + 1.0e-9)
                .floor()
                .min(MOST as f64) as i64;
            let whole = (n as f64 * self.spacing - l).abs() <= 1.0e-9 * l;
            let last = if run.closed() && whole { n - 1 } else { n };
            (i64::from(!self.ends && !run.closed())..=last)
                .map(|k| k as f64 * self.spacing)
                .filter(|s| run.closed() || self.ends || l - s > 1.0e-9 * l)
                .collect()
        } else if run.closed() {
            let step = l / self.number as f64;
            (0..self.number).map(|k| k as f64 * step).collect()
        } else if self.ends && self.number > 1 {
            let step = l / (self.number - 1) as f64;
            (0..self.number).map(|k| k as f64 * step).collect()
        } else {
            let step = l / (self.number + 1) as f64;
            (1..=self.number).map(|k| k as f64 * step).collect()
        };
        let at_end = |s: f64| {
            let near = |x: f64| !run.closed() && (s - x).abs() <= 1.0e-9 * l;
            near(0.0).then_some(false).or(near(l).then_some(true))
        };
        lengths
            .into_iter()
            .map(|s| if self.reversed { l - s } else { s })
            .filter_map(|s| {
                Some(Place {
                    p: run.at(s)?,
                    end: at_end(s),
                })
            })
            .collect()
    }

    /// Do the steps along the curve have equal chords?
    fn even_chords(&self) -> bool {
        matches!(
            self.curve,
            Some((
                _,
                SketchEntity::Line { .. } | SketchEntity::Circle { .. } | SketchEntity::Arc { .. }
            ))
        )
    }

    /// The points `ids` as a pattern along the curve, led by the first.
    fn pattern(&self, ids: &[ElementId]) -> Option<ConstraintKind> {
        let (curve, shape) = self.curve.as_ref()?;
        let n = ids.len() as i32;
        let inset = !self.ends && !shape.is_closed_curve();
        Some(ConstraintKind::Pattern {
            source: vec![Ref::curve(*ids.first()?)],
            copies: ids[1..]
                .iter()
                .zip(1..)
                .map(|(id, k)| PatternCopy {
                    elements: vec![Ref::curve(*id)],
                    step: [k, 0],
                })
                .collect(),
            layout: PatternLayout::Curve {
                curve: Ref::curve(*curve),
                step: if self.by_spacing {
                    CurveStep::Length(self.spacing)
                } else if inset {
                    CurveStep::Share(n + 1)
                } else if shape.is_closed_curve() {
                    CurveStep::Share(n)
                } else {
                    CurveStep::Share(n - 1)
                },
                reversed: self.reversed,
                turned: false,
                inset,
            },
        })
    }

    fn make(&self, s: &mut Sketch, role: ElementRole) {
        let Some((curve, _)) = self.curve else {
            return;
        };
        let places = self.places();
        let ids: Vec<ElementId> = places
            .iter()
            .map(|place| {
                let id = s.add(SketchEntity::Point { p: place.p });
                s.set_role(id, role);
                id
            })
            .collect();
        let patterned = self.tied && !self.even_chords() && ids.len() > 1;
        // In a pattern the first one leads and the others follow it.
        let held = if patterned { 1 } else { ids.len() };
        for (id, place) in ids.iter().zip(&places).take(held) {
            let on = match place.end {
                Some(false) => Ref::start(curve),
                Some(true) => Ref::end(curve),
                None => Ref::curve(curve),
            };
            s.constrain(ConstraintKind::Coincident {
                a: Ref::start(*id),
                b: on,
            });
        }
        if patterned {
            if let Some(kind) = self.pattern(&ids) {
                s.constrain(kind);
            }
            return;
        }
        if !(self.tied && self.even_chords()) {
            return;
        }
        let mut auto = Vec::new();
        for w in ids.windows(3) {
            let kind = on_current_branch(
                s,
                ConstraintKind::Equidistant {
                    point: Ref::start(w[1]),
                    a: Ref::start(w[0]),
                    b: Ref::start(w[2]),
                    side: 1,
                },
            );
            auto.push(s.constrain(kind));
        }
        crate::auto_constraint::prune(s, &auto);
    }
}

impl Command for PointsOnCurve {
    fn id(&self) -> &'static str {
        "points_on_curve"
    }

    fn prompt(&self) -> &'static str {
        match self.way {
            Some(Way::Crossing) => return "prompt_poc_crossing",
            Some(Way::Foot) => return "prompt_poc_foot",
            None => {}
        }
        if self.curve.is_some() {
            "prompt_points_on_curve_ok"
        } else {
            "prompt_points_on_curve"
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::SketchGeometry),
            dialog: true,
            ..Default::default()
        }
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let by = row(
            BY,
            FieldValue::Choice {
                options: &BYS,
                selected: self.by(),
            },
        );
        if let Some(way) = self.way {
            let mut out = self.at.rows(way);
            out.insert(1, by);
            return out;
        }
        let closed = self
            .curve
            .as_ref()
            .is_some_and(|(_, c)| c.is_closed_curve());
        let mut out = vec![
            row(
                CURVE,
                FieldValue::Slot {
                    filled: self
                        .curve
                        .as_ref()
                        .map(|(id, _)| Pick::Sketch(Ref::curve(*id))),
                    active: true,
                },
            ),
            by,
        ];
        if self.by_spacing {
            out.push(row(SPACING, FieldValue::Length(self.spacing)));
            out.push(row(NOTE, FieldValue::Count(self.places().len())));
        } else {
            out.push(row(
                NUMBER,
                FieldValue::Integer {
                    value: self.number,
                    min: 1,
                    max: MOST,
                },
            ));
        }
        if !closed {
            out.push(row(ENDS, FieldValue::Bool(self.ends)));
        }
        out.push(row(REVERSED, FieldValue::Bool(self.reversed)));
        out.push(row(TIED, FieldValue::Bool(self.tied)));
        out
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let (true, FieldValue::Slot { filled, .. }) = (self.way.is_some(), &value) {
            if self.at.press(key, filled.is_none()) {
                return;
            }
        }
        match (key, value) {
            (CURVE, FieldValue::Slot { filled: None, .. }) => self.curve = None,
            (BY, FieldValue::Choice { selected, .. }) => self.go_by(selected),
            (NUMBER, FieldValue::Integer { value, .. }) => self.number = value.clamp(1, MOST),
            (SPACING, FieldValue::Length(v)) if v.is_finite() => self.spacing = v,
            (ENDS, FieldValue::Bool(on)) => self.ends = on,
            (REVERSED, FieldValue::Bool(on)) => self.reversed = on,
            (TIED, FieldValue::Bool(on)) => self.tied = on,
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let Some(way) = self.way {
            if let Some(sketch) = cx.active_sketch.and_then(|s| cx.doc.sketch(s)) {
                self.at.pick(way, sketch, item);
            }
            return Flow::Continue;
        }
        let SelItem::Element { id, .. } = item else {
            return Flow::Continue;
        };
        if let Some(sketch) = cx.active_sketch.and_then(|s| cx.doc.sketch(s)) {
            self.take(sketch, *id);
        }
        Flow::Continue
    }

    fn rubber(&self) -> Vec<SketchEntity> {
        if let Some(way) = self.way {
            let places = self.at.places(way).unwrap_or_default();
            return (places.into_iter())
                .map(|p| SketchEntity::Point { p })
                .collect();
        }
        if self.by_spacing && self.spacing <= 1.0e-6 {
            return Vec::new();
        }
        self.places()
            .into_iter()
            .map(|place| SketchEntity::Point { p: place.p })
            .collect()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if let Some(way) = self.way {
            self.at.places(way)?;
        } else if self.curve.is_none() {
            return Err("err_points_on_curve");
        } else if self.by_spacing && self.spacing <= 1.0e-6 || self.places().is_empty() {
            return Err("err_modify_value");
        }
        let role = match cx.element_mode {
            ElementRole::Axis => ElementRole::Standard,
            role => role,
        };
        cx.doc.checkpoint();
        if let Some(s) = cx.active_sketch.and_then(|id| cx.doc.sketch_mut(id)) {
            match self.way {
                Some(way) => self.at.make(way, s, role)?,
                None => self.make(s, role),
            }
        }
        cx.selection.clear();
        Ok(Flow::Finish)
    }
}
