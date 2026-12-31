// SPDX-License-Identifier: AGPL-3.0-or-later
//! Wall on edge: the cut back support, the new wall and the corner reliefs.

use super::*;

/// Where the arc from `from` to `to` about `center` (`ccw` as it runs)
/// meets the line `(q - on)·o = h`: the crossing nearest `to` (`near_to`)
/// or nearest `from`. `None` when the line misses the arc.
#[allow(clippy::too_many_arguments)]
fn arc_meets_line(
    center: DVec2,
    radius: f64,
    ccw: bool,
    from: DVec2,
    to: DVec2,
    on: DVec2,
    o: DVec2,
    h: f64,
    near_to: bool,
) -> Option<DVec2> {
    let dist = (center - on).dot(o) - h;
    if dist.abs() > radius + LINEAR {
        return None;
    }
    let half = (radius * radius - dist * dist).max(0.0).sqrt();
    let foot = center - o * dist;
    let along = o.perp();
    // How far along the arc (from `from`, as it runs) a point lies.
    let run = |q: DVec2| {
        if ccw {
            arc_sweep(center, from, q)
        } else {
            arc_sweep(center, q, from)
        }
    };
    let total = run(to);
    let slack = LINEAR / radius;
    [foot + along * half, foot - along * half]
        .into_iter()
        .map(|q| {
            let t = run(q);
            // A crossing at `from` itself may read as a full turn.
            let t = if t > total + slack && (t - std::f64::consts::TAU).abs() < slack {
                0.0
            } else {
                t
            };
            (q, t)
        })
        .filter(|&(_, t)| t <= total + slack)
        .min_by(|a, b| {
            let key = |t: f64| if near_to { total - t } else { t };
            key(a.1).total_cmp(&key(b.1))
        })
        .map(|(q, _)| q)
}

/// `region` with outer edge `seg` moved inwards by `d` (outwards when `d`
/// is negative), its neighbours shortened (or lengthened) to meet it. A
/// straight neighbour runs on along its line; an arc neighbour (a rounded
/// corner) is cut where the moved edge crosses it. At a limited end the
/// moved edge stops short instead and the neighbour stays (the relief is
/// cut by [`limits::relieve_ends`]). Returns the ends of the moved edge
/// too.
pub(super) fn cut_back(
    region: &Region,
    seg: usize,
    d: f64,
    edge: EdgeRef,
    limits: &BendLimits,
) -> Result<(Region, [DVec2; 2]), SheetError> {
    let outer = &region.outer;
    let n = outer.points.len();
    let unsupported = |what| SheetError::Unsupported { edge, what };
    let misfit = |what| SheetError::DoesNotFit { edge, what };
    let (ip, ia, ib, inx) = ((seg + n - 1) % n, seg, (seg + 1) % n, (seg + 2) % n);
    let p = &outer.points;
    let (pa, pb) = (p[ia], p[ib]);
    let o = outward(pa, pb);
    // Each neighbour's new end on the moved edge.
    let new_end = |i: usize, from: DVec2, to: DVec2, at_end: bool| -> Result<DVec2, SheetError> {
        let corner = if at_end { to } else { from };
        match outer.segs[i] {
            Seg::Line => {
                // `u` runs into the edge from inside the wall (convex
                // corner) at its start, out of it at its end.
                let u = (to - from).normalize();
                let into = if at_end { u.dot(o) } else { -u.dot(o) };
                if into <= ANGULAR {
                    return Err(unsupported("a bend on an edge with a reflex corner"));
                }
                let lam = d / into;
                if lam >= from.distance(to) - LINEAR {
                    return Err(misfit("the wall is too short for the bend"));
                }
                Ok(if at_end {
                    corner - u * lam
                } else {
                    corner + u * lam
                })
            }
            Seg::Arc {
                center,
                radius,
                ccw,
            } => {
                if d < -LINEAR {
                    return Err(unsupported(
                        "a clearance that grows the wall past a curved edge",
                    ));
                }
                arc_meets_line(center, radius, ccw, from, to, pa, o, -d, at_end)
                    .filter(|q| q.distance(if at_end { from } else { to }) > LINEAR)
                    .ok_or_else(|| misfit("the wall is too short for the bend"))
            }
            Seg::Spline { .. } => Err(unsupported("a bend next to a spline edge")),
        }
    };
    let limited = limits.limited();
    let stop = limits::tangent_ends(pa, pb, d, limits);
    let na = if limited[0] {
        stop[0]
    } else {
        new_end(ip, p[ip], pa, true)?
    };
    let nb = if limited[1] {
        stop[1]
    } else {
        new_end(ib, pb, p[inx], false)?
    };
    if (nb - na).dot(pb - pa) <= LINEAR * pa.distance(pb) {
        return Err(misfit(if limited == [false; 2] {
            "the edge vanishes when cut back to the bend"
        } else {
            "the limits leave no room for the wall"
        }));
    }
    // Nothing else of the wall may reach the strip cut off: no corner, no
    // sample, no arc's deepest point towards the edge, and no piece of the
    // boundary crossing the cut line.
    let foot = |limited: bool, p: DVec2, q: DVec2| if limited { q + o * d } else { p };
    let strip = [na, foot(limited[0], pa, na), foot(limited[1], pb, nb), nb];
    let len = na.distance(nb);
    let dir = (nb - na) / len;
    // Distances in the wall's plane: `dir` and `o` are unit vectors.
    let height = |q: DVec2| (q - na).dot(o);
    let along = |q: DVec2| (q - na).dot(dir);
    let on_cut = |a: f64| (-LINEAR..=len + LINEAR).contains(&a);
    let near_strip =
        |q: DVec2| contains(&strip, q) || (height(q).abs() < LINEAR && on_cut(along(q)));
    let crosses = |a: DVec2, b: DVec2| {
        let (ha, hb) = (height(a), height(b));
        if !((ha > LINEAR && hb < -LINEAR) || (ha < -LINEAR && hb > LINEAR)) {
            return false;
        }
        let x = a + (b - a) * (ha / (ha - hb));
        on_cut(along(x))
    };
    // Every boundary piece other than the edge and its two neighbours, as
    // a polyline plus its extreme points towards the edge.
    let mut pieces: Vec<(Vec<DVec2>, Option<DVec2>)> = Vec::new();
    let piece = |seg: &Seg, a: DVec2, b: DVec2| {
        let mut line = seg.samples(a, b);
        line.push(b);
        let deepest = match seg {
            Seg::Arc {
                center,
                radius,
                ccw,
            } => {
                let e = *center + o * *radius;
                let (s, t) = if *ccw { (a, b) } else { (b, a) };
                (arc_sweep(*center, s, e) <= arc_sweep(*center, s, t)).then_some(e)
            }
            _ => None,
        };
        (line, deepest)
    };
    // The neighbour of a limited end is not cut: it may not reach the strip
    // either.
    for i in (0..n).filter(|&i| i != ia && (i != ip || limited[0]) && (i != ib || limited[1])) {
        pieces.push(piece(&outer.segs[i], p[i], p[(i + 1) % n]));
    }
    for h in &region.holes {
        match h.kind {
            LoopKind::Circle { center, radius } => {
                let mut line = h.points.clone();
                line.push(h.points[0]);
                pieces.push((line, Some(center + o * radius)));
            }
            LoopKind::Chain => {
                let m = h.points.len();
                for i in 0..m {
                    pieces.push(piece(&h.segs[i], h.points[i], h.points[(i + 1) % m]));
                }
            }
        }
    }
    // The far ends of the two neighbours stay: they lie on the neighbours'
    // lines, beyond the cut, and may come close to it on a sharp corner.
    let kept = |q: &DVec2| {
        (*q != p[ip] && *q != p[inx]) || (limited[0] && *q == p[ip]) || (limited[1] && *q == p[inx])
    };
    let reaches = pieces.iter().any(|(line, deepest)| {
        line.iter().copied().filter(kept).any(near_strip)
            || deepest.is_some_and(near_strip)
            || line.windows(2).any(|w| crosses(w[0], w[1]))
    });
    if reaches {
        return Err(misfit(
            "material lies where the wall is cut back for the bend",
        ));
    }
    let mut out = region.clone();
    if !limited[0] {
        out.outer.points[ia] = na;
    }
    if !limited[1] {
        out.outer.points[ib] = nb;
    }
    Ok((out, [na, nb]))
}

/// The `src` of the edges a corner relief adds to a wall's outer loop:
/// `RELIEF_SRC + 8·bend + 4·end + piece`, where `bend` is the bend whose
/// making cut the notch, `end` 0 for the corner at the start of its edge
/// and 1 for the end, and `piece` the notch's edge in loop order
/// ([`relief_of`]). Sketch walls keep their sketch elements' indices below.
pub const RELIEF_SRC: usize = 1 << (usize::BITS - 2);

/// Which corner relief edge an outer-loop `src` stands for:
/// `(bend, end, piece)`. `None` for an edge of the wall's own profile.
pub fn relief_of(src: usize) -> Option<(usize, usize, usize)> {
    let r = src.checked_sub(RELIEF_SRC)?;
    Some((r / 8, (r / 4) % 2, r % 4))
}

/// Shifts every record's index of an outer-loop edge of wall `wall` at or
/// after `k` by `m`: `m` corners were inserted at loop point `k`.
pub(super) fn shift_edges(part: &mut SheetPart, wall: usize, k: usize, m: usize) {
    for b in &mut part.bends {
        if b.parent == wall && b.edge >= k {
            b.edge += m;
        }
        if b.child == wall && b.child_edge >= k {
            b.child_edge += m;
        }
    }
}

/// Moves the end of bend `i` that lies at `from` along its edge to `to`
/// (on the edge's line), keeping the axis abreast of `edge_points[0]`.
pub(super) fn move_bend_end(part: &mut SheetPart, i: usize, end: usize, to: DVec2) {
    let b = &part.bends[i];
    let old = b.edge_points[0];
    let mut points = b.edge_points;
    points[end] = to;
    let delta = (points[0] - old).dot((b.edge_points[1] - old).normalize());
    let b = &mut part.bends[i];
    b.edge_points = points;
    b.axis_origin += b.axis_dir * delta;
}

/// The corner at loop point `k` of wall `wall`, between the bent edge
/// `k - 1` and the bent edge `k` (one of them bent by `bend`, being made,
/// the other by bend `other`): the earlier bend is shortened to the
/// corner, then the part's corner relief notches it. Returns how many
/// corners the notch added to the loop (after the call every edge index at
/// or after `k` is that much larger; the records are shifted already).
#[allow(clippy::too_many_arguments)]
fn relieve_corner(
    part: &mut SheetPart,
    wall: usize,
    k: usize,
    other: usize,
    other_is_next: bool,
    bend: usize,
    end: usize,
    edge: EdgeRef,
) -> Result<usize, SheetError> {
    let misfit = |what| SheetError::DoesNotFit { edge, what };
    let relief = part.params.corner;
    let outer = &part.walls[wall].region.outer;
    let n = outer.points.len();
    let c = outer.points[k];
    let (pp, pn) = (outer.points[(k + n - 1) % n], outer.points[(k + 1) % n]);
    let (u_prev, u_next) = ((pp - c).normalize(), (pn - c).normalize());
    let cos = u_prev.dot(u_next).clamp(-1.0, 1.0);
    let half = cos.acos() / 2.0;
    let rho = relief.size();
    // How far the notch reaches along each edge from the corner.
    let reach = match relief {
        CornerRelief::TearDrop(r) => r / half.tan(),
        _ => rho,
    };
    if reach >= pp.distance(c) - LINEAR || reach >= pn.distance(c) - LINEAR {
        return Err(misfit("the corner relief does not fit the wall's edges"));
    }
    // The earlier bend ends where the notch meets its edge (at the corner
    // without a relief), unless it already ends short of that.
    let (other_end, dir) = if other_is_next {
        (0, u_next)
    } else {
        (1, u_prev)
    };
    let to = c + dir * reach;
    let ob = &part.bends[other];
    let far = ob.edge_points[1 - other_end];
    // A bend that stops short of the corner leaves nothing to relieve.
    if far.distance(ob.edge_points[other_end]) < far.distance(to) - LINEAR {
        return Ok(0);
    }
    if far.distance(to) < far.distance(ob.edge_points[other_end]) {
        move_bend_end(part, other, other_end, to);
        if part.bends[other].length() <= LINEAR {
            return Err(misfit("the corner relief leaves no bend on the next edge"));
        }
    }
    let src = |piece: usize| RELIEF_SRC + 8 * bend + 4 * end + piece;
    let (a, b) = (c + u_prev * reach, c + u_next * reach);
    let (points, segs): (Vec<DVec2>, Vec<Seg>) = match relief {
        CornerRelief::None => return Ok(0),
        CornerRelief::Square(_) => (
            vec![a, c + (u_prev + u_next) * rho, b],
            vec![Seg::Line, Seg::Line],
        ),
        CornerRelief::Round(_) => (
            vec![a, b],
            vec![Seg::Arc {
                center: c,
                radius: rho,
                ccw: false,
            }],
        ),
        CornerRelief::TearDrop(_) => {
            let bisector = (u_prev + u_next).normalize();
            (
                vec![a, b],
                vec![Seg::Arc {
                    center: c + bisector * (rho / half.sin()),
                    radius: rho,
                    ccw: false,
                }],
            )
        }
    };
    let m = segs.len();
    let region = &mut part.walls[wall].region;
    let outer = &mut region.outer;
    outer.points.splice(k..k + 1, points);
    outer.segs.splice(k..k, segs);
    outer.src.splice(k..k, (0..m).map(src));
    // The notch may reach nothing else of the wall.
    let line = outer.outline();
    let holes_inside = region
        .holes
        .iter()
        .all(|h| h.outline().iter().all(|&q| contains(&line, q)));
    if !flat::is_simple(&line) || !holes_inside {
        return Err(misfit(
            "the corner relief reaches other material of the wall",
        ));
    }
    shift_edges(part, wall, k, m);
    // The bend being made is not in the records yet; its edge index is
    // shifted by the caller.
    Ok(m)
}

/// The corners of a straight-edged, convex wall in space, both faces: the
/// convex body a collision test takes. `None` for a wall with arcs or a
/// reflex corner.
pub(super) fn convex_wall(part: &SheetPart, w: usize) -> Option<(Vec<DVec3>, Vec<DVec3>)> {
    let wall = &part.walls[w];
    let outer = &wall.region.outer;
    if part.is_bare(w)
        || outer.kind != LoopKind::Chain
        || outer.segs.iter().any(|s| *s != Seg::Line)
        || !wall.region.holes.is_empty()
    {
        return None;
    }
    let p = &outer.points;
    let n = p.len();
    let convex = (0..n).all(|i| {
        let (a, b, c) = (p[i], p[(i + 1) % n], p[(i + 2) % n]);
        (b - a).perp_dot(c - b) >= -LINEAR * LINEAR
    });
    if !convex {
        return None;
    }
    let t = part.params.thickness;
    let corners = p
        .iter()
        .flat_map(|&q| {
            [
                wall.plane.point(q, part.offset),
                wall.plane.point(q, part.offset + t),
            ]
        })
        .collect();
    let mut axes = vec![wall.plane.normal()];
    for i in 0..n {
        let e = p[(i + 1) % n] - p[i];
        axes.push(wall.plane.x * e.x + wall.plane.y * e.y);
    }
    Some((corners, axes))
}

/// Whether two convex walls overlap by more than `LINEAR` (separating
/// axes: face normals and edge cross products).
pub(super) fn walls_overlap(a: &(Vec<DVec3>, Vec<DVec3>), b: &(Vec<DVec3>, Vec<DVec3>)) -> bool {
    // Face normals of a wall: its plane normal and each edge crossed with
    // it; its edge directions: the plane normal and the loop's edges.
    let normals = |w: &(Vec<DVec3>, Vec<DVec3>)| {
        let n = w.1[0];
        std::iter::once(n)
            .chain(w.1[1..].iter().map(move |&e| e.cross(n)))
            .collect::<Vec<_>>()
    };
    let mut axes = normals(a);
    axes.extend(normals(b));
    for &ea in &a.1 {
        for &eb in &b.1 {
            axes.push(ea.cross(eb));
        }
    }
    let span = |pts: &[DVec3], ax: DVec3| {
        pts.iter()
            .map(|p| p.dot(ax))
            .fold((f64::MAX, f64::MIN), |(lo, hi), x| (lo.min(x), hi.max(x)))
    };
    !axes.into_iter().any(|ax| {
        let Some(ax) = ax.try_normalize() else {
            return false;
        };
        let (a0, a1) = span(&a.0, ax);
        let (b0, b1) = span(&b.0, ax);
        a1 <= b0 + LINEAR || b1 <= a0 + LINEAR
    })
}

/// A wall on edge with a bend: a new wall standing on a straight edge of
/// an existing wall, joined to it by a cylindrical bend. The support is cut
/// back to the bend's tangent line; the new wall starts at the other one.
///
/// An edge next to one bent before meets it at a corner: the earlier bend
/// is shortened to the corner and the part's [`CornerRelief`] notches it
/// (its wall keeps its length). An edge next to the bend edge of a wall
/// made on an edge is refused ([`SheetError::NeighbourBent`]).
pub fn wall_on_edge(part: &SheetPart, spec: &WallOnEdgeSpec) -> Result<WallOnEdge, SheetError> {
    let (part, bend) = wall_records(part, spec)?;
    let solid = part.solid()?;
    Ok(WallOnEdge { part, solid, bend })
}

/// The records of [`wall_on_edge`], its solid not made.
pub(super) fn wall_records(
    part: &SheetPart,
    spec: &WallOnEdgeSpec,
) -> Result<(SheetPart, BendRecord), SheetError> {
    spec.validate()?;
    part.validate()?;
    let edge = spec.edge;
    let support = part.wall(edge.wall)?;
    let outer = &support.region.outer;
    if outer.kind != LoopKind::Chain {
        return Err(SheetError::NotStraight(edge));
    }
    let seg = outer
        .segs
        .get(edge.edge)
        .ok_or(SheetError::UnknownEdge(edge))?;
    if *seg != Seg::Line {
        return Err(SheetError::NotStraight(edge));
    }
    if outer
        .src
        .get(edge.edge)
        .copied()
        .and_then(relief_of)
        .is_some()
    {
        return Err(SheetError::Unsupported {
            edge,
            what: "a bend on an edge of a corner relief",
        });
    }
    if part.is_bent(edge) {
        return Err(SheetError::AlreadyBent(edge));
    }
    let n = outer.points.len();
    let parent_bend = |e: usize| {
        part.bends
            .iter()
            .position(|b| b.parent == edge.wall && b.edge == e)
    };
    let limited = spec.limits.limited();
    for nb in [(edge.edge + n - 1) % n, (edge.edge + 1) % n] {
        let er = EdgeRef {
            wall: edge.wall,
            edge: nb,
        };
        let limited = limited[usize::from(nb != (edge.edge + n - 1) % n)];
        if !spec.keep_support && !limited && part.is_bent(er) && parent_bend(nb).is_none() {
            return Err(SheetError::NeighbourBent(edge));
        }
    }
    let t = part.params.thickness;
    let radius = spec.radius.unwrap_or(part.params.bend_radius);
    let k = spec
        .k_factor
        .unwrap_or(part.params.k_factor)
        .value(radius, t);
    // A support kept whole has no setback to measure from past 180 degrees
    // (only `Straight` is allowed there).
    let half_tan = if spec.angle < PI - ANGULAR {
        (spec.angle / 2.0).tan()
    } else {
        0.0
    };
    let setback = (radius + t) * half_tan;
    let straight = match spec.height_type {
        HeightType::OuterMould => spec.height - setback,
        HeightType::InnerMould => spec.height - radius * half_tan,
        HeightType::Straight => spec.height,
    };
    if spec.until.is_none() && straight <= LINEAR && !spec.bare {
        return Err(SheetError::DoesNotFit {
            edge,
            what: "the wall height does not exceed the bend's setback",
        });
    }
    // How far the bend's tangent line lies inside the edge.
    let back = if spec.keep_support {
        0.0
    } else {
        spec.start.back(setback, radius + t, spec.angle) - spec.shift(t)
    };
    let p = &outer.points;
    let foot = limits::tangent_ends(p[edge.edge], p[(edge.edge + 1) % n], 0.0, &spec.limits);
    let (region, ends) = if spec.keep_support {
        (support.region.clone(), foot)
    } else {
        cut_back(&support.region, edge.edge, back, edge, &spec.limits)?
    };
    cutout::check_support(&support.cuts, foot, ends, edge)?;
    let mut out = part.clone();
    out.walls[edge.wall].region = region;
    let bend_index = out.bends.len();
    // The corners with an earlier bend: the one at the end of the edge
    // first, so the start's index is still the edge's own.
    let mut e = limits::relieve_ends(&mut out, edge, ends, back, &spec.limits, bend_index)?;
    for end in [1, 0] {
        if spec.keep_support || limited[end] {
            continue;
        }
        let m = out.walls[edge.wall].region.outer.points.len();
        let (corner, nb) = if end == 1 {
            ((e + 1) % m, (e + 1) % m)
        } else {
            (e, (e + m - 1) % m)
        };
        let Some(other) = out
            .bends
            .iter()
            .position(|b| b.parent == edge.wall && b.edge == nb)
        else {
            continue;
        };
        let added = relieve_corner(
            &mut out,
            edge.wall,
            corner,
            other,
            end == 1,
            bend_index,
            end,
            edge,
        )?;
        if e >= corner {
            e += added;
        }
    }
    let m = out.walls[edge.wall].region.outer.points.len();
    let [pa, pb] = [
        out.walls[edge.wall].region.outer.points[e],
        out.walls[edge.wall].region.outer.points[(e + 1) % m],
    ];
    // Without a relief a limited bend stands on a part of the edge.
    let pa = if limited[0] { ends[0] } else { pa };
    let pb = if limited[1] { ends[1] } else { pb };
    let child = out.walls.len();
    let mut bend = BendRecord {
        parent: edge.wall,
        edge: e,
        child,
        child_edge: 3,
        edge_points: [pa, pb],
        axis_origin: DVec3::ZERO,
        axis_dir: DVec3::ZERO,
        radius,
        thickness: t,
        k,
        angle: spec.angle,
        side: spec.side,
        cuts: Vec::new(),
    };
    let frame = BendFrame::new(&out.walls[edge.wall], &bend, out.offset);
    bend.axis_origin = frame.origin + frame.n * frame.za;
    bend.axis_dir = frame.e;
    let len = pa.distance(pb);
    let plane = frame.child_plane();
    let rect = match spec.bare {
        true => [0.0, 0.0, len, len].map(|y| DVec2::new(0.0, y)).to_vec(),
        false => place::outline(spec, &plane, [out.offset, out.offset + t], straight, len)?,
    };
    out.walls.push(Wall {
        cuts: Vec::new(),
        stamps: Vec::new(),
        marks: Vec::new(),
        plane,
        region: Region {
            outer: Loop::polygon(rect, vec![0, 1, 2, 3]),
            holes: Vec::new(),
        },
    });
    out.bends.push(bend.clone());
    // The new wall may not run into a wall made on an edge before (two
    // walls leaning in over a corner).
    if let Some(mine) = convex_wall(&out, child) {
        for w in 1..child {
            if convex_wall(&out, w).is_some_and(|other| walls_overlap(&mine, &other)) {
                return Err(SheetError::DoesNotFit {
                    edge,
                    what: "the wall runs into a wall made before",
                });
            }
        }
    }
    Ok((out, bend))
}
