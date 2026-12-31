// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two walls that stand beside each other closed at their corner
//! (docs/design/sheetmetal-walls.md): the ends of both are drawn on or cut back
//! along the line where their inner faces meet, a gap apart, walls that lean
//! included.
//!
//! In the section across that line the corner is flat. With `D` the angle
//! between the walls inside it, and distances measured from the line into each
//! wall along its inner face:
//! - edge to edge: both ends lie `g / (2 sin(D/2))` back;
//! - the first goes over the second: the second lies `(g - min(0, T cos D)) /
//!   sin D` back, the first goes on past the line by up to `(T + max(0, T cos
//!   D)) / sin D`, which covers the whole end of the second.

use super::wall::{move_bend_end, relief_of};
use super::*;

/// How a corner between two walls is closed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Closing {
    /// Both walls end where their inner faces meet.
    EdgeToEdge,
    /// The first wall goes over the end of the second, over this share of it
    /// (0 to 1).
    Over(f64),
}

/// The straight end of a wall that a bend made: at the start (`end` 0) or the
/// end of its edge.
fn wall_end(part: &SheetPart, bend: &BendRecord, end: usize) -> EdgeRef {
    let n = part.walls[bend.child].region.outer.points.len();
    // The bend edge of the new wall runs against its support's.
    let edge = match end {
        0 => (bend.child_edge + 1) % n,
        _ => (bend.child_edge + n - 1) % n,
    };
    EdgeRef {
        wall: bend.child,
        edge,
    }
}

/// The corners of the sheet where two walls stand on neighbouring edges of one
/// wall, bent to the same side: the ends of both walls there.
pub fn open_corners(part: &SheetPart) -> Vec<[EdgeRef; 2]> {
    if part.validate().is_err() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for a in &part.bends {
        let outer = &part.walls[a.parent].region.outer;
        let n = outer.points.len();
        // The next edge, over the notch of a corner relief.
        let next = (1..n)
            .map(|i| (a.edge + i) % n)
            .find(|e| relief_of(outer.src[*e]).is_none());
        let Some(next) = next else { continue };
        let Some(b) = (part.bends.iter()).find(|b| (b.parent, b.edge) == (a.parent, next)) else {
            continue;
        };
        let way = |b: &BendRecord| b.edge_points[1] - b.edge_points[0];
        if a.side == b.side && way(a).perp_dot(way(b)) > 0.0 {
            out.push([wall_end(part, a, 1), wall_end(part, b, 0)]);
        }
    }
    out
}

/// The end of the wall that stands beside the end `edge` of another.
pub fn corner_partner(part: &SheetPart, edge: EdgeRef) -> Option<EdgeRef> {
    open_corners(part)
        .into_iter()
        .find_map(|[a, b]| match edge {
            e if e == a => Some(b),
            e if e == b => Some(a),
            _ => None,
        })
}

/// The line where two planes `n . p = d` meet: a point of it nearest the
/// origin, and its direction.
pub(super) fn meet(a: (DVec3, f64), b: (DVec3, f64)) -> Option<(DVec3, DVec3)> {
    let d = a.0.cross(b.0);
    let l = d.length_squared();
    if l < 1e-12 {
        return None;
    }
    let point = (b.0.cross(d) * a.1 + d.cross(a.0) * b.1) / l;
    Some((point, d / l.sqrt()))
}

const IN_LINE: SheetError =
    SheetError::Refused("the two walls of a corner lie in one plane or side by side");

/// The corner line of the inner faces of two walls: a point of it, its
/// direction, and square to it the direction into each wall.
fn corner_line(part: &SheetPart, w: [usize; 2]) -> Result<(DVec3, DVec3, [DVec3; 2]), SheetError> {
    let t = part.params.thickness;
    let wall = w.map(|w| &part.walls[w]);
    let faces = |h: [f64; 2]| {
        let own = |i: usize| {
            let n = wall[i].plane.normal();
            (n, n.dot(wall[i].plane.origin) + h[i])
        };
        [own(0), own(1)]
    };
    let mid = faces([part.offset + t / 2.0; 2]);
    let (on, dir) = meet(mid[0], mid[1]).ok_or(IN_LINE)?;
    // Into each wall: towards the middle of its outline.
    let into = [0, 1].map(|i| {
        let line = wall[i].region.outer.outline();
        let mean = line.iter().copied().sum::<DVec2>() / line.len().max(1) as f64;
        let to = wall[i].plane.point(mean, part.offset + t / 2.0) - on;
        let across = mid[i].0.cross(dir);
        across * across.dot(to).signum()
    });
    // The inner face of a wall looks to the other one.
    let height = [0, 1].map(|i| match mid[i].0.dot(into[1 - i]) > 0.0 {
        true => part.offset + t,
        false => part.offset,
    });
    let own = faces(height);
    let (on, dir) = meet(own[0], own[1]).ok_or(IN_LINE)?;
    Ok((on, dir, into))
}

/// Closes the corner between the ends `pair` of two walls: `gap` stays open
/// between them. With [`Closing::Over`] the first of the pair goes over the
/// second. The bends below stay open as the corner relief left them.
pub fn close_corner(
    part: &SheetPart,
    pair: [EdgeRef; 2],
    how: Closing,
    gap: f64,
) -> Result<SheetPart, SheetError> {
    part.validate()?;
    if !(gap.is_finite() && gap > LINEAR) {
        return Err(SheetError::BadValue(
            "the gap of a corner must be greater than 0: walls that touch would be one piece",
        ));
    }
    if let Closing::Over(share) = how {
        if !(0.0..=1.0).contains(&share) {
            return Err(SheetError::BadValue(
                "a wall covers a share from 0 to 1 of the one beside it",
            ));
        }
    }
    for e in pair {
        part.wall(e.wall)?;
    }
    if pair[0].wall == pair[1].wall {
        return Err(IN_LINE);
    }
    let t = part.params.thickness;
    let (on, dir, into) = corner_line(part, pair.map(|e| e.wall))?;
    let angle = into[0].dot(into[1]).clamp(-1.0, 1.0).acos();
    let (sin, cos) = angle.sin_cos();
    if sin < 1e-3 {
        return Err(IN_LINE);
    }
    let back = match how {
        Closing::EdgeToEdge => [gap / (2.0 * (angle / 2.0).sin()); 2],
        Closing::Over(share) => [
            -share * (t + (t * cos).max(0.0)) / sin,
            (gap - (t * cos).min(0.0)) / sin,
        ],
    };
    let mut out = part.clone();
    for i in 0..2 {
        end_at(&mut out, pair[i], on + into[i] * back[i], dir)?;
    }
    // Neither wall may run into anything that stood there before.
    for e in pair {
        let Some(mine) = convex_wall(&out, e.wall) else {
            continue;
        };
        for w in (0..out.walls.len()).filter(|w| *w != e.wall) {
            let joined = |b: &BendRecord| {
                (b.parent, b.child) == (w, e.wall) || (b.parent, b.child) == (e.wall, w)
            };
            if out.bends.iter().any(joined) {
                continue;
            }
            if convex_wall(&out, w).is_some_and(|other| walls_overlap(&mine, &other)) {
                return Err(SheetError::DoesNotFit {
                    edge: e,
                    what: "the wall drawn on to its corner runs into another wall",
                });
            }
        }
    }
    Ok(out)
}

/// Where the lines `a + s u` and `b + r v` cross.
fn cross(a: DVec2, u: DVec2, b: DVec2, v: DVec2) -> Option<DVec2> {
    let d = u.perp_dot(v);
    (d.abs() > 1e-9).then(|| a + u * ((b - a).perp_dot(v) / d))
}

/// Moves the straight end `edge` of a wall onto the line through `on` along
/// `dir`; the edges beside it run on or are cut.
fn end_at(part: &mut SheetPart, edge: EdgeRef, on: DVec3, dir: DVec3) -> Result<(), SheetError> {
    let misfit = |what| SheetError::DoesNotFit { edge, what };
    let wall = &part.walls[edge.wall];
    let outer = &wall.region.outer;
    let n = outer.points.len();
    let (before, after) = ((edge.edge + n - 1) % n, (edge.edge + 1) % n);
    let straight = |i: usize| outer.segs.get(i) == Some(&Seg::Line);
    if n < 3 || !(straight(edge.edge) && straight(before) && straight(after)) {
        return Err(misfit(
            "the end of a wall and the edges beside it have to be straight to close its corner",
        ));
    }
    if part.is_bent(edge) {
        return Err(SheetError::AlreadyBent(edge));
    }
    let p = &outer.points;
    let (a, b) = (p[edge.edge], p[after]);
    let (first, last) = (p[before], p[(after + 1) % n]);
    let line = (
        wall.plane.project(on),
        DVec2::new(dir.dot(wall.plane.x), dir.dot(wall.plane.y)),
    );
    let meets = |from: DVec2, to: DVec2| cross(from, to - from, line.0, line.1);
    let (Some(na), Some(nb)) = (meets(first, a), meets(last, b)) else {
        return Err(misfit("an edge of the wall runs along the corner"));
    };
    let onward =
        |from: DVec2, old: DVec2, new: DVec2| (new - from).dot((old - from).normalize()) > LINEAR;
    if !(onward(first, a, na) && onward(last, b, nb)) || (nb - na).dot(b - a) <= LINEAR {
        return Err(misfit("nothing of the wall is left beside the corner"));
    }
    // A wall standing on an edge beside the corner keeps its bend.
    for bend in part.bends.iter().filter(|b| b.parent == edge.wall) {
        for (i, from, new) in [(before, first, na), (after, last, nb)] {
            let reach = (new - from).normalize();
            let held = |q: &DVec2| (new - *q).dot(reach) >= -LINEAR;
            if bend.edge == i && !bend.edge_points.iter().all(held) {
                return Err(misfit("a wall stands on the edge the corner would cut"));
            }
        }
    }
    let plane = wall.plane;
    let outer = &mut part.walls[edge.wall].region.outer;
    outer.points[edge.edge] = na;
    outer.points[after] = nb;
    let region = &part.walls[edge.wall].region;
    let ring = region.outer.outline();
    let holes = region.holes.iter().map(Loop::outline);
    let inside = holes.flatten().all(|q| contains(&ring, q));
    if !flat::is_simple(&ring) || !inside {
        return Err(misfit(
            "the corner reaches other edges or an opening of the wall",
        ));
    }
    // The bend the wall stands on gets no longer than its wall.
    let own = part.bends.iter().position(|b| b.child == edge.wall);
    if let Some(k) = own {
        let foot = part.bends[k].child_edge;
        let new = match foot {
            f if f == before => na,
            f if f == after => nb,
            _ => return Ok(()),
        };
        let (_, _, along) = part.bend_frame(k).locate(plane.point(new, part.offset));
        let length = part.bends[k].length();
        // The end of the wall before its bend edge is at the bend's end.
        let end = usize::from(foot == after);
        let short = match end {
            0 => along,
            _ => length - along,
        };
        if short > LINEAR {
            if short >= length - LINEAR {
                return Err(misfit("nothing of the bend is left beside the corner"));
            }
            let [pa, pb] = part.bends[k].edge_points;
            let to = pa + (pb - pa) * (along / length);
            move_bend_end(part, k, end, to);
        }
    }
    Ok(())
}
