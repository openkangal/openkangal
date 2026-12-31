// SPDX-License-Identifier: AGPL-3.0-or-later
//! The offset of a chain of lines, arcs, splines and elliptic arcs, corner by
//! corner.

use super::rails::{rail_crossings, Rail};
use super::{carrier_intersections, travel_dir, travel_ends, EPS};
use crate::curve_offset::FreeCurve;
use glam::DVec2;
use kangal_kernel::profile::{arc_sweep, Curve2};
use std::f64::consts::TAU;

/// Why the offset of a chain cannot be built (the index of the element in the
/// chain, or of the corner after it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChainError {
    /// An arc's radius would shrink to nothing.
    Collapsed(usize),
    /// The offsets of two neighbours do not meet.
    NoCorner(usize),
    /// Trimming or extending to the corners turns an element round: it would
    /// have to vanish.
    Vanishes(usize),
    /// The offset of a spline or ellipse cannot be made (its text key).
    Free(&'static str),
}

/// The point of the circle (`center`, `radius`) in the direction of `p`.
fn on_circle(center: DVec2, p: DVec2, radius: f64) -> Option<DVec2> {
    Some(center + (p - center).try_normalize()? * radius)
}

/// The curves of a chain (`links`: curve and whether it is travelled
/// backwards, each starting where the one before ends) offset by `d` to the
/// left of the direction of travel (negative: to the right). Every curve keeps
/// its own orientation; its ends are moved to the corners with its neighbours:
/// trimmed where the offsets cross, extended where they do not (an outer
/// corner stays sharp), carried straight across where the chain is tangent.
/// An open chain's free ends are cut square. The result has one curve per link.
pub fn offset_chain(
    links: &[(Curve2, bool)],
    closed: bool,
    d: f64,
) -> Result<Vec<Curve2>, ChainError> {
    offset_chain_rounded(links, closed, d, false).map(|made| made.0)
}

/// [`offset_chain`], where outer corners may be rounded: with `round` the
/// curves beside such a corner end square to their originals, for an arc of
/// radius `d` around the corner to join them. The second list has one entry
/// per link: the corner after it that is to be rounded.
pub fn offset_chain_rounded(
    links: &[(Curve2, bool)],
    closed: bool,
    d: f64,
    round: bool,
) -> Result<(Vec<Curve2>, Vec<Option<DVec2>>), ChainError> {
    let n = links.len();
    let mut rounded = vec![None; n];
    // The carrier of each offset curve.
    let mut carriers = Vec::with_capacity(n);
    for (i, (curve, rev)) in links.iter().enumerate() {
        let (ts, te) = travel_ends(curve, *rev).ok_or(ChainError::Collapsed(i))?;
        carriers.push(Rail::Plain(match *curve {
            Curve2::Line { .. } => {
                let shift = (te - ts)
                    .try_normalize()
                    .ok_or(ChainError::Collapsed(i))?
                    .perp()
                    * d;
                Curve2::Line {
                    a: ts + shift,
                    b: te + shift,
                }
            }
            Curve2::Arc { center, start, .. } => {
                // Counter-clockwise travel has the centre on its left.
                let r0 = start.distance(center);
                let radius = if *rev { r0 + d } else { r0 - d };
                if radius <= EPS {
                    return Err(ChainError::Collapsed(i));
                }
                Curve2::Circle { center, radius }
            }
            Curve2::Spline { .. } | Curve2::Ellipse { .. } => {
                let source = FreeCurve::of(curve).ok_or(ChainError::Collapsed(i))?;
                carriers.push(Rail::Free {
                    source,
                    d: if *rev { -d } else { d },
                });
                continue;
            }
            _ => return Err(ChainError::Collapsed(i)),
        }));
    }
    // Where the offset of link `i` starts and ends as travelled: square to
    // the element first, then moved to the corners.
    let mut starts: Vec<DVec2> = Vec::with_capacity(n);
    let mut stops: Vec<DVec2> = Vec::with_capacity(n);
    for (i, (curve, rev)) in links.iter().enumerate() {
        let (ts, te) = travel_ends(curve, *rev).ok_or(ChainError::Collapsed(i))?;
        let square = |p: DVec2, at_end: bool| {
            travel_dir(curve, *rev, at_end)
                .map(|dir| p + dir.perp() * d)
                .ok_or(ChainError::Collapsed(i))
        };
        starts.push(square(ts, false)?);
        stops.push(square(te, true)?);
    }
    for k in 0..n {
        let j = (k + 1) % n;
        if j == 0 && !closed {
            break;
        }
        let (_, joint) = travel_ends(&links[k].0, links[k].1).ok_or(ChainError::NoCorner(k))?;
        let (Some(arrive), Some(leave)) = (
            travel_dir(&links[k].0, links[k].1, true),
            travel_dir(&links[j].0, links[j].1, false),
        ) else {
            return Err(ChainError::NoCorner(k));
        };
        // The chain turns away from the offset side: an outer corner.
        let outer = arrive.perp_dot(leave) * d < 0.0;
        if round && outer && (arrive - leave).length() >= 1.0e-6 {
            rounded[k] = Some(joint);
            continue;
        }
        let corner = if (arrive - leave).length() < 1.0e-6 {
            // Smooth: the joint moves straight out along the normal.
            joint + arrive.perp() * d
        } else {
            let (na, nb) = (arrive.perp(), leave.perp());
            // Where a sharp corner would be, to pick the right one of two.
            let miter = 1.0 + na.dot(nb);
            let expected = if miter > 1.0e-6 {
                joint + (na + nb) * d / miter
            } else {
                joint
            };
            let found = match (&carriers[k], &carriers[j]) {
                (Rail::Plain(a), Rail::Plain(b)) => carrier_intersections(a, b),
                (a, b) => rail_crossings(a, b, expected, 8.0 * d.abs() + 10.0),
            };
            found
                .into_iter()
                .min_by(|p, q| p.distance(expected).total_cmp(&q.distance(expected)))
                .ok_or(ChainError::NoCorner(k))?
        };
        stops[k] = corner;
        starts[j] = corner;
    }
    let mut out = Vec::with_capacity(n);
    for (i, (curve, rev)) in links.iter().enumerate() {
        let (s, e) = (starts[i], stops[i]);
        let (a, b) = if *rev { (e, s) } else { (s, e) };
        out.push(match *curve {
            Curve2::Line { a: oa, b: ob } => {
                // Same direction as before, and something left of it.
                if (b - a).dot(ob - oa) <= EPS * (ob - oa).length() {
                    return Err(ChainError::Vanishes(i));
                }
                Curve2::Line { a, b }
            }
            Curve2::Spline { .. } | Curve2::Ellipse { .. } => {
                let Rail::Free { source, d } = &carriers[i] else {
                    return Err(ChainError::Collapsed(i));
                };
                let (t0, t1) = (source.project(a), source.project(b));
                if t1 - t0 <= 1.0e-9 {
                    return Err(ChainError::Vanishes(i));
                }
                let mut made = source.offset(*d, t0, t1).map_err(ChainError::Free)?;
                // The corners are shared exactly with the neighbours.
                if let Curve2::Spline { points, .. } = &mut made {
                    if let Some(p) = points.first_mut() {
                        *p = a;
                    }
                    if let Some(p) = points.last_mut() {
                        *p = b;
                    }
                }
                made
            }
            Curve2::Arc { center, start, end } => {
                let Rail::Plain(Curve2::Circle { radius, .. }) = carriers[i] else {
                    return Err(ChainError::Collapsed(i));
                };
                let (Some(ns), Some(ne)) =
                    (on_circle(center, a, radius), on_circle(center, b, radius))
                else {
                    return Err(ChainError::Vanishes(i));
                };
                // The sweep the arc ends up with must still be positive.
                let turn = |from: DVec2, to: DVec2| {
                    let (u, v) = (from - center, to - center);
                    u.perp_dot(v).atan2(u.dot(v))
                };
                let sweep = arc_sweep(center, start, end) + turn(end, ne) - turn(start, ns);
                if sweep <= 1.0e-9 || sweep >= TAU - 1.0e-9 {
                    return Err(ChainError::Vanishes(i));
                }
                Curve2::Arc {
                    center,
                    start: ns,
                    end: ne,
                }
            }
            _ => return Err(ChainError::Collapsed(i)),
        });
    }
    Ok((out, rounded))
}
