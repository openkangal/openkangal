// SPDX-License-Identifier: AGPL-3.0-or-later
//! The plates of a frame (docs/design/frame.md, "Plates"): on an end, inside it,
//! a foot with holes, a gusset in a corner.

use super::corner;
use super::lines::{named, Layout};
use super::{Frame, Plate, PlateKind};
use crate::body::{Body, Failure};
use crate::doc::FeatureId;
use crate::naming::{FaceName, Role};
use crate::sketch::ElementId;
use glam::{DVec2, DVec3};
use kangal_kernel::brep::Solid;
use kangal_kernel::geom::Plane;
use kangal_kernel::prism::{checked, FaceTag};
use kangal_kernel::profile::{find_loops, regions, Curve2, Loop, LoopKind, Region, Seg};
use kangal_sketch::geom2::offset_chain;

/// Faces of a prism named after `me`: its sides by `side`.
pub(super) fn named_faces(
    solid: Solid,
    tags: &[FaceTag],
    me: FeatureId,
    side: impl Fn(usize) -> ElementId,
) -> Body {
    let name = |tag: &FaceTag| match tag {
        FaceTag::StartCap { .. } => FaceName::new(me, Role::StartCap, ElementId(0), 0),
        FaceTag::EndCap { .. } => FaceName::new(me, Role::EndCap, ElementId(0), 0),
        FaceTag::Side { curve } => FaceName::new(me, Role::Side, side(*curve), 0),
    };
    let mut faces: Vec<FaceName> = tags.iter().map(name).collect();
    crate::body::number_pieces(&solid, &mut faces);
    Body::new(solid, faces)
}

/// The area inside `outline`, grown by `by` (smaller when negative).
pub(super) fn grown(outline: &Loop, by: f64) -> Result<Region, Failure> {
    const FAILED: &str = "err_frame_outline";
    if let LoopKind::Circle { center, radius } = outline.kind {
        let radius = radius + by;
        if radius <= 1e-6 {
            return Err(FAILED.into());
        }
        let curve = Curve2::Circle { center, radius };
        return regions(&find_loops(&[curve], 1e-6))
            .pop()
            .ok_or_else(|| FAILED.into());
    }
    let n = outline.points.len();
    let link = |i: usize| -> Result<(Curve2, bool), Failure> {
        let [a, b] = [outline.points[i], outline.points[(i + 1) % n]];
        match &outline.segs[i] {
            Seg::Line => Ok((Curve2::Line { a, b }, false)),
            Seg::Arc { center, ccw, .. } => {
                let [start, end] = if *ccw { [a, b] } else { [b, a] };
                let center = *center;
                let arc = Curve2::Arc { center, start, end };
                Ok((arc, !ccw))
            }
            Seg::Spline { .. } => Err(FAILED.into()),
        }
    };
    let links = (0..n).map(link).collect::<Result<Vec<_>, _>>()?;
    // The outside lies to the right of an outer outline.
    let way = kangal_kernel::profile::area(&outline.outline()).signum();
    let curves = match by == 0.0 {
        true => links.into_iter().map(|l| l.0).collect(),
        false => offset_chain(&links, true, -by * way).map_err(|_| Failure::from(FAILED))?,
    };
    let mut all = regions(&find_loops(&curves, 1e-6));
    match all.len() {
        1 => all.pop().ok_or_else(|| FAILED.into()),
        _ => Err(FAILED.into()),
    }
}

fn prism(
    plane: &Plane,
    region: Region,
    [h0, h1]: [f64; 2],
    me: FeatureId,
) -> Result<Body, Failure> {
    let made = checked(plane, &[region], h0, h1, plane.normal());
    let (solid, tags) = made.map_err(|_| Failure::from("err_frame_plate_size"))?;
    let side = |curve: usize| ElementId(u32::try_from(curve + 1).unwrap_or(u32::MAX));
    Ok(named_faces(solid, &tags, me, side))
}

fn rectangle(low: DVec2, high: DVec2) -> Vec<Curve2> {
    let p = [
        low,
        DVec2::new(high.x, low.y),
        high,
        DVec2::new(low.x, high.y),
    ];
    let side = |k: usize| Curve2::Line {
        a: p[k],
        b: p[(k + 1) % 4],
    };
    (0..4).map(side).collect()
}

/// The solid of one plate.
pub(super) fn body(
    data: &Frame,
    layout: &Layout,
    plate: &Plate,
    me: FeatureId,
) -> Result<Body, Failure> {
    let thick = plate.thickness;
    if !(thick.is_finite() && thick > 0.0) {
        return Err("err_frame_plate_size".into());
    }
    let at = layout.find(&plate.bar).ok_or("err_frame_plate_bar")?;
    let bar = &layout.bars[at];
    let end = usize::from(plate.end);
    let node = bar.nodes[end];
    let words = |key: &'static str| Failure {
        key,
        detail: named(&[bar]),
    };
    // The frame of the end: the plane of the section there, its normal outward or
    // along the bar; heights count along the bar.
    let origin = bar.ends[end] - bar.u * bar.cut.origin.x - bar.v * bar.cut.origin.y;
    let plane = Plane {
        origin,
        x: bar.u,
        y: bar.v,
    };
    let inward = |a: f64, b: f64| match end {
        0 => [a, b],
        _ => [-b, -a],
    };
    let free = layout.ending(node).len() == 1 && layout.passing[node].is_empty();
    match &plate.kind {
        PlateKind::Gusset { other, legs, clear } => {
            gusset(layout, (at, end), other, *legs, *clear, thick, me)
        }
        _ if !free => Err(words("err_frame_plate_end")),
        kind => {
            let outside = |p: &&Plate| {
                let on = matches!(p.kind, PlateKind::Cap | PlateKind::Foot { .. });
                on && bar.is(&p.bar) && p.end == plate.end
            };
            if data.plates.iter().filter(outside).count() > 1 {
                return Err(words("err_frame_plate_two"));
            }
            let region = match *kind {
                PlateKind::Inside { room } => {
                    let [hole] = &bar.cut.region.holes[..] else {
                        return Err(words("err_frame_plate_open"));
                    };
                    if !(room.is_finite() && room >= 0.0) {
                        return Err("err_frame_plate_size".into());
                    }
                    grown(hole, -room)?
                }
                PlateKind::Foot { border, hole, edge } => {
                    let by = DVec2::splat(border);
                    let (low, high) = (bar.cut.low - by, bar.cut.high + by);
                    let mut curves = rectangle(low, high);
                    if hole > 0.0 {
                        let in_ = DVec2::splat(edge);
                        let size = high - low;
                        let fits = edge > 0.5 * hole && 2.0 * edge + hole < size.min_element();
                        if !fits {
                            return Err(words("err_frame_plate_holes"));
                        }
                        let (a, b) = (low + in_, high - in_);
                        for center in [a, DVec2::new(b.x, a.y), b, DVec2::new(a.x, b.y)] {
                            let radius = 0.5 * hole;
                            curves.push(Curve2::Circle { center, radius });
                        }
                    }
                    let all = regions(&find_loops(&curves, 1e-6)).into_iter();
                    let whole =
                        all.max_by(|a, b| a.outer.exact_area().total_cmp(&b.outer.exact_area()));
                    whole.ok_or("err_frame_plate_size")?
                }
                _ => grown(&bar.cut.region.outer, 0.0)?,
            };
            prism(&plane, region, inward(0.0, thick), me)
        }
    }
}

fn gusset(
    layout: &Layout,
    (at, end): (usize, usize),
    other: &[u32],
    legs: [f64; 2],
    clear: f64,
    thick: f64,
    me: FeatureId,
) -> Result<Body, Failure> {
    let bar = &layout.bars[at];
    let node = bar.nodes[end];
    let to = layout.find(other).ok_or("err_frame_plate_bar")?;
    let second = &layout.bars[to];
    let words = |key: &'static str| Failure {
        key,
        detail: named(&[bar, second]),
    };
    let t1 = bar.away(end);
    // Of a bar that passes, the second leg goes to either side.
    let passes = layout.passing[node].contains(&to);
    let ends_here = layout
        .ending(node)
        .into_iter()
        .find(|h| h.0 == to && h.0 != at);
    let t2 = match ends_here {
        Some((_, e)) if legs[1] > 0.0 => second.away(e),
        None if passes => second.along() * legs[1].signum(),
        _ => return Err(words("err_frame_plate_apart")),
    };
    let long = [legs[0], legs[1].abs()];
    if !(clear >= 0.0 && long.iter().all(|l| l.is_finite() && *l > clear)) {
        return Err("err_frame_plate_size".into());
    }
    let inner = corner::inner(bar, t1, second, t2).ok_or_else(|| words("err_frame_along"))?;
    let normal = t1.cross(t2).normalize();
    // In the middle of the first bar.
    let middle = 0.5 * (bar.reach(normal) - bar.reach(-normal));
    let origin: DVec3 = layout.nodes[node] + inner + normal * middle;
    let plane = Plane {
        origin,
        x: t1,
        y: normal.cross(t1),
    };
    let second = DVec2::new(t2.dot(plane.x), t2.dot(plane.y));
    let mut points = vec![DVec2::X * long[0], second * long[1]];
    match clear > 0.0 {
        true => points.extend([second * clear, DVec2::X * clear]),
        false => points.push(DVec2::ZERO),
    }
    let n = points.len();
    let curves: Vec<Curve2> = (0..n)
        .map(|k| Curve2::Line {
            a: points[k],
            b: points[(k + 1) % n],
        })
        .collect();
    let region = regions(&find_loops(&curves, 1e-6)).pop();
    let region = region.ok_or("err_frame_plate_size")?;
    prism(&plane, region, [-0.5 * thick, 0.5 * thick], me)
}
