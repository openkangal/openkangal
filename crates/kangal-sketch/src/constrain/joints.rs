// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tangency at a shared end point and between ellipses and other curves.

use super::model::Model;
use crate::sketch::{ConstraintKind, ElementId, Part, Ref, Sketch, SketchEntity};
use kangal_solve::{Affine, Kind};
use std::f64::consts::{FRAC_PI_2, PI};

/// The equations of one constraint, or `None` if its references do not fit
/// its kind (the constraint is then ignored and reported as conflicting).
/// Where the two curves of a tangency meet, if a coincidence joins an end of
/// one to an end of the other: (that end of `a`, that end of `b`). An end
/// of one lying on the other (a point-on-curve coincidence, the joint a line
/// drawn touching a circle has) is a joint too, given as that end twice;
/// not for splines, whose tangency needs end-to-end joints.
pub fn joint(sketch: &Sketch, a: &Ref, b: &Ref) -> Option<(Ref, Ref)> {
    let (ea, eb) = (a.element()?, b.element()?);
    let is_end = |r: &Ref, id: ElementId| {
        r.element() == Some(id) && matches!(r.part, Part::Start | Part::End)
    };
    let ends = sketch.constraints.iter().find_map(|c| match c.kind {
        ConstraintKind::Coincident { a: p, b: q } if is_end(&p, ea) && is_end(&q, eb) => {
            Some((p, q))
        }
        ConstraintKind::Coincident { a: p, b: q } if is_end(&q, ea) && is_end(&p, eb) => {
            Some((q, p))
        }
        _ => None,
    });
    if ends.is_some() {
        return ends;
    }
    let plain = |id: ElementId| {
        sketch.element(id).is_some_and(|e| {
            matches!(
                e.curve,
                SketchEntity::Line { .. }
                    | SketchEntity::Circle { .. }
                    | SketchEntity::Arc { .. }
                    | SketchEntity::Ellipse { .. }
            )
        })
    };
    if a.part != Part::Curve || b.part != Part::Curve || !plain(ea) || !plain(eb) {
        return None;
    }
    let on = |p: &Ref, q: &Ref| {
        (is_end(p, ea) && *q == *b || is_end(p, eb) && *q == *a).then_some((*p, *p))
    };
    sketch.constraints.iter().find_map(|c| match c.kind {
        ConstraintKind::Coincident { a: p, b: q } => on(&p, &q).or_else(|| on(&q, &p)),
        _ => None,
    })
}

/// Tangency at a joint (`joint`), where the curves share a point that lies on
/// both: the radius to that point is perpendicular to the line, or the two
/// centres and the point are in line. The general equations (centre
/// distances) would be met only to second order there (a line through a
/// point of a circle is at distance r cos θ from its centre), which makes
/// Newton slow and the diagnosis wrong.
pub(super) fn tangent_at_joint(
    m: &Model,
    a: &Ref,
    b: &Ref,
    side: i8,
    at: (Ref, Ref),
) -> Option<Vec<Kind>> {
    let (pa, pb) = (m.point(&at.0)?, m.point(&at.1)?);
    // An ellipse: the other curve's direction at the joint against the
    // ellipse's tangent there (`ellipse_tangent` gives the sides).
    let ellipse_side = match (m.ellipse(a), m.ellipse(b)) {
        (Some(e), None) => Some((e, pa, b, pb)),
        (None, Some(e)) => Some((e, pb, a, pa)),
        _ => None,
    };
    if let Some((e, p, other, q)) = ellipse_side {
        let (from, to, angle) = if let Some((s, t)) = m.line(other) {
            (s, t, if side < 0 { PI } else { 0.0 })
        } else {
            let (c, _) = m.circle(other)?;
            (c, q, if side == 1 { FRAC_PI_2 } else { -FRAC_PI_2 })
        };
        return Some(vec![Kind::EllipseAngle {
            p,
            e,
            a: from,
            b: to,
            angle,
        }]);
    }
    let angle = |a1, b1, a2, b2, angle| {
        Some(vec![Kind::Angle {
            a1,
            b1,
            a2,
            b2,
            angle,
        }])
    };
    // Centre on the left of the line (+1): the radius vector points to its
    // right, a quarter turn clockwise from the line's direction.
    let quarter = if side < 0 { -FRAC_PI_2 } else { FRAC_PI_2 };
    match ((m.line(a), m.circle(a)), (m.line(b), m.circle(b))) {
        ((Some((s, e)), _), (_, Some((c, _)))) => angle(c, pb, s, e, quarter),
        ((_, Some((c, _))), (Some((s, e)), _)) => angle(c, pa, s, e, quarter),
        ((_, Some((c1, _))), (_, Some((c2, _)))) => {
            // Outside each other: the radii to the joint point opposite ways.
            angle(c1, pa, c2, pb, if side == 1 { PI } else { 0.0 })
        }
        _ => None,
    }
}

/// A tangency with an ellipse away from any joint. A line: the centre's
/// distance from the line is the ellipse's support distance (`side` +1:
/// the ellipse on the line's left). A circle or an arc: an auxiliary
/// contact point on both curves where the circle's radius is normal to the
/// ellipse (`side` 1: outside each other, else one inside the other).
/// Two ellipses are not supported (`None`: the constraint is reported).
pub(super) fn ellipse_tangent(m: &mut Model, a: &Ref, b: &Ref, side: i8) -> Option<Vec<Kind>> {
    let (e, other) = match (m.ellipse(a), m.ellipse(b)) {
        (Some(e), None) => (e, b),
        (None, Some(e)) => (e, a),
        _ => return None,
    };
    if let Some((s, t)) = m.line(other) {
        return Some(vec![Kind::LineEllipse {
            a: s,
            b: t,
            e,
            side: if side < 0 { -1.0 } else { 1.0 },
        }]);
    }
    let (c, r) = m.circle(other)?;
    // The contact starts at the point of the ellipse nearest the circle's
    // centre.
    let frame = kangal_kernel::profile::EllipseFrame::new(
        m.at(e.center),
        m.at(e.major) - m.at(e.center),
        m.sys.value(e.minor),
    )?;
    let start = frame.nearest(m.at(c));
    let t = (m.sys.param(start.x), m.sys.param(start.y));
    Some(vec![
        Kind::PointEllipse { p: t, e },
        Kind::Distance {
            p: t,
            q: c,
            d: Affine::param(r),
        },
        Kind::EllipseAngle {
            p: t,
            e,
            a: c,
            b: t,
            angle: if side == 1 { FRAC_PI_2 } else { -FRAC_PI_2 },
        },
    ])
}
