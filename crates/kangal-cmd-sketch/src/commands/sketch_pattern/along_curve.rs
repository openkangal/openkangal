// SPDX-License-Identifier: AGPL-3.0-or-later
//! The pattern along a curve of the sketch: copies at equal steps of its
//! length. Along a line, a circle or an arc the relation kept is the one of a
//! row or of a pattern around the centre, where that says the same; along any
//! other curve it is `PatternLayout::Curve`.

use super::{anchor, Along, SketchPattern};
use crate::curve_steps::Run;
use crate::geom2;
use crate::sketch::{CurveStep, ElementId, PatternLayout, Ref, Sketch, SketchEntity};
use glam::DVec2;

/// The curve and how the copies stand on it.
#[derive(Clone, Debug)]
pub(super) struct Path {
    pub curve: Option<(ElementId, SketchEntity)>,
    pub number: i64,
    /// Spread evenly over what the curve has; otherwise by the spacing.
    pub whole: bool,
    pub spacing: f64,
    pub reversed: bool,
    /// The original is held too, one step from where the curve starts
    /// (Equidistant Points without the ends).
    pub inset: bool,
}

impl Default for Path {
    fn default() -> Self {
        Path {
            curve: None,
            number: 5,
            whole: true,
            spacing: 20.0,
            reversed: false,
            inset: false,
        }
    }
}

impl Path {
    /// The relation to keep.
    pub fn layout(&self, turned: bool) -> Option<PatternLayout> {
        let (id, curve) = self.curve.as_ref()?;
        let parts = if self.inset {
            self.number + 1
        } else if curve.is_closed_curve() {
            self.number
        } else {
            self.number - 1
        };
        Some(PatternLayout::Curve {
            curve: Ref::curve(*id),
            step: if self.whole {
                CurveStep::Share(parts as i32)
            } else {
                CurveStep::Length(self.spacing)
            },
            reversed: self.reversed,
            turned,
            inset: self.inset,
        })
    }

    /// The path of a kept pattern with `copies` places after the original.
    pub fn of(&mut self, s: &Sketch, layout: &PatternLayout, copies: i64) {
        let PatternLayout::Curve {
            curve,
            step,
            reversed,
            inset,
            ..
        } = layout
        else {
            return;
        };
        self.take(s, curve);
        self.reversed = *reversed;
        self.inset = *inset;
        self.number = 1 + copies;
        match *step {
            CurveStep::Length(v) => {
                self.whole = false;
                self.spacing = v;
            }
            CurveStep::Share(parts) => {
                self.whole = true;
                let closed = (self.curve.as_ref()).is_some_and(|c| c.1.is_closed_curve());
                self.number = match (*inset, closed) {
                    (true, _) => i64::from(parts) - 1,
                    (false, true) => i64::from(parts),
                    (false, false) => i64::from(parts) + 1,
                };
            }
        }
    }

    pub fn take(&mut self, s: &Sketch, at: &Ref) {
        let Some(id) = at.element() else {
            return;
        };
        let Some(curve) = s.element(id).map(|e| e.curve.clone()) else {
            return;
        };
        if !s.is_infinite(id) && Run::of(&curve).is_some() {
            self.curve = Some((id, curve));
        }
    }
}

impl SketchPattern {
    /// Where the original's first point stands along the curve, and the step
    /// from one copy to the next.
    fn steps_on(&self, run: &Run) -> Option<(DVec2, f64, f64)> {
        let (_, from) = self.curves.first().and_then(|(id, c)| anchor(*id, c))?;
        let s0 = run.nearest(from);
        let sign = if self.path.reversed { -1.0 } else { 1.0 };
        let step = if !self.path.whole {
            self.path.spacing
        } else if self.path.inset {
            run.length() / (self.path.number + 1) as f64
        } else if run.closed() {
            run.length() / self.path.number as f64
        } else {
            let left = if self.path.reversed {
                s0
            } else {
                run.length() - s0
            };
            left / (self.path.number - 1).max(1) as f64
        };
        Some((from, s0, sign * step))
    }

    /// Why the curve holds no such pattern.
    pub(super) fn path_refused(&self) -> Option<&'static str> {
        let Some((id, curve)) = &self.path.curve else {
            return Some("err_skp_curve");
        };
        if self.elems.ids.contains(id) {
            return Some("err_skp_curve_own");
        }
        let run = Run::of(curve)?;
        let Some((_, s0, step)) = self.steps_on(&run) else {
            return Some("err_modify_elements");
        };
        if step.abs() <= geom2::EPS {
            return Some("err_modify_value");
        }
        let last = s0 + step * (self.path.number - 1) as f64;
        run.at(last).is_none().then_some("err_skp_curve_short")
    }

    /// The same pattern as a row or around a centre; `None` where those say
    /// something else (an ellipse, a spline, upright copies beside a circle).
    pub(super) fn plain(&self) -> Option<SketchPattern> {
        if self.path.inset {
            return None;
        }
        let (id, curve) = self.path.curve.as_ref()?;
        let run = Run::of(curve)?;
        let (from, s0, step) = self.steps_on(&run)?;
        let mut out = SketchPattern {
            sketch: self.sketch,
            editing: self.editing,
            curves: self.curves.clone(),
            keep: true,
            ..Default::default()
        };
        out.elems.ids.clone_from(&self.elems.ids);
        if let SketchEntity::Line { .. } = curve {
            out.along[0] = Along {
                line: Some(Ref::curve(*id)),
                dir: run.direction(s0),
                reversed: step < 0.0,
                number: self.path.number,
                spacing: step.abs(),
            };
            out.along[1].number = 1;
            return Some(out);
        }
        let (centre, radius) = geom2::circle_of(curve)?;
        // Not turned, only what stands on the curve itself goes round alike.
        let on = (from.distance(centre) - radius).abs() <= 1.0e-9 * (1.0 + radius);
        if !(self.turned || on) {
            return None;
        }
        out.circle = true;
        out.center = Ref::center(*id);
        out.centre = centre;
        out.instances = self.path.number;
        out.angle = step / radius;
        out.full = (out.angle * out.instances as f64 - std::f64::consts::TAU).abs() < 1.0e-9;
        out.turned = self.turned;
        Some(out)
    }

    /// `curve` as copy `k` along the curve has it.
    pub(super) fn image_on_path(&self, curve: &SketchEntity, k: i32) -> SketchEntity {
        let on = self.path.curve.as_ref().and_then(|c| Run::of(&c.1));
        let Some((run, (from, s0, step))) = on.and_then(|r| {
            let steps = self.steps_on(&r)?;
            Some((r, steps))
        }) else {
            return curve.clone();
        };
        let s = s0 + step * f64::from(k);
        let (Some(foot), Some(to)) = (run.at(s0), run.at(s)) else {
            return curve.clone();
        };
        if !self.turned {
            return geom2::map_curve(curve, |p| p + (to - foot), false);
        }
        // The original keeps its place beside the curve.
        let turn = {
            let (u, v) = (run.direction(s0), run.direction(s));
            DVec2::new(u.dot(v), u.perp_dot(v))
        };
        let beside = turn.rotate(from - foot);
        geom2::map_curve(curve, |p| to + beside + turn.rotate(p - from), false)
    }
}
