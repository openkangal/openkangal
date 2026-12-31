// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is left of a flat region when others are cut out of it, with its
//! lines, arcs and splines kept exact (docs/design/sheetmetal-core.md,
//! "Openings in the flat pattern").
//!
//! A cut that lies inside the material and touches nothing is a hole as it
//! is. Any other one (a notch at the edge, two cuts that run into each other)
//! is worked out by the booleans, on plates of thickness 1, and the outline is
//! read back from the top of what is left.

use super::cutout::subtract_cuts;
use super::flat::segment_distance;
use super::{Cut, SheetError};
use crate::boolean::{unite, BooleanResult};
use crate::brep::{Face, Solid};
use crate::curve::Curve;
use crate::geom::Plane;
use crate::prism::prism;
use crate::profile::{area, circle_points, contains, Loop, LoopKind, Region, Seg};
use crate::tol::LINEAR;
use glam::DVec2;
use std::sync::Arc;

/// `region` without `cuts`, all in the same plane coordinates: one region for
/// each piece that is left, the largest first; none when nothing is.
pub(super) fn difference(region: &Region, cuts: &[Region]) -> Result<Vec<Region>, SheetError> {
    if let Some(whole) = with_holes(region, cuts) {
        return Ok(vec![whole]);
    }
    let plate = prism(&Plane::XY, std::slice::from_ref(region), 0.0, 1.0).0;
    let tools: Vec<Cut> = cuts
        .iter()
        .map(|c| Cut {
            tag: 0,
            region: c.clone(),
        })
        .collect();
    let left = match subtract_cuts(plate, &Plane::XY, tools.iter(), 0.0, 1.0) {
        Ok(left) => left,
        Err(SheetError::Refused(_)) => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    tops(&left)
}

/// The union of two regions in the same plane coordinates: one region for each
/// piece, the largest first.
pub(super) fn union(a: &Region, b: &Region) -> Result<Vec<Region>, SheetError> {
    let plate = |r: &Region| prism(&Plane::XY, std::slice::from_ref(r), 0.0, 1.0).0;
    match unite(&plate(a), &plate(b)).map_err(SheetError::Boolean)? {
        BooleanResult::Solid { solid, .. } => tops(&solid),
        BooleanResult::Empty => Ok(Vec::new()),
    }
}

/// The outlines of the upper faces of plates of thickness 1, the largest first.
fn tops(left: &Solid) -> Result<Vec<Region>, SheetError> {
    let mut out = Vec::new();
    for face in &left.faces {
        let top = face
            .plane()
            .is_some_and(|p| p.normal().z > 0.5 && (p.origin.z - 1.0).abs() < LINEAR);
        if top {
            out.push(outline_of(left, face)?);
        }
    }
    out.sort_by(|a, b| b.outer.exact_area().total_cmp(&a.outer.exact_area()));
    Ok(out)
}

/// The cuts as holes; `None` when one of them touches the outline, a hole or
/// another cut, lies outside, or leaves an island.
fn with_holes(region: &Region, cuts: &[Region]) -> Option<Region> {
    let outer = region.outer.outline();
    let mut rings: Vec<Vec<DVec2>> = region.holes.iter().map(Loop::outline).collect();
    let mut holes = region.holes.clone();
    for cut in cuts {
        let own = cut.outer.outline();
        let first = *own.first()?;
        let inside = contains(&outer, first) && rings.iter().all(|r| !contains(r, first));
        let around = rings.iter().any(|r| contains(&own, r[0]));
        let clear = !touch(&own, &outer) && rings.iter().all(|r| !touch(&own, r));
        if !(cut.holes.is_empty() && inside && !around && clear) {
            return None;
        }
        holes.push(match area(&own) > 0.0 {
            true => cut.outer.reversed(),
            false => cut.outer.clone(),
        });
        rings.push(own);
    }
    Some(Region {
        outer: region.outer.clone(),
        holes,
    })
}

/// Do two closed outlines come so near that they may meet? An outline cuts
/// the corners of its arcs, so near counts more than a tolerance.
fn touch(a: &[DVec2], b: &[DVec2]) -> bool {
    let size = |r: &[DVec2]| {
        let (lo, hi) = r
            .iter()
            .fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(lo, hi), p| {
                (lo.min(*p), hi.max(*p))
            });
        (lo, hi)
    };
    let ((la, ha), (lb, hb)) = (size(a), size(b));
    let near = 2e-3 * (ha - la).max_element().min((hb - lb).max_element()) + LINEAR;
    if (la - hb).max(lb - ha).max_element() > near {
        return false;
    }
    let sides = |r: &[DVec2]| -> Vec<[DVec2; 2]> {
        let next = r.iter().cycle().skip(1);
        r.iter().zip(next).map(|(p, q)| [*p, *q]).collect()
    };
    let of_b = sides(b);
    sides(a).iter().any(|[p, q]| {
        of_b.iter()
            .any(|[c, d]| segment_distance(*p, *q, *c, *d) <= near)
    })
}

/// The outline of a face that lies parallel to the xy plane, seen from +z.
fn outline_of(solid: &Solid, face: &Face) -> Result<Region, SheetError> {
    let mut loops = Vec::new();
    for l in &face.loops {
        let mut ring: Vec<(DVec2, Seg)> = Vec::new();
        let mut round = None;
        for ce in l {
            let e = &solid.edges[ce.edge];
            let ends = [e.eval(e.t0), e.eval(e.t1)].map(|p| p.truncate());
            let from = ends[usize::from(ce.reversed)];
            let seg = match &e.curve {
                Curve::Line(_) => Seg::Line,
                Curve::Circle(c) => {
                    let center = c.center.truncate();
                    if e.is_closed() {
                        round = Some((center, c.radius));
                    }
                    Seg::Arc {
                        center,
                        radius: c.radius,
                        ccw: (c.normal().z > 0.0) != ce.reversed,
                    }
                }
                Curve::Spline(s) => {
                    let own = s.curve.map_points(|p| s.lift(p).truncate());
                    let own = own.segment(e.t0, e.t1).map_err(|_| UNREADABLE)?;
                    Seg::Spline {
                        curve: Arc::new(own),
                        reversed: ce.reversed,
                    }
                }
                _ => return Err(UNREADABLE),
            };
            ring.push((from, seg));
        }
        loops.push(match round {
            Some((center, radius)) => Loop {
                points: circle_points(center, radius),
                kind: LoopKind::Circle { center, radius },
                src: vec![0],
                segs: Vec::new(),
            },
            None => Loop {
                src: (0..ring.len()).collect(),
                points: ring.iter().map(|r| r.0).collect(),
                kind: LoopKind::Chain,
                segs: ring.into_iter().map(|r| r.1).collect(),
            },
        });
    }
    let mut loops = loops.into_iter();
    let outer = loops.next().ok_or(UNREADABLE)?;
    Ok(Region {
        outer,
        holes: loops.collect(),
    })
}

const UNREADABLE: SheetError = SheetError::Refused("the outline of the cut sheet cannot be read");
