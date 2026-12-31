// SPDX-License-Identifier: AGPL-3.0-or-later
//! The equations of an offset profile and its corners.

use super::equations::{equal, linear};
use super::free_curve;
use super::model::Model;
use crate::sketch::{OffsetJoint, OffsetLink, Part, Ref};
use kangal_solve::{Affine, Along, Kind, ParamId, Point};

/// The equations of an offset (`ConstraintKind::Offset`), chosen so that
/// each unknown of the copies is set exactly once and every equation meets
/// the others at an angle (none is met only to second order):
///
/// - a line copy: each end on the carrier at `value` from its source (a
///   point-line distance); an end that is placed fully (a free end, or the
///   one before a smooth joint) is also square to its source's end;
/// - an arc or circle copy: concentric with its source, its radius the
///   source's plus or minus `value`; an arc end placed fully lies on the
///   ray from the centre through its source's end;
/// - at a smooth joint the copy before places the shared point and the copy
///   after takes it through the joint's coincidence (an arc then gets its
///   radius from that point, not from the value: the two would repeat each
///   other); at a corner each copy keeps the point on its own carrier and
///   the coincidence makes it their crossing.
pub(super) fn offset_equations(
    m: &mut Model,
    links: &[OffsetLink],
    value: f64,
) -> Option<Vec<Kind>> {
    let n = links.len();
    let closed = links.last().is_some_and(|l| l.next != OffsetJoint::Open);
    let mut out = Vec::new();
    for (k, link) in links.iter().enumerate() {
        let before = if k > 0 {
            links[k - 1].next
        } else if closed {
            links[n - 1].next
        } else {
            OffsetJoint::Open
        };
        // The copy's ends as travelled: (its own part, joint there, is it the
        // end the chain arrives at).
        let (first, last) = if link.reversed {
            (Part::End, Part::Start)
        } else {
            (Part::Start, Part::End)
        };
        let ends = [(first, before, false), (last, link.next, true)];
        // Whether the copy places the point at this end itself, fully.
        let full = |joint: OffsetJoint, arriving: bool| match joint {
            OffsetJoint::Open => true,
            OffsetJoint::Smooth => arriving,
            OffsetJoint::Corner => false,
        };
        let d = link.side as f64 * value;
        // A spline copy of a spline or ellipse.
        if link.copy.element().and_then(|id| m.spline(id)).is_some() {
            free_curve::offset_equations(m, link, d, before, &mut out)?;
            continue;
        }
        let at = |r: &Ref, part: Part| m.point(&Ref { geom: r.geom, part });
        if let (Some((s0, e0)), Some(_)) = (m.line(&link.source), m.line(&link.copy)) {
            for (part, joint, arriving) in ends {
                // Taken from the copy before, through the coincidence.
                if joint == OffsetJoint::Smooth && !arriving {
                    continue;
                }
                let p = at(&link.copy, part)?;
                out.push(Kind::PointLine {
                    p,
                    a: s0,
                    b: e0,
                    d: Affine::value(d),
                });
                if full(joint, arriving) {
                    out.push(Kind::DirectedDistance {
                        p,
                        q: at(&link.source, part)?,
                        along: Along::Line { a: s0, b: e0 },
                        d: Affine::value(0.0),
                    });
                }
            }
        } else {
            let (c0, r0) = m.circle(&link.source)?;
            let (c, r) = m.circle(&link.copy)?;
            out.push(equal(c.0, c0.0));
            out.push(equal(c.1, c0.1));
            let arc = m.unknowns(link.copy.element()?)?.len() == 7;
            let taken = arc && before == OffsetJoint::Smooth;
            if !taken {
                out.push(linear(vec![(r, 1.0), (r0, -1.0)], -d));
            }
            if arc {
                for (part, joint, arriving) in ends {
                    if full(joint, arriving) {
                        out.push(Kind::PointLine {
                            p: at(&link.copy, part)?,
                            a: c0,
                            b: at(&link.source, part)?,
                            d: Affine::value(0.0),
                        });
                    }
                }
            }
        }
    }
    Some(out)
}

/// An auxiliary unknown at the middle of `p q` along one axis.
pub(super) fn p_mid(m: &mut Model, p: Point, q: Point, axis: usize) -> ParamId {
    let (a, b) = if axis == 0 { (p.0, q.0) } else { (p.1, q.1) };
    let v = (m.sys.value(a) + m.sys.value(b)) / 2.0;
    m.sys.param(v)
}
