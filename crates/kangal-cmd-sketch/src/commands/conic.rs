// SPDX-License-Identifier: AGPL-3.0-or-later
//! Conic, Parabola by Focus and Hyperbola by Focus (the Conic family;
//! docs/design/sketch-options.md). All three make a piece of a conic: a
//! spline of the form `Conic`, with its ends, the point its end tangents
//! meet in and the parameter rho.
//!
//! - Conic: the two ends, the point the tangents meet in, then a click the
//!   curve passes through, or a typed rho.
//! - Parabola: the focus, the apex, then the two ends.
//! - Hyperbola: the focus, the centre, the apex, then the two ends.
//! - Conic by five points: the two ends, then three points between.
//! - Conic by four points: the start, a point its tangent runs through, the
//!   end, then two points between.
//!
//! Ends clicked on a sketch point get a coincidence with it.

mod points;

use super::sketch_tools::{point_at, typed_value, H, V};
use crate::command::{Command, Cx, FieldValue, Flow, LiveField, Request};
use crate::kernel::spline_shape::{rho_through, SplineForm, SplineShape};
use crate::sketch::{ConstraintKind, ElementRole, Ref, SketchEntity};
use glam::DVec2;

const RHO: &str = "conic_rho";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Conic,
    Parabola,
    Hyperbola,
    FivePoints,
    FourPoints,
}

/// A piece of a conic: start, the point the tangents meet in, end, rho.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Arc {
    points: [DVec2; 3],
    rho: f64,
}

impl Arc {
    fn curve(self) -> Option<SketchEntity> {
        let curve = SketchEntity::Spline {
            points: self.points.to_vec(),
            closed: false,
            start_tangent: None,
            end_tangent: None,
            shape: SplineShape {
                form: SplineForm::Conic { rho: self.rho },
                ..Default::default()
            },
        };
        let whole = (self.points[1] - self.points[0]).perp_dot(self.points[2] - self.points[0]);
        (whole.abs() > 1.0e-9 && curve.spline_curve().is_some()).then_some(curve)
    }
}

/// The piece of the parabola with this focus and apex between the places
/// beside `from` and `to`.
fn parabola(focus: DVec2, apex: DVec2, from: DVec2, to: DVec2) -> Option<Arc> {
    let axis = (focus - apex).try_normalize()?;
    let side = axis.perp();
    // y = x² / (4 f), x along `side`.
    let four_f = 4.0 * focus.distance(apex);
    let at = |x: f64, y: f64| apex + side * x + axis * y;
    let [a, b] = [from, to].map(|p| (p - apex).dot(side));
    Some(Arc {
        points: [
            at(a, a * a / four_f),
            at((a + b) / 2.0, a * b / four_f),
            at(b, b * b / four_f),
        ],
        rho: 0.5,
    })
}

/// The piece of the branch of the hyperbola with this focus, centre and
/// apex between the places beside `from` and `to`.
fn hyperbola(focus: DVec2, centre: DVec2, apex: DVec2, from: DVec2, to: DVec2) -> Option<Arc> {
    let axis = (focus - centre).try_normalize()?;
    let side = axis.perp();
    let c = focus.distance(centre);
    let a = (apex - centre).dot(axis);
    if !(a > 1.0e-9 && a < c * (1.0 - 1.0e-9)) {
        return None;
    }
    let b = (c * c - a * a).sqrt();
    let at = |x: f64, y: f64| centre + axis * x + side * y;
    let [s, t] = [from, to].map(|p| ((p - centre).dot(side) / b).asinh());
    let (middle, half) = ((s + t) / 2.0, (t - s) / 2.0);
    let on = |t: f64| at(a * t.cosh(), b * t.sinh());
    let points = [
        on(s),
        at(
            a * middle.cosh() / half.cosh(),
            b * middle.sinh() / half.cosh(),
        ),
        on(t),
    ];
    let rho = rho_through(points[0], points[1], points[2], on(middle))?;
    Some(Arc { points, rho })
}

pub struct Conic {
    kind: Kind,
    points: Vec<DVec2>,
    /// What the clicked points snapped to.
    snaps: Vec<Option<Ref>>,
    cursor: DVec2,
    locks: Vec<(&'static str, f64)>,
}

impl Conic {
    pub fn new(kind: Kind) -> Self {
        Conic {
            kind,
            points: Vec::new(),
            snaps: Vec::new(),
            cursor: DVec2::ZERO,
            locks: Vec::new(),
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

    /// The last step: every point but the one under the cursor is there.
    fn last_step(&self) -> bool {
        self.points.len() + 1 == self.clicks()
    }

    fn clicks(&self) -> usize {
        match self.kind {
            Kind::Conic | Kind::Parabola => 4,
            Kind::Hyperbola | Kind::FivePoints | Kind::FourPoints => 5,
        }
    }

    /// The conic with `q` as the last point.
    fn arc(&self, q: DVec2) -> Option<Arc> {
        match (self.kind, self.points.as_slice()) {
            (Kind::Conic, &[start, end, apex]) => Some(Arc {
                points: [start, apex, end],
                rho: match self.lock(RHO) {
                    Some(rho) => rho,
                    None => rho_through(start, apex, end, q)?,
                },
            }),
            (Kind::Parabola, &[focus, apex, from]) => parabola(focus, apex, from, q),
            (Kind::Hyperbola, &[focus, centre, apex, from]) => {
                hyperbola(focus, centre, apex, from, q)
            }
            (Kind::FivePoints, &[start, end, a, b]) => points::five(start, end, [a, b, q]),
            (Kind::FourPoints, &[start, ahead, end, a]) => points::four(start, ahead, end, [a, q]),
            _ => None,
        }
    }

    fn commit(&mut self, cx: &mut Cx, q: DVec2, snap: Option<Ref>) -> Flow {
        self.cursor = q;
        if !self.last_step() {
            // Two points at one place make no conic.
            if self.points.iter().any(|p| p.distance(q) < 1.0e-9) {
                return Flow::Continue;
            }
            self.points.push(q);
            self.snaps.push(snap);
            self.locks.clear();
            return Flow::Continue;
        }
        let (Some(arc), Some(sketch)) = (self.arc(q), cx.active_sketch) else {
            return Flow::Continue;
        };
        let Some(curve) = arc.curve() else {
            return Flow::Continue;
        };
        cx.doc.checkpoint();
        let Some(s) = cx.doc.sketch_mut(sketch) else {
            return Flow::Finish;
        };
        let id = s.add(curve);
        s.set_role(
            id,
            match cx.element_mode {
                ElementRole::Axis => ElementRole::Standard,
                role => role,
            },
        );
        self.snaps.push(snap);
        let ends = match self.kind {
            Kind::Conic | Kind::FivePoints => [self.snaps[0], self.snaps[1]],
            Kind::FourPoints => [self.snaps[0], self.snaps[2]],
            _ => [self.snaps[self.snaps.len() - 2], snap],
        };
        for (own, target) in [Ref::start(id), Ref::end(id)].into_iter().zip(ends) {
            // Beside the curve the clicked place is not its end.
            let met = target.filter(|t| {
                s.point(t)
                    .zip(s.point(&own))
                    .is_none_or(|(p, q)| p.distance(q) < 1.0e-6)
            });
            if let Some(target) = met {
                crate::auto_constraint::add(s, ConstraintKind::Coincident { a: own, b: target });
            }
        }
        // The points between that are there already stay on the curve.
        let between = match self.kind {
            Kind::FivePoints => &self.snaps[2..],
            Kind::FourPoints => &self.snaps[3..],
            _ => &[],
        };
        for target in between.iter().flatten() {
            if !crate::auto_constraint::is_curve(s, target) {
                let (a, b) = (*target, Ref::curve(id));
                crate::auto_constraint::add(s, ConstraintKind::Coincident { a, b });
            }
        }
        cx.selection.clear();
        Flow::Finish
    }
}

impl Command for Conic {
    fn id(&self) -> &'static str {
        match self.kind {
            Kind::Conic => "conic",
            Kind::Parabola => "parabola",
            Kind::Hyperbola => "hyperbola",
            Kind::FivePoints => "conic_5pt",
            Kind::FourPoints => "conic_4pt",
        }
    }

    fn prompt(&self) -> &'static str {
        match (self.kind, self.points.len()) {
            (Kind::FivePoints | Kind::FourPoints, 4)
                if self.arc(self.resolve(self.cursor)).is_none() =>
            {
                "prompt_conic_no_piece"
            }
            (Kind::Conic | Kind::FivePoints | Kind::FourPoints, 0) => "prompt_conic_start",
            (Kind::Conic | Kind::FivePoints, 1) | (Kind::FourPoints, 2) => "prompt_conic_end",
            (Kind::FourPoints, 1) => "prompt_conic_ahead",
            (Kind::FivePoints | Kind::FourPoints, _) => "prompt_conic_on",
            (Kind::Conic, 2) => "prompt_conic_apex",
            (Kind::Conic, _) => "prompt_conic_through",
            (_, 0) => "prompt_conic_focus",
            (Kind::Hyperbola, 1) => "prompt_conic_centre",
            (Kind::Parabola, 1) | (Kind::Hyperbola, 2) => "prompt_conic_vertex",
            (Kind::Parabola, 2) | (Kind::Hyperbola, 3) => "prompt_conic_start",
            _ => "prompt_conic_end",
        }
    }

    fn request(&self) -> Request {
        Request {
            point: true,
            ..Default::default()
        }
    }

    fn point(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        let q = self.resolve(p);
        let typed = self.lock(H).is_some() && self.lock(V).is_some();
        let snap = cx
            .snapped
            .filter(|_| q == p)
            .or_else(|| point_at(cx, q, typed));
        self.commit(cx, q, snap)
    }

    fn hover(&mut self, p: DVec2) {
        self.cursor = p;
    }

    /// The curve once it is known, the way to it before.
    fn rubber(&self) -> Vec<SketchEntity> {
        let q = self.resolve(self.cursor);
        if let Some(curve) = self.arc(q).and_then(Arc::curve) {
            return vec![curve];
        }
        let line = |a: DVec2, b: DVec2| SketchEntity::Line { a, b };
        match (self.kind, self.points.as_slice()) {
            (Kind::Conic, &[start, end]) => vec![line(start, q), line(q, end)],
            (Kind::Conic, &[start, end, apex]) => vec![line(start, apex), line(apex, end)],
            (_, &[.., last]) if last != q => vec![line(last, q)],
            _ => Vec::new(),
        }
    }

    fn live_fields(&self) -> Vec<LiveField> {
        let q = self.resolve(self.cursor);
        let mut out: Vec<LiveField> = [(H, q.x), (V, q.y)]
            .into_iter()
            .map(|(key, v)| LiveField {
                key,
                value: FieldValue::Length(v),
                locked: self.lock(key).is_some(),
            })
            .collect();
        if self.kind == Kind::Conic && self.last_step() {
            out.push(LiveField {
                key: RHO,
                value: FieldValue::Number(self.arc(q).map_or(0.5, |a| a.rho)),
                locked: self.lock(RHO).is_some(),
            });
        }
        out
    }

    fn set_live(&mut self, cx: &mut Cx, key: &str, value: Option<FieldValue>) -> Flow {
        if key == RHO && self.kind == Kind::Conic && self.last_step() {
            self.locks.retain(|l| l.0 != RHO);
            let Some(FieldValue::Number(v) | FieldValue::Length(v)) = value else {
                return Flow::Continue;
            };
            if !(v > 0.0 && v < 1.0) {
                return Flow::Continue;
            }
            self.locks.push((RHO, v));
            if cx.live_hold {
                return Flow::Continue;
            }
            return self.commit(cx, self.cursor, None);
        }
        let Some(&key) = [H, V].iter().find(|k| **k == key) else {
            return Flow::Continue;
        };
        self.locks.retain(|l| l.0 != key);
        if let Some(v) = typed_value(value, true) {
            self.locks.push((key, v));
        }
        if self.lock(H).is_some() && self.lock(V).is_some() && !cx.live_hold {
            let p = self.resolve(self.cursor);
            let snap = point_at(cx, p, true);
            return self.commit(cx, p, snap);
        }
        Flow::Continue
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(x: f64, y: f64) -> DVec2 {
        DVec2::new(x, y)
    }

    fn samples(arc: Arc) -> Vec<DVec2> {
        let c = arc.curve().unwrap().spline_curve().unwrap();
        let [a, b] = c.domain();
        (0..=40)
            .map(|k| c.eval(a + (b - a) * k as f64 / 40.0))
            .collect()
    }

    #[test]
    fn a_parabola_is_as_far_from_its_focus_as_from_its_directrix() {
        // A turned headlamp reflector: focus 12 mm before the apex.
        let (focus, apex) = (v(30.0, 41.0), v(30.0 - 12.0 * 0.6, 41.0 - 12.0 * 0.8));
        let axis = v(0.6, 0.8);
        let arc = parabola(focus, apex, v(-20.0, 90.0), v(95.0, 20.0)).unwrap();
        for p in samples(arc) {
            let directrix = (p - apex).dot(axis) + 12.0;
            assert!((p.distance(focus) - directrix).abs() < 1e-9);
        }
    }

    #[test]
    fn a_hyperbola_keeps_the_difference_of_its_focal_distances() {
        let (focus, centre, apex) = (v(50.0, 0.0), v(0.0, 0.0), v(30.0, 0.0));
        let arc = hyperbola(focus, centre, apex, v(70.0, -60.0), v(60.0, 90.0)).unwrap();
        assert!(arc.rho > 0.5);
        for p in samples(arc) {
            assert!((p.distance(-focus) - p.distance(focus) - 60.0).abs() < 1e-8);
        }
        assert!(hyperbola(focus, centre, v(60.0, 0.0), v(70.0, -6.0), v(6.0, 9.0)).is_none());
    }
}
