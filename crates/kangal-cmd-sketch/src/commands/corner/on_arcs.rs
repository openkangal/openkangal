// SPDX-License-Identifier: AGPL-3.0-or-later
//! Chamfers where an arc takes part (docs/design/sketch-options.md, "Chamfers
//! on arcs"): the lengths are walked from the corner along the elements, on an
//! arc by its own length, and the angle is against the tangent where the
//! chamfer begins.

use super::{Corner, Plan, HYPOTENUSE, LENGTH1, LENGTH2, TWO_LENGTHS};
use crate::commands::sketch_tools::{ANGLE, LENGTH};
use crate::geom2;
use crate::sketch::{ConstraintKind, ElementId, ElementRole, Ref, Sketch, SketchEntity};
use glam::DVec2;
use std::f64::consts::PI;

/// One way along the carrier of an element, from the corner.
#[derive(Clone, Copy, Debug)]
pub(super) enum Walk {
    Line {
        from: DVec2,
        dir: DVec2,
    },
    Round {
        from: DVec2,
        center: DVec2,
        sign: f64,
    },
}

impl Walk {
    fn of(curve: &SketchEntity, from: DVec2, sign: f64) -> Option<Walk> {
        if let Some(dir) = geom2::direction(curve) {
            let dir = dir * sign;
            return Some(Walk::Line { from, dir });
        }
        let (center, _) = geom2::circle_of(curve)?;
        Some(Walk::Round { from, center, sign })
    }

    /// The place `l` along it, and the direction it goes on in there.
    pub(super) fn at(&self, l: f64) -> (DVec2, DVec2) {
        match *self {
            Walk::Line { from, dir } => (from + dir * l, dir),
            Walk::Round { from, center, sign } => {
                let arm = from - center;
                let arm = DVec2::from_angle(sign * l / arm.length()).rotate(arm);
                (center + arm, arm.perp().normalize_or_zero() * sign)
            }
        }
    }

    /// How far along it the place nearest `p` is; below nought behind it.
    fn to(&self, p: DVec2) -> f64 {
        match *self {
            Walk::Line { from, dir } => (p - from).dot(dir),
            Walk::Round { from, center, sign } => {
                let (arm, out) = (from - center, p - center);
                let turn = arm.perp_dot(out).atan2(arm.dot(out));
                sign * turn * arm.length()
            }
        }
    }

    /// The longest way that makes sense: half a round.
    fn longest(&self) -> f64 {
        match self {
            Walk::Line { .. } => f64::INFINITY,
            Walk::Round { from, center, .. } => from.distance(*center) * PI,
        }
    }
}

/// How far along `two` the ray meets it that leaves `one` at `l`, turned by
/// `angle` from the way back to the corner towards `two`.
fn met(one: &Walk, two: &Walk, other: &SketchEntity, l: f64, angle: f64) -> Option<f64> {
    let (p, on) = one.at(l);
    let side = (-one.at(0.0).1).perp_dot(two.at(0.0).1).signum();
    let ray = DVec2::from_angle(side * angle).rotate(-on);
    let line = SketchEntity::Line { a: p, b: p + ray };
    geom2::carrier_intersections(&line, other)
        .into_iter()
        .filter(|q| (*q - p).dot(ray) > geom2::EPS)
        .map(|q| two.to(q))
        .filter(|d| *d > geom2::EPS)
        .min_by(f64::total_cmp)
}

/// The lengths along both for the values typed; `free`: those the cursor
/// gives where none is.
fn lengths(
    tool: &Corner,
    walks: [&Walk; 2],
    other: &SketchEntity,
    free: [f64; 2],
) -> Option<(f64, f64)> {
    let [one, two] = walks;
    let angle = tool.lock(ANGLE);
    let along = |l: f64| match angle {
        Some(t) => met(one, two, other, l, t),
        None => Some(free[1]),
    };
    match tool.mode {
        TWO_LENGTHS => Some((
            tool.lock(LENGTH1).unwrap_or(free[0]),
            tool.lock(LENGTH2).unwrap_or(free[1]),
        )),
        HYPOTENUSE => {
            let Some(h) = tool.lock(LENGTH) else {
                return Some((free[0], along(free[0])?));
            };
            // The first length that gives the chamfer its own length: it
            // grows with it.
            let both = |l: f64| match angle {
                Some(t) => met(one, two, other, l, t).map(|d| (l, d)),
                None => Some((l, l * free[1] / free[0])),
            };
            let off = |l: f64| {
                let (a, b) = both(l)?;
                Some(one.at(a).0.distance(two.at(b).0) - h)
            };
            let top = one.longest().min(two.longest()).min(100.0 * h);
            let (mut low, mut high) = (0.0, top);
            for _ in 0..200 {
                let middle = 0.5 * (low + high);
                // Beyond the reach of the other element it is too long.
                match off(middle) {
                    Some(d) if d < 0.0 => low = middle,
                    _ => high = middle,
                }
            }
            let l = 0.5 * (low + high);
            (off(l)?.abs() <= 1e-7 * h.max(1.0)).then(|| both(l))?
        }
        _ => {
            let l = tool.lock(LENGTH1).unwrap_or(free[0]);
            Some((l, along(l)?))
        }
    }
}

/// The chamfers between two elements of which one at least is an arc.
pub(super) fn chamfers(tool: &Corner, c1: &SketchEntity, c2: &SketchEntity) -> Vec<Plan> {
    let mut out = Vec::new();
    for corner in geom2::carrier_intersections(c1, c2) {
        for (s1, s2) in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
            let walks = (Walk::of(c1, corner, s1), Walk::of(c2, corner, s2));
            if let (Some(one), Some(two)) = walks {
                out.extend(plan(tool, [c1, c2], corner, [one, two]));
            }
        }
    }
    out
}

fn plan(
    tool: &Corner,
    [c1, c2]: [&SketchEntity; 2],
    corner: DVec2,
    [one, two]: [Walk; 2],
) -> Option<Plan> {
    let free = [one.to(tool.cursor).abs(), two.to(tool.cursor).abs()];
    if free[0] <= geom2::EPS && free[1] <= geom2::EPS {
        return None;
    }
    let (d1, d2) = lengths(tool, [&one, &two], c2, free)?;
    let fits = |d: f64, w: &Walk| d.is_finite() && d > geom2::EPS && d < w.longest();
    if !fits(d1, &one) || !fits(d2, &two) {
        return None;
    }
    let (t1, t2) = (one.at(d1).0, two.at(d2).0);
    // An arc is not made longer for it.
    let on = |c: &SketchEntity, t: DVec2| {
        !matches!(c, SketchEntity::Arc { .. }) || geom2::contains(c, t)
    };
    if !on(c1, t1) || !on(c2, t2) {
        return None;
    }
    let keep1 = geom2::survivor(c1, corner, t1)?;
    let keep2 = geom2::survivor(c2, corner, t2)?;
    let joint = SketchEntity::Line { a: t1, b: t2 };
    // It may not cut through what stays of the elements.
    let crosses = |c: &SketchEntity, keep, t: DVec2| {
        let stays = super::Piece::cut_back(c, keep, t);
        stays.is_some_and(|p| {
            geom2::intersections(&joint, &p.curve)
                .iter()
                .any(|q| q.distance(t1) > 1e-6 && q.distance(t2) > 1e-6)
        })
    };
    if crosses(c1, keep1, t1) || crosses(c2, keep2, t2) {
        return None;
    }
    Some(Plan {
        t1,
        t2,
        keep1,
        keep2,
        joint,
        second: None,
        t1_first: true,
        size: (d1, d2),
    })
}

/// Where the carriers of the two elements meet nearest to a chamfer from `t1`
/// to `t2`.
pub(super) fn corner_at(
    c1: &SketchEntity,
    c2: &SketchEntity,
    t1: DVec2,
    t2: DVec2,
) -> Option<DVec2> {
    let off = |p: &DVec2| p.distance(t1) + p.distance(t2);
    geom2::carrier_intersections(c1, c2)
        .into_iter()
        .min_by(|p, q| off(p).total_cmp(&off(q)))
}

/// The way from `t` back to `corner` along `curve`, for the angle there.
pub(super) fn back(curve: &SketchEntity, t: DVec2, corner: DVec2) -> DVec2 {
    let Some((center, _)) = geom2::circle_of(curve) else {
        return corner - t;
    };
    let (arm, out) = (t - center, corner - center);
    arm.perp() * arm.perp_dot(out).signum()
}

/// The size of a chamfer along an arc: a construction arc over the piece cut
/// away, from the corner point to the chamfer, with its length. The value is
/// filled in by the caller's measure.
pub(super) fn size_along(
    s: &mut Sketch,
    id: ElementId,
    corner: Ref,
    end: Ref,
) -> Option<ConstraintKind> {
    let (center, _) = geom2::circle_of(&s.element(id)?.curve)?;
    let (a, b) = (s.point(&corner)?, s.point(&end)?);
    let short = (a - center).perp_dot(b - center) >= 0.0;
    let ((start, from), (stop, to)) = if short {
        ((a, corner), (b, end))
    } else {
        ((b, end), (a, corner))
    };
    let arc = s.add(SketchEntity::Arc {
        center,
        start,
        end: stop,
    });
    s.set_role(arc, ElementRole::Construction);
    for (a, b) in [(Ref::start(arc), from), (Ref::end(arc), to)] {
        s.constrain(ConstraintKind::Coincident { a, b });
    }
    // Both ends lie on the carrier: the same radius makes them one circle.
    let (a, b) = (Ref::curve(arc), Ref::curve(id));
    s.constrain(ConstraintKind::Equal { a, b });
    let line = Ref::curve(arc);
    Some(ConstraintKind::Length { line, value: 0.0 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    /// A line along +x to the corner at the origin, and a circle of radius 50
    /// that leaves it turned left by 60 degrees.
    fn line_and_arc() -> [SketchEntity; 2] {
        let line = SketchEntity::Line {
            a: DVec2::new(-20.0, 0.0),
            b: DVec2::ZERO,
        };
        let center = DVec2::from_angle(150f64.to_radians()) * 50.0;
        let end = center + DVec2::from_angle(0.6).rotate(-center);
        let start = DVec2::ZERO;
        [line, SketchEntity::Arc { center, start, end }]
    }

    fn tool(mode: usize, locks: &[(&'static str, f64)]) -> Corner {
        let mut tool = Corner::new(true);
        tool.mode = mode;
        tool.locks = locks.to_vec();
        tool.cursor = DVec2::new(-1.0, 3.0);
        tool
    }

    fn only(mode: usize, locks: &[(&'static str, f64)]) -> Plan {
        let [line, arc] = line_and_arc();
        let mut found = chamfers(&tool(mode, locks), &line, &arc);
        assert_eq!(found.len(), 1, "{found:?}");
        found.remove(0)
    }

    #[test]
    fn five_and_five_on_a_line_and_an_arc() {
        let p = only(TWO_LENGTHS, &[(LENGTH1, 5.0), (LENGTH2, 5.0)]);
        assert!(p.t1.distance(DVec2::new(-5.0, 0.0)) < 1e-12);
        assert!(p.t2.distance(DVec2::new(2.279_509, 4.447_810)) < 1e-6);
        assert!((p.t1.distance(p.t2) - 8.530_784).abs() < 1e-6);
    }

    /// Each mode asked for what another has made gives the same chamfer.
    #[test]
    fn the_other_modes_agree() {
        let p = only(TWO_LENGTHS, &[(LENGTH1, 5.0), (LENGTH2, 5.0)]);
        let angle = (p.t2 - p.t1).y.atan2((p.t2 - p.t1).x);
        let by_angle = only(2, &[(LENGTH1, 5.0), (ANGLE, angle)]);
        let by_length = only(HYPOTENUSE, &[(LENGTH, p.t1.distance(p.t2)), (ANGLE, angle)]);
        for q in [by_angle, by_length] {
            assert!(q.t1.distance(p.t1) < 1e-6 && q.t2.distance(p.t2) < 1e-6);
        }
    }

    #[test]
    fn a_chord_of_a_tenth_of_a_round_in_radians() {
        // 5 along a circle of 50: 0.1 rad, a chord of 100 sin(0.05).
        let [_, arc] = line_and_arc();
        let walk = Walk::of(&arc, DVec2::ZERO, 1.0).unwrap();
        assert!((walk.at(5.0).0.length() - 4.997_917).abs() < 1e-6);
        assert!((walk.to(walk.at(5.0).0) - 5.0).abs() < 1e-12);
        assert!((walk.at(TAU * 50.0).0.length()) < 1e-9);
    }

    #[test]
    fn longer_than_the_arc_is_refused() {
        let [line, arc] = line_and_arc();
        let tool = tool(TWO_LENGTHS, &[(LENGTH1, 5.0), (LENGTH2, 31.0)]);
        assert!(chamfers(&tool, &line, &arc).is_empty());
    }
}
