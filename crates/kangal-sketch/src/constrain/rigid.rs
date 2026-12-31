// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fix Together: a rigid set of elements (docs/design/sketch-fix-together.md).

use super::equations::linear;
use super::model::Model;
use crate::sketch::{ConstraintKind, ElementId, Part, Ref};
use glam::DVec2;
use kangal_solve::{Affine, Kind, ParamId, Point};

/// What a rigid set holds of one element, read from the unknowns it had
/// when the set was made: points that move with the set (unknown, old
/// place), points that only stay on the ray from a centre through their
/// moved old place (an arc's or elliptic arc's ends beyond the first),
/// lines that pass through two moved old points (an infinite line), and
/// sizes that keep their value (a radius, a minor semi-axis).
#[derive(Default)]
struct RigidParts {
    points: Vec<(Point, DVec2)>,
    rays: Vec<(Point, Point, DVec2)>,
    through: Vec<((Point, Point), DVec2)>,
    sizes: Vec<(ParamId, f64)>,
}

fn rigid_parts(m: &Model, r: &Ref, old: &[f64], parts: &mut RigidParts) -> Option<()> {
    let id = r.element()?;
    let u = m.unknowns(id)?;
    if u.len() != old.len() || r.part != Part::Curve {
        return None;
    }
    let pt = |i: usize| ((u[i], u[i + 1]), DVec2::new(old[i], old[i + 1]));
    if m.infinite.contains(&id) {
        let line = ((u[0], u[1]), (u[2], u[3]));
        parts.through.push((line, DVec2::new(old[0], old[1])));
        parts.through.push((line, DVec2::new(old[2], old[3])));
    } else if m.spline(id).is_some() {
        parts.points.extend((0..u.len()).step_by(2).map(pt));
    } else if let Some(arc) = m.ellipse_kind(id) {
        parts.points.extend([pt(0), pt(2)]);
        parts.sizes.push((u[4], old[4]));
        if arc {
            for i in [5, 7] {
                let (p, at) = pt(i);
                parts.rays.push((p, (u[0], u[1]), at));
            }
        }
    } else {
        match u.len() {
            2 | 4 => parts.points.extend((0..u.len()).step_by(2).map(pt)),
            3 => {
                parts.points.push(pt(0));
                parts.sizes.push((u[2], old[2]));
            }
            // An arc: its centre and start move with the set (its own
            // equations then give the radius), its end stays on its ray.
            7 => {
                parts.points.extend([pt(0), pt(3)]);
                let (p, at) = pt(5);
                parts.rays.push((p, (u[0], u[1]), at));
            }
            _ => return None,
        }
    }
    Some(())
}

/// The equations of a rigid set (`ConstraintKind::FixTogether`). The set's
/// frame is two auxiliary points `A`, `D` a fixed distance `L` apart: an old
/// point `q` sits at `x, y` in the frame it had when the set was made (`A`
/// at its first point, `D` along +H), and now lies at `A + x/L (D - A) +
/// y/L perp(D - A)`, which is linear in the unknowns. So the set keeps three
/// freedoms (two moves and a turn) and every equation is plain.
pub(super) fn rigid_equations(
    m: &mut Model,
    elements: &[Ref],
    values: &[Vec<f64>],
) -> Option<Vec<Kind>> {
    if elements.len() != values.len() || elements.is_empty() {
        return None;
    }
    let mut parts = RigidParts::default();
    for (r, old) in elements.iter().zip(values) {
        rigid_parts(m, r, old, &mut parts)?;
    }
    let olds: Vec<DVec2> = parts
        .points
        .iter()
        .map(|p| p.1)
        .chain(parts.rays.iter().map(|r| r.2))
        .chain(parts.through.iter().map(|t| t.1))
        .collect();
    let a0 = *olds.first()?;
    let span = olds.iter().map(|q| q.distance(a0)).fold(0.0, f64::max);
    let l = span.max(1.0);
    // Where the frame is now: its first point where that point went, turned
    // as the farthest point turned.
    let now = |p: Point| m.at(p);
    let first_now = parts.points.first().map(|p| now(p.0)).unwrap_or(a0);
    let turn = parts
        .points
        .iter()
        .max_by(|p, q| p.1.distance(a0).total_cmp(&q.1.distance(a0)))
        .filter(|p| p.1.distance(a0) > 1.0e-9)
        .map(|p| (now(p.0) - first_now).to_angle() - (p.1 - a0).to_angle())
        .unwrap_or(0.0);
    let (ax, ay) = (m.sys.param(first_now.x), m.sys.param(first_now.y));
    let d_now = first_now + DVec2::from_angle(turn) * l;
    let (dx, dy) = (m.sys.param(d_now.x), m.sys.param(d_now.y));
    let mut out = vec![Kind::Distance {
        p: (ax, ay),
        q: (dx, dy),
        d: Affine::value(l),
    }];
    // `p = T(q)` as two linear equations.
    let place = |p: Point, q: DVec2| {
        let (x, y) = ((q.x - a0.x) / l, (q.y - a0.y) / l);
        [
            linear(
                vec![(p.0, 1.0), (ax, x - 1.0), (dx, -x), (ay, -y), (dy, y)],
                0.0,
            ),
            linear(
                vec![(p.1, 1.0), (ay, x - 1.0), (dy, -x), (dx, -y), (ax, y)],
                0.0,
            ),
        ]
    };
    let moved = |m: &mut Model, q: DVec2| -> Point {
        let (x, y) = ((q.x - a0.x) / l, (q.y - a0.y) / l);
        let rot = DVec2::from_angle(turn);
        let guess = first_now + rot.rotate(DVec2::new(x, y)) * l;
        (m.sys.param(guess.x), m.sys.param(guess.y))
    };
    for (p, q) in &parts.points {
        out.extend(place(*p, *q));
    }
    for (p, centre, q) in &parts.rays {
        let aux = moved(m, *q);
        out.extend(place(aux, *q));
        out.push(Kind::PointLine {
            p: *p,
            a: *centre,
            b: aux,
            d: Affine::value(0.0),
        });
    }
    for ((a, b), q) in &parts.through {
        let aux = moved(m, *q);
        out.extend(place(aux, *q));
        out.push(Kind::PointLine {
            p: aux,
            a: *a,
            b: *b,
            d: Affine::value(0.0),
        });
    }
    for (u, v) in &parts.sizes {
        out.push(linear(vec![(*u, 1.0)], -v));
    }
    Some(out)
}

/// Is `kind` a constraint a rigid set over `set` already holds: one between
/// elements of the set that says nothing about where the set lies or how
/// it is turned (a coincidence, a tangency, a dimension between them)?
/// The solve leaves such constraints out, so they never show as redundant
/// with the set; a dimension whose value no longer matches is reported.
pub(super) fn held_by_set(kind: &ConstraintKind, set: &[ElementId]) -> bool {
    use ConstraintKind::*;
    let inside = kind
        .refs()
        .iter()
        .all(|r| r.element().is_some_and(|id| set.contains(&id)));
    inside
        && !matches!(
            kind,
            Horizontal { .. }
                | Vertical { .. }
                | Fix { .. }
                | DirectedDistance { .. }
                | FixTogether { .. }
        )
}
