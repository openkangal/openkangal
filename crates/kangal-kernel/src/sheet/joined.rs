// SPDX-License-Identifier: AGPL-3.0-or-later
//! A further flat wall from a closed profile (docs/design/sheetmetal-walls.md):
//! one in the plane of a wall grows that wall (a tab), one in a plane that
//! leans to it is joined to the nearest edge by a bend.

use super::closing::meet;
use super::cutout::map_to;
use super::flat::segment_distance;
use super::outline::{edge_under, restand};
use super::place::BendStart;
use super::plane_region::union;
use super::wall::wall_records;
use super::*;

fn refuse<T>(what: &'static str) -> Result<T, SheetError> {
    Err(SheetError::Refused(what))
}

/// The area `region` on `plane` added to the wall it reaches into. The edges
/// of that wall keep their `src`, the new ones have the one they come with.
/// Returns the wall too.
pub fn tab(
    part: &SheetPart,
    plane: &Plane,
    region: &Region,
) -> Result<(SheetPart, Solid, usize), SheetError> {
    part.validate()?;
    let t = part.params.thickness;
    let mut found = None;
    for (w, wall) in part.walls.iter().enumerate() {
        let h = (plane.origin - wall.plane.origin).dot(wall.plane.normal());
        if !in_plane(plane, wall) || !(part.offset - LINEAR..=part.offset + t + LINEAR).contains(&h)
        {
            continue;
        }
        let new = laid(region, plane, &wall.plane);
        match union(&wall.region, &new) {
            Ok(mut made) if made.len() == 1 => {
                let mut made = made.remove(0);
                for l in std::iter::once(&mut made.outer).chain(&mut made.holes) {
                    rename(l, &wall.region, &new);
                }
                found = Some((w, made));
                break;
            }
            // Another wall of the same plane may be meant.
            Ok(_) | Err(SheetError::Boolean(_)) => {}
            Err(e) => return Err(e),
        }
    }
    let Some((w, made)) = found else {
        return refuse(
            "the profile does not reach a wall: a tab is drawn on a face of its wall and touches it along an edge or lies over it",
        );
    };
    let mut out = part.clone();
    restand(part, &mut out, w, &made.outer)?;
    out.walls[w].region = made;
    let solid = out.solid()?;
    Ok((out, solid, w))
}

/// Is the plane parallel to that of a wall?
fn in_plane(plane: &Plane, wall: &Wall) -> bool {
    plane.normal().cross(wall.plane.normal()).length() <= 1e-6
}

/// Does a sheet hold a wall in the plane of a new one, so that the new one is a
/// tab of it?
pub fn lies_in_a_wall(part: &SheetPart, plane: &Plane) -> bool {
    let within = part.offset - LINEAR..=part.offset + part.params.thickness + LINEAR;
    part.walls.iter().any(|wall| {
        let h = (plane.origin - wall.plane.origin).dot(wall.plane.normal());
        in_plane(plane, wall) && within.contains(&h)
    })
}

/// A region taken from one plane to another, its loops the right way round.
fn laid(region: &Region, from: &Plane, to: &Plane) -> Region {
    let onto = |l: &Loop, ccw: bool| {
        let l = map_to(l, from, to);
        match (l.exact_area() > 0.0) == ccw {
            true => l,
            false => l.reversed(),
        }
    };
    Region {
        outer: onto(&region.outer, true),
        holes: region.holes.iter().map(|h| onto(h, false)).collect(),
    }
}

/// Gives every edge of `l` the `src` of the edge of `old` it lies on, or of the
/// one of `new`.
fn rename(l: &mut Loop, old: &Region, new: &Region) {
    fn loops(r: &Region) -> impl Iterator<Item = &Loop> {
        std::iter::once(&r.outer).chain(&r.holes)
    }
    let n = l.points.len();
    let src = |m: DVec2, seg: Option<&Seg>| {
        let on = |r: &Region| loops(r).find_map(|o| edge_through(o, m, seg));
        on(old).or_else(|| on(new)).unwrap_or(0)
    };
    l.src = match l.kind {
        LoopKind::Circle { .. } => vec![src(l.points[0], None)],
        LoopKind::Chain => (0..n)
            .map(|i| {
                let (a, b) = (l.points[i], l.points[(i + 1) % n]);
                src(middle(&l.segs[i], a, b), Some(&l.segs[i]))
            })
            .collect(),
    };
}

/// A point of a piece of an outline, between its ends.
fn middle(seg: &Seg, a: DVec2, b: DVec2) -> DVec2 {
    match seg {
        Seg::Line => (a + b) / 2.0,
        Seg::Arc {
            center,
            radius,
            ccw,
        } => {
            let sweep = match ccw {
                true => arc_sweep(*center, a, b),
                false => -arc_sweep(*center, b, a),
            };
            let out = (a - *center).normalize();
            *center + DVec2::from_angle(sweep / 2.0).rotate(out) * *radius
        }
        Seg::Spline { .. } => {
            let line = seg.samples(a, b);
            line.get(line.len() / 2).copied().unwrap_or(a)
        }
    }
}

/// The `src` of the edge of `l` that runs through `m` and has the kind of
/// `seg`.
fn edge_through(l: &Loop, m: DVec2, seg: Option<&Seg>) -> Option<usize> {
    if let LoopKind::Circle { center, radius } = l.kind {
        let round = !matches!(seg, Some(Seg::Line | Seg::Spline { .. }));
        let on = (m.distance(center) - radius).abs() < 1e-5;
        return (round && on).then(|| l.src.first().copied()).flatten();
    }
    let n = l.points.len();
    (0..n)
        .find(|&i| {
            let (a, b) = (l.points[i], l.points[(i + 1) % n]);
            match (&l.segs[i], seg) {
                (Seg::Line, Some(Seg::Line)) => segment_distance(m, m, a, b) <= LINEAR,
                (Seg::Arc { center, radius, .. }, None | Some(Seg::Arc { .. })) => {
                    (m.distance(*center) - radius).abs() < 1e-5
                }
                (Seg::Spline { .. }, Some(Seg::Spline { .. })) => {
                    let line = l.segs[i].samples(a, b);
                    line.windows(2)
                        .any(|w| segment_distance(m, m, w[0], w[1]) < 1e-3)
                }
                _ => false,
            }
        })
        .and_then(|i| l.src.get(i).copied())
}

/// A straight edge that could carry the bend: along the corner line, `away`
/// from it into the wall, from `from` to `to` along it.
struct Foot {
    edge: usize,
    away: f64,
    from: f64,
    to: f64,
}

/// The straight edge of a wall that lies nearest to the corner line through
/// `on` along `dir`, and runs along it on the side that looks to it.
fn foot(
    plane: &Plane,
    outer: &Loop,
    on: DVec3,
    dir: DVec3,
    into: DVec3,
    free: impl Fn(usize) -> bool,
) -> Option<Foot> {
    if outer.kind != LoopKind::Chain {
        return None;
    }
    let n = outer.points.len();
    let edges = (0..n).filter(|i| outer.segs[*i] == Seg::Line && free(*i));
    let feet = edges.filter_map(|edge| {
        let (a, b) = (outer.points[edge], outer.points[(edge + 1) % n]);
        let o = outward(a, b);
        let out = plane.x * o.x + plane.y * o.y;
        if out.dot(into) > -1.0 + 1e-9 {
            return None;
        }
        let ends = [a, b].map(|p| plane.point(p, 0.0) - on);
        let along = ends.map(|p| p.dot(dir));
        Some(Foot {
            edge,
            away: ends[0].dot(into),
            from: along[0].min(along[1]),
            to: along[0].max(along[1]),
        })
    });
    feet.min_by(|a, b| a.away.abs().total_cmp(&b.away.abs()))
}

/// A plate from `region` on `plane`, its thickness to `side`, joined by a bend
/// to the wall `host` or, without one, to the wall whose edge lies nearest.
/// Both walls are cut or drawn on to their tangent lines, `R tan(a/2)` from the
/// line where their inner faces meet; the bend is as long as both edges have in
/// common, with `relief` beside it on the older wall.
pub fn stand_plate(
    part: &SheetPart,
    plane: &Plane,
    region: &Region,
    side: MaterialSide,
    radius: f64,
    k: KFactor,
    relief: BendRelief,
) -> Result<(WallOnEdge, usize), SheetError> {
    part.validate()?;
    let t = part.params.thickness;
    let low = match side {
        MaterialSide::Positive => 0.0,
        MaterialSide::Negative => -t,
        MaterialSide::Symmetric => -t / 2.0,
    };
    let n2 = plane.normal();
    let mean = |l: &Loop| {
        let p = l.outline();
        p.iter().copied().sum::<DVec2>() / p.len().max(1) as f64
    };
    // The best edge of all walls.
    let mut best: Option<(f64, usize, Foot, Foot, [DVec3; 2])> = None;
    for (w, wall) in part.walls.iter().enumerate() {
        let n1 = wall.plane.normal();
        let face = |h1: f64, h2: f64| {
            meet(
                (n1, n1.dot(wall.plane.origin) + h1),
                (n2, n2.dot(plane.origin) + h2),
            )
        };
        let Some((on, dir)) = face(part.offset + t / 2.0, low + t / 2.0) else {
            continue;
        };
        let into = |n: DVec3, to: DVec3| {
            let across = n.cross(dir);
            across * across.dot(to - on).signum()
        };
        let into = [
            into(n1, wall.plane.point(mean(&wall.region.outer), 0.0)),
            into(n2, plane.point(mean(&region.outer), 0.0)),
        ];
        // The inner faces look to the other wall.
        let h1 = part.offset + if n1.dot(into[1]) > 0.0 { t } else { 0.0 };
        let h2 = low + if n2.dot(into[0]) > 0.0 { t } else { 0.0 };
        let Some((on, dir)) = face(h1, h2) else {
            continue;
        };
        let free = |edge: usize| {
            let own = relief_of(wall.region.outer.src[edge]).is_none();
            own && !part.is_bent(EdgeRef { wall: w, edge })
        };
        let (Some(a), Some(b)) = (
            foot(&wall.plane, &wall.region.outer, on, dir, into[0], free),
            foot(plane, &region.outer, on, dir, into[1], |_| true),
        ) else {
            continue;
        };
        if a.to.min(b.to) - a.from.max(b.from) <= LINEAR {
            continue;
        }
        let far = a.away.abs() + b.away.abs();
        if best.as_ref().is_none_or(|b| far < b.0) {
            best = Some((far, w, a, b, into));
        }
    }
    let Some((_, w, a, b, into)) = best else {
        return refuse(
            "no free straight edge of the sheet runs along a straight edge of the new wall",
        );
    };
    let wall = &part.walls[w];
    let turn = PI - into[0].dot(into[1]).clamp(-1.0, 1.0).acos();
    let reach = radius * (turn / 2.0).tan();
    let edge = EdgeRef {
        wall: w,
        edge: a.edge,
    };
    let (pa, pb) = {
        let p = &wall.region.outer.points;
        (p[a.edge], p[(a.edge + 1) % p.len()])
    };
    // How far the common piece stays from the start and the end of the edge.
    let run = wall.plane.x * (pb - pa).x + wall.plane.y * (pb - pa).y;
    let (low_end, high_end) = ((b.from - a.from).max(0.0), (a.to - b.to).max(0.0));
    let (_, dir) = meet((wall.plane.normal(), 0.0), (n2, 0.0)).ok_or(PARALLEL)?;
    let (start, end) = match run.dot(dir) > 0.0 {
        true => (low_end, high_end),
        false => (high_end, low_end),
    };
    let bend_side = match wall.plane.normal().dot(into[1]) > 0.0 {
        true => BendSide::Positive,
        false => BendSide::Negative,
    };
    let spec = WallOnEdgeSpec::new(edge, 1.0, turn, bend_side)
        .with_height_type(HeightType::Straight)
        .with_start(BendStart::Back(reach - a.away))
        .with_radius(radius)
        .with_k_factor(k)
        .with_limits(BendLimits { start, end, relief });
    let (mut out, bend) = wall_records(part, &spec)?;
    // The rectangle the bend came with gives way to the drawn plate, cut or
    // drawn on to the bend.
    let own = EdgeRef {
        wall: bend.child,
        edge: b.edge,
    };
    let (cut, _) = wall::cut_back(region, b.edge, reach - b.away, own, &BendLimits::default())?;
    let to = out.walls[bend.child].plane;
    let middle = |p: &Plane, h: f64| p.point(DVec2::ZERO, h);
    let gap = (middle(plane, low + t / 2.0) - middle(&to, part.offset + t / 2.0)).dot(n2);
    if gap.abs() > 1e-5 || to.normal().cross(n2).length() > 1e-6 {
        return refuse("the bend does not lead into the plane of the new wall");
    }
    let laid = laid(&cut, plane, &to);
    let at = [DVec2::new(0.0, bend.length()), DVec2::ZERO];
    let Some(child_edge) = edge_under(&laid.outer, at) else {
        return refuse("the edge of the new wall is shorter than its bend");
    };
    out.walls[bend.child].region = laid;
    for b in out.bends.iter_mut().filter(|b| b.child == bend.child) {
        b.child_edge = child_edge;
    }
    if let Some(mine) = convex_wall(&out, bend.child) {
        for other in (0..out.walls.len()).filter(|o| *o != w && *o != bend.child) {
            if convex_wall(&out, other).is_some_and(|o| walls_overlap(&mine, &o)) {
                return refuse("the new wall runs into another wall");
            }
        }
    }
    let bend = BendRecord { child_edge, ..bend };
    let solid = out.solid()?;
    Ok((
        WallOnEdge {
            part: out,
            solid,
            bend,
        },
        w,
    ))
}

const PARALLEL: SheetError = SheetError::Refused("the new wall lies beside the sheet");
