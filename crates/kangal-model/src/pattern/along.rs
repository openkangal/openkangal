// SPDX-License-Identifier: AGPL-3.0-or-later
//! A direction of a rectangular pattern that follows a curve: places counted
//! by length along it (docs/design/part-options.md, section 4).

use super::{geometry, Build, Document, FeatureId, PatternDirection, Reference};
use crate::body::Body;
use crate::doc::{row_offset, SpacingMode};
use glam::{DMat3, DQuat, DVec3};
use kangal_kernel::rib::{CenterCurve, PathSeg};
use kangal_kernel::transform::Transform;

/// How finely a curve is searched for the place next to the object, and how
/// finely the turn along a free curve is followed.
const SAMPLES: usize = 64;
/// How far past its end, in mm, a curve still holds an instance.
const PAST_END: f64 = 1e-6;

/// A curve walked by length.
struct Walk {
    segs: Vec<(PathSeg, f64)>,
    total: f64,
    closed: bool,
}

fn length_of(seg: &PathSeg) -> f64 {
    match seg {
        PathSeg::Line { a, b } => a.distance(*b),
        PathSeg::Arc {
            center,
            start,
            angle,
            ..
        } => center.distance(*start) * angle,
        PathSeg::Curve(c) => c.length(),
    }
}

/// The parameter of `seg`, `length` long, at `s` mm from its start.
fn parameter(seg: &PathSeg, length: f64, s: f64) -> f64 {
    match seg {
        PathSeg::Line { .. } => s / length,
        PathSeg::Arc { angle, .. } => angle * s / length,
        PathSeg::Curve(c) => c.param_at_length(s, 1e-10 * length.max(1.0)),
    }
}

/// How `seg` turns from its start to `s`.
fn turn_within(seg: &PathSeg, length: f64, s: f64) -> DQuat {
    match seg {
        PathSeg::Line { .. } => DQuat::IDENTITY,
        PathSeg::Arc { axis, angle, .. } => DQuat::from_axis_angle(*axis, angle * s / length),
        PathSeg::Curve(_) => {
            let tangent = |k: usize| {
                let at = s * k as f64 / SAMPLES as f64;
                seg.eval(parameter(seg, length, at)).1
            };
            (0..SAMPLES).fold(DQuat::IDENTITY, |turn, k| {
                DQuat::from_rotation_arc(tangent(k), tangent(k + 1)) * turn
            })
        }
    }
}

impl Walk {
    fn new(curve: CenterCurve) -> Option<Walk> {
        let segs: Vec<(PathSeg, f64)> = curve
            .segs
            .into_iter()
            .map(|seg| {
                let length = length_of(&seg);
                (seg, length)
            })
            .filter(|(_, length)| *length > 0.0)
            .collect();
        let total = segs.iter().map(|(_, length)| length).sum();
        (!segs.is_empty()).then_some(Walk {
            segs,
            total,
            closed: curve.closed,
        })
    }

    /// `s` on the curve: round a closed one, `None` past an open one.
    fn place(&self, s: f64) -> Option<f64> {
        if self.closed {
            return Some(s.rem_euclid(self.total));
        }
        let within = s >= -PAST_END && s <= self.total + PAST_END;
        within.then(|| s.clamp(0.0, self.total))
    }

    /// The segment `s` lies in and how far into it.
    fn segment(&self, s: f64) -> (usize, f64) {
        let mut rest = s;
        for (i, (_, length)) in self.segs.iter().enumerate() {
            if rest <= *length {
                return (i, rest);
            }
            rest -= length;
        }
        let last = self.segs.len() - 1;
        (last, self.segs[last].1)
    }

    /// The point and the direction of travel at `s`.
    fn eval(&self, s: f64) -> (DVec3, DVec3) {
        let (i, local) = self.segment(s);
        let (seg, length) = &self.segs[i];
        seg.eval(parameter(seg, *length, local))
    }

    /// How the curve turns from its start to `s`, with no turn about its
    /// own direction.
    fn turn(&self, s: f64) -> DQuat {
        let (last, local) = self.segment(s);
        let mut turn = DQuat::IDENTITY;
        for (i, (seg, length)) in self.segs[..=last].iter().enumerate() {
            if i > 0 {
                let before = self.segs[i - 1].0.end().1;
                turn = DQuat::from_rotation_arc(before, seg.start().1) * turn;
            }
            let to = if i == last { local } else { *length };
            turn = turn_within(seg, *length, to) * turn;
        }
        turn
    }

    /// The place next to `p`; of several as near, the first.
    fn nearest(&self, p: DVec3) -> f64 {
        let n = SAMPLES * self.segs.len();
        let step = self.total / n as f64;
        let distance = |k: usize| self.eval(step * k as f64).0.distance(p);
        let mut best = (0, distance(0));
        for k in 1..=n {
            let d = distance(k);
            if d < best.1 - 1e-9 {
                best = (k, d);
            }
        }
        // Between its neighbours: where the curve runs square to the way
        // to `p`.
        let slope = |s: f64| {
            let (q, t) = self.eval(self.place(s).unwrap_or(s.clamp(0.0, self.total)));
            (q - p).dot(t)
        };
        let middle = step * best.0 as f64;
        let (mut lo, mut hi) = (middle - step, middle + step);
        if !self.closed {
            (lo, hi) = (lo.max(0.0), hi.min(self.total));
        }
        if slope(lo) > 0.0 || slope(hi) < 0.0 {
            return middle;
        }
        for _ in 0..60 {
            let half = 0.5 * (lo + hi);
            if slope(half) < 0.0 {
                lo = half;
            } else {
                hi = half;
            }
        }
        let found = 0.5 * (lo + hi);
        self.place(found).unwrap_or(middle)
    }
}

/// The curve `reference` names for a pattern; `None` when it gives a
/// straight direction.
fn curve_of(
    doc: &Document,
    built: &Build,
    input: Option<&Body>,
    feature: Option<FeatureId>,
    reference: &Reference,
) -> Option<Walk> {
    let drawn = matches!(reference, Reference::Plane(id) if doc.sketch(*id).is_some());
    let straight = || {
        geometry(doc, built, input, feature, reference)
            .ok()?
            .direction()
    };
    if !drawn && straight().is_some() {
        return None;
    }
    let body_of = |id: FeatureId| built.body(built.home(id));
    let curve = crate::rib::center_curve(doc, built, input, feature, reference, &body_of);
    Walk::new(curve.ok()?)
}

/// Does `reference` lead a pattern along a curve?
pub fn is_curve(
    doc: &Document,
    built: &Build,
    input: Option<&Body>,
    feature: Option<FeatureId>,
    reference: &Reference,
) -> bool {
    curve_of(doc, built, input, feature, reference).is_some()
}

/// One direction ready to give its instances: along a line or a curve.
pub(super) struct Course {
    pub count: u32,
    pub spacing: f64,
    /// The straight direction as it is reversed; zero along a curve.
    pub direction: DVec3,
    curve: Option<(Walk, f64)>,
    sign: f64,
    follow: bool,
}

impl Course {
    /// Direction `d` for an object at `centre`; `missing` is said when it
    /// needs a reference.
    pub fn new(
        doc: &Document,
        built: &Build,
        input: Option<&Body>,
        feature: Option<FeatureId>,
        d: &PatternDirection,
        centre: Option<DVec3>,
        missing: &'static str,
    ) -> Result<Course, &'static str> {
        let (count, spacing) = d.layout()?;
        let sign = if d.reversed { -1.0 } else { 1.0 };
        let mut course = Course {
            count,
            spacing,
            direction: DVec3::ZERO,
            curve: None,
            sign,
            follow: d.follow,
        };
        if count <= 1 {
            course.spacing = 0.0;
            return Ok(course);
        }
        let reference = d.reference.as_ref().ok_or(missing)?;
        if let Some(me) = feature {
            if reference
                .features()
                .iter()
                .any(|&f| doc.is_downstream(f, me))
            {
                return Err("err_ref_later");
            }
        }
        let Some(walk) = curve_of(doc, built, input, feature, reference) else {
            let dir = geometry(doc, built, input, feature, reference)?
                .direction()
                .ok_or("err_ref_not_direction")?;
            if d.mode == SpacingMode::WholeCurve {
                return Err("err_pattern_whole_curve");
            }
            course.direction = dir * sign;
            return Ok(course);
        };
        let whole = d.mode == SpacingMode::WholeCurve;
        if whole {
            let gaps = if walk.closed { count } else { count - 1 };
            course.spacing = walk.total / f64::from(gaps);
        }
        // Over the whole of an open curve the object stands at its row's
        // place; otherwise where it is.
        let from = if whole && !walk.closed {
            let before = course.spacing * row_offset(d.row.saturating_sub(1), count, 1)?;
            if d.reversed {
                walk.total - before
            } else {
                before
            }
        } else {
            centre.map_or(0.0, |c| walk.nearest(c))
        };
        course.curve = Some((walk, from));
        Ok(course)
    }

    /// The motion `s` mm along the course.
    pub fn motion(&self, s: f64) -> Result<Transform, &'static str> {
        let Some((walk, from)) = &self.curve else {
            return Ok(Transform::translation(self.direction * s));
        };
        let to = walk
            .place(from + self.sign * s)
            .ok_or("err_pattern_past_end")?;
        let (p, q) = (walk.eval(*from).0, walk.eval(to).0);
        if !self.follow {
            return Ok(Transform::translation(q - p));
        }
        let turn = DMat3::from_quat(walk.turn(to) * walk.turn(*from).inverse());
        Transform::from_parts(turn, q - turn * p).ok_or("err_pattern_past_end")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    /// A line of 10 along x, then a quarter circle of radius 10 upwards.
    fn bent() -> Walk {
        let segs = vec![
            PathSeg::Line {
                a: DVec3::ZERO,
                b: DVec3::X * 10.0,
            },
            PathSeg::Arc {
                center: DVec3::new(10.0, 10.0, 0.0),
                axis: DVec3::Z,
                start: DVec3::X * 10.0,
                angle: TAU / 4.0,
            },
        ];
        Walk::new(CenterCurve {
            segs,
            closed: false,
        })
        .unwrap()
    }

    #[test]
    fn a_curve_is_walked_and_turned_by_length() {
        let w = bent();
        assert!((w.total - (10.0 + 2.5 * TAU)).abs() < 1e-12);
        let end = w.eval(w.total).0;
        assert!(end.distance(DVec3::new(20.0, 10.0, 0.0)) < 1e-12);
        assert!((w.turn(w.total) * DVec3::X).distance(DVec3::Y) < 1e-12);
        assert!(w.place(w.total + 1.0).is_none());
    }

    #[test]
    fn the_nearest_place_is_square_to_the_curve() {
        let w = bent();
        assert!((w.nearest(DVec3::new(4.0, -3.0, 0.0)) - 4.0).abs() < 1e-9);
        let half = 0.125 * TAU;
        let on = DVec3::new(10.0 + 12.0 * half.sin(), 10.0 - 12.0 * half.cos(), 0.0);
        assert!((w.nearest(on) - (10.0 + 10.0 * half)).abs() < 1e-9);
    }
}
