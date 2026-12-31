// SPDX-License-Identifier: AGPL-3.0-or-later
//! The fillet around a flat face `B` whose walls stand square on it, made
//! wall by wall (docs/design/fillet-corners.md §5): around the foot of a block
//! boss, a closed concave loop that turns at sharp convex edges, and around the
//! top of a block with rounded corners.
//!
//! Along the walls the ball rolls as always (cylinders on straight walls,
//! tori on round ones). At a sharp corner it rolls around the vertical edge
//! `L`: it touches `L` in one point `P`, at the height of the radius, while
//! its foot on `B` runs along a circle about the corner. The surface is a
//! horn torus (the tube's radius is also its distance from the axis `L`)
//! with its singular point in `P`; here it is a B-spline closed around `L`
//! with a collapsed row, the pole at `P`, and the corner's face is the
//! three-sided sector of it between the two walls' fillets.
//!
//! Where plates cross, two flat walls also meet at a sharp hollow edge: there
//! the two cylinders end on each other in a mitre, from the point of the edge
//! at the height of the radius to where the contacts on `B` meet. A hollow
//! round between two walls is rolled into as long as the ball fits.
//!
//! Over the top of a block the ball rolls inside. At a corner round narrower
//! than it, it cannot touch the round: the fillets of the two flat walls run on
//! to their mitre, and the round ends on them (`tight.rs`).
//!
//! The faces are put into the solid directly: the booleans would have to
//! intersect the corner patch with the flat face it only touches.
//!
//! With `side` 1 at a foot and -1 over a top, every place is written once: the
//! ball's centre lies that way along the normals of the floor and the wall.

use super::general::{drop_edges, foot, out_dir, uses, GeneralError};
use super::open::shorten;
use super::root::{end_of, start_of, Item};
use super::tight::{ball, ring, run_off, RunOff};
use super::{element, FilletFace, Path};
use crate::brep::{CoEdge, EdgeId, FaceId, Solid, VertexId};
use crate::bspline::{BsplineSurface, FitTarget, KnotSpace, OFFSET_TOLERANCE};
use crate::check::check_solid;
use crate::curve::{Circle, Curve, Ellipse, Line};
use crate::face_grid::FaceGrid;
use crate::geom::Frame;
use crate::surface::{Cylinder, Surface, Torus};
use crate::tol;
use glam::{DVec2, DVec3};
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use std::sync::Arc;

/// Directions closer than this are the same.
const SAME: f64 = 1e-9;
/// Interior samples of a contact line for the check that it stays on its
/// face.
const SAMPLES: usize = 16;

/// One edge of the loop, walked as its wall uses it, and its far end.
#[derive(Clone, Debug, PartialEq)]
struct Part {
    item: Item,
    wall: FaceId,
    /// The edge between this wall and the next one, standing on the end.
    post: EdgeId,
    end: VertexId,
    turn: Turn,
}

/// How a wall meets the next one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Turn {
    Smooth,
    /// At a sharp edge the ball rolls around.
    Sharp,
    /// At a sharp hollow edge where two flat walls meet: a mitre.
    Mitre,
}

/// How the ball follows a wall.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Roll {
    Freely,
    /// Round a hollow no wider than twice the ball: on a part of a torus that
    /// as a whole would run through itself.
    Close,
    /// In a hollow of its own radius it turns on the spot.
    Turn,
    /// The round is narrower than the ball: the fillets beside it end it.
    Cut,
}

/// The ball's centre keeps this distance from the axis of a round it follows.
const CLOSEST: f64 = 2e3 * tol::LINEAR;

/// The foot of a boss on the flat face `floor`, or the rim of a top.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct FootLoop {
    floor: FaceId,
    /// 1 where the walls rise from the floor, -1 where they go down from it.
    side: f64,
    parts: Vec<Part>,
}

impl FootLoop {
    /// Whether the ball rolls around a sharp edge somewhere: the tools cannot
    /// turn there. (Elsewhere they mostly can.)
    pub fn is_sharp(&self) -> bool {
        self.parts.iter().any(|p| p.turn == Turn::Sharp)
    }

    /// Whether some round of the walls is so tight that no ring torus follows
    /// it with the radius `r`, though the fillet can be made.
    pub fn is_tight(&self, solid: &Solid, r: f64) -> bool {
        let rolls: Option<Vec<Roll>> = (0..self.parts.len())
            .map(|k| self.roll(solid, k, r))
            .collect();
        rolls.is_some_and(|all| all.iter().any(|x| matches!(x, Roll::Close | Roll::Cut)))
    }

    /// How the ball follows part `k`. `None`: not at all.
    fn roll(&self, solid: &Solid, k: usize, r: f64) -> Option<Roll> {
        let part = &self.parts[k];
        let Path::Arc { circle, .. } = element(solid, part.item.edge).ok()?.path else {
            return Some(Roll::Freely);
        };
        let p = solid.vertices[start_of(solid, part.item)];
        let from = foot(&solid.faces[part.wall], p).1;
        // Outside a round wall the normal leaves the axis; inside a hollow one
        // it points to it.
        if self.side * from.dot(p - circle.center) > 0.0 {
            return Some(Roll::Freely);
        }
        let n = self.parts.len();
        let beside = [&self.parts[(k + n - 1) % n], &self.parts[(k + 1) % n]];
        let flat = beside.iter().all(|p| solid.faces[p.wall].plane().is_some());
        match circle.radius - r {
            room if room > r + 2.0 * tol::LINEAR => Some(Roll::Freely),
            room if room >= CLOSEST => Some(Roll::Close),
            room if room.abs() <= tol::LINEAR => Some(Roll::Turn),
            room if room < 0.0 && self.side < 0.0 && flat && n > 2 => Some(Roll::Cut),
            _ => None,
        }
    }

    pub fn edges(&self) -> Vec<EdgeId> {
        self.parts.iter().map(|p| p.item.edge).collect()
    }

    pub fn faces(&self) -> Vec<FaceId> {
        let mut out = vec![self.floor];
        for p in &self.parts {
            if !out.contains(&p.wall) {
                out.push(p.wall);
            }
        }
        out
    }

    /// What the new faces `made` of this loop's image `here` are in the
    /// terms of the loop itself.
    pub fn origins(&self, made: Vec<FilletFace>, here: &FootLoop) -> Vec<FilletFace> {
        let place = |is: &dyn Fn(&Part) -> bool| here.parts.iter().position(is);
        let own = |edge: EdgeId| {
            place(&|p| p.item.edge == edge).map_or(edge, |k| self.parts[k].item.edge)
        };
        made.into_iter()
            .map(|face| match face {
                FilletFace::Fillet { edge, merged } => FilletFace::Fillet {
                    edge: own(edge),
                    merged: merged.into_iter().map(own).collect(),
                },
                FilletFace::Corner { vertex } => FilletFace::Corner {
                    vertex: place(&|p| p.end == vertex).map_or(vertex, |k| self.parts[k].end),
                },
                other => other,
            })
            .collect()
    }
}

/// The foot loop through edge `e`, with every edge in `picked` and no edge
/// standing on a sharp corner of it. `None`: the tools make the fillet or say
/// why not.
pub(super) fn foot_loop(solid: &Solid, e: EdgeId, picked: &[EdgeId]) -> Option<FootLoop> {
    uses(solid, e).iter().find_map(|&(floor, reversed)| {
        let first = Item {
            edge: e,
            fwd: reversed,
        };
        walk(solid, first, floor, picked)
    })
}

/// The loop found again in `current`, a solid some other edges of `input`
/// were filleted in.
pub(super) fn locate(input: &Solid, lp: &FootLoop, current: &Solid) -> Option<FootLoop> {
    let mut edges = Vec::new();
    for part in &lp.parts {
        let e = &input.edges[part.item.edge];
        let ends = [input.vertices[e.start], input.vertices[e.end]];
        let mid = e.eval(0.5 * (e.t0 + e.t1));
        edges.push(current.edges.iter().position(|f| {
            current.vertices[f.start].distance(ends[0]) <= tol::LINEAR
                && current.vertices[f.end].distance(ends[1]) <= tol::LINEAR
                && f.eval(0.5 * (f.t0 + f.t1)).distance(mid) <= tol::LINEAR
        })?);
    }
    foot_loop(current, edges[0], &edges).filter(|l| l.edges() == edges)
}

fn walk(solid: &Solid, first: Item, floor: FaceId, picked: &[EdgeId]) -> Option<FootLoop> {
    let up = solid.faces[floor].plane()?.normal().normalize();
    let wall_of = |e: EdgeId| -> Option<FaceId> {
        let u = uses(solid, e);
        let [a, b] = u[..] else { return None };
        (a.0 != b.0 && a.1 != b.1).then_some(if a.0 == floor { b.0 } else { a.0 })
    };
    let normal = |f: FaceId, v: VertexId| foot(&solid.faces[f], solid.vertices[v]).1;
    let side = match element(solid, first.edge).ok()?.convex {
        true => -1.0,
        false => 1.0,
    };
    let mut parts: Vec<Part> = Vec::new();
    let mut item = first;
    loop {
        let e = item.edge;
        if solid.edges[e].seam || !picked.contains(&e) || parts.len() > solid.edges.len() {
            return None;
        }
        let wall = wall_of(e)?;
        if element(solid, e).ok()?.convex != (side < 0.0) || !stands(solid, wall, up) {
            return None;
        }
        let end = end_of(solid, item);
        let at: Vec<EdgeId> = (0..solid.edges.len())
            .filter(|&g| solid.edges[g].start == end || solid.edges[g].end == end)
            .collect();
        let next = *at
            .iter()
            .find(|&&g| g != e && uses(solid, g).iter().any(|u| u.0 == floor))?;
        let post = *at.iter().find(|&&g| g != e && g != next)?;
        let line = matches!(solid.edges[post].curve, Curve::Line(_));
        if at.len() != 3 || !line || out_dir(solid, post, end).distance(up * side) > SAME {
            return None;
        }
        let beyond = wall_of(next)?;
        let (na, nb) = (normal(wall, end), normal(beyond, end));
        let round = na.cross(nb).dot(up);
        let turn = if na.distance(nb) <= SAME {
            Turn::Smooth
        } else if round > SAME && side > 0.0 {
            Turn::Sharp
        } else if round < -SAME
            && [wall, beyond]
                .iter()
                .all(|&f| solid.faces[f].plane().is_some())
        {
            Turn::Mitre
        } else {
            return None;
        };
        if turn != Turn::Smooth && picked.contains(&post) {
            return None;
        }
        parts.push(Part {
            item,
            wall,
            post,
            end,
            turn,
        });
        let fwd = uses(solid, next).iter().find(|u| u.0 == floor)?.1;
        item = Item { edge: next, fwd };
        if start_of(solid, item) != end {
            return None;
        }
        if item == first {
            break;
        }
    }
    Some(FootLoop { floor, side, parts })
}

/// Is `wall` a plane or a cylinder standing square on a face with normal
/// `up`?
fn stands(solid: &Solid, wall: FaceId, up: DVec3) -> bool {
    match &solid.faces[wall].surface {
        Surface::Plane(p) => p.normal().normalize().dot(up).abs() <= SAME,
        Surface::Cylinder(c) => c.frame.z.cross(up).length() <= SAME,
        _ => false,
    }
}

/// The fillet along one part of the loop.
struct Made {
    /// The contacts on the wall and on the floor, along the walk; none on the
    /// floor where the ball turns on the spot.
    top: EdgeId,
    low: Option<EdgeId>,
    surface: Surface,
    reversed: bool,
}

/// An end of the fillet along one part, from the wall to the floor, and its
/// vertex there.
type Section = (Vec<CoEdge>, VertexId);

/// The fillet of radius `r` around `lp`: the new solid and what its new
/// faces are, in the terms of `lp`'s solid.
pub(super) fn sweep(
    solid: &Solid,
    lp: &FootLoop,
    r: f64,
) -> Result<(Solid, Vec<FilletFace>), GeneralError> {
    let up = solid.faces[lp.floor]
        .plane()
        .ok_or(GeneralError::Unsupported(
            "the foot stands on a curved face",
        ))?
        .normal()
        .normalize();
    let side = lp.side;
    let n = lp.parts.len();
    let (before, after) = (|k: usize| (k + n - 1) % n, |k: usize| (k + 1) % n);
    let does_not_fit = || GeneralError::DoesNotFit(lp.faces());
    let rolls: Vec<Roll> = (0..n)
        .map(|k| lp.roll(solid, k, r))
        .collect::<Option<_>>()
        .ok_or_else(does_not_fit)?;
    let mut out = solid.clone();
    // The wall's outward normal at a vertex of the loop.
    let normal = |k: usize, v: VertexId| foot(&solid.faces[lp.parts[k].wall], solid.vertices[v]).1;
    let place = |k: usize| solid.vertices[lp.parts[k].end];
    // Where the ball touches each post.
    let mut high = Vec::new();
    for (k, part) in lp.parts.iter().enumerate() {
        let v = out.add_vertex(place(k) + up * (side * r));
        let at_start = solid.edges[part.post].start == part.end;
        shorten(&mut out, part.post, at_start, v).map_err(|_| does_not_fit())?;
        high.push(v);
    }
    // The section at the end of part `k` against a wall with normal `n`, down
    // to the floor, there to the vertex `low` if it is known.
    let section = |out: &mut Solid, k: usize, n: DVec3, low: Option<VertexId>| -> Section {
        let centre = place(k) + (up + n) * (side * r);
        let low = low.unwrap_or_else(|| out.add_vertex(centre - up * (side * r)));
        let arc = Curve::Circle(Circle {
            center: centre,
            x: n * -side,
            y: up * -side,
            radius: r,
        });
        let e = out.add_edge(arc, [0.0, FRAC_PI_2], high[k], low, false);
        (vec![CoEdge::fwd(e)], low)
    };
    // Where the ball turns on the spot, both ends of the part are there.
    let poles: Vec<Option<VertexId>> = (0..n)
        .map(|k| {
            let end = lp.parts[k].end;
            (rolls[k] == Roll::Turn)
                .then(|| out.add_vertex(solid.vertices[end] + normal(k, end) * (side * r)))
        })
        .collect();
    let mut last: Vec<Option<Section>> = vec![None; n];
    let mut first: Vec<Option<Section>> = vec![None; n];
    let mut run_offs: Vec<Option<RunOff>> = vec![None; n];
    for k in 0..n {
        let (next, end) = (after(k), lp.parts[k].end);
        if rolls[k] == Roll::Cut {
            let start = lp.parts[before(k)].end;
            let Ok(Path::Arc { circle, .. }) =
                element(solid, lp.parts[k].item.edge).map(|e| e.path)
            else {
                return Err(does_not_fit());
            };
            let made = run_off(
                &mut out,
                &circle,
                up,
                [normal(k, start), normal(k, end)],
                r,
                [high[before(k)], high[k]],
            )
            .ok_or_else(does_not_fit)?;
            let to_floor = CoEdge::fwd(made.mitre);
            last[before(k)] = Some((vec![CoEdge::fwd(made.up), to_floor], made.low));
            first[next] = Some((vec![CoEdge::rev(made.down), to_floor], made.low));
            run_offs[k] = Some(made);
            continue;
        }
        if rolls[next] == Roll::Cut {
            continue;
        }
        let (na, nb) = (normal(k, end), normal(next, end));
        let made = match lp.parts[k].turn {
            Turn::Sharp => {
                first[next] = Some(section(&mut out, k, nb, None));
                last[k] = Some(section(&mut out, k, na, None));
                continue;
            }
            Turn::Smooth => section(&mut out, k, na, poles[k].or(poles[next])),
            Turn::Mitre => {
                // Where both contacts on the floor are: the same way from both
                // walls. The mitre is the section drawn out to it.
                let to = (na + nb) / (1.0 + na.dot(nb));
                let low = out.add_vertex(place(k) + to * (side * r));
                let arc = Curve::Ellipse(Ellipse {
                    center: place(k) + (up + to) * (side * r),
                    x: to.normalize() * -side,
                    y: up * -side,
                    a: to.length() * r,
                    b: r,
                });
                let mitre = out.add_edge(arc, [0.0, FRAC_PI_2], high[k], low, false);
                (vec![CoEdge::fwd(mitre)], low)
            }
        };
        first[next] = Some(made.clone());
        last[k] = Some(made);
    }
    let mut made: Vec<Option<Made>> = Vec::new();
    for (k, part) in lp.parts.iter().enumerate() {
        let (Some(first), Some(last)) = (&first[k], &last[k]) else {
            made.push(None);
            continue;
        };
        let refused = || GeneralError::DoesNotFit(vec![part.wall, lp.floor]);
        let from = normal(k, start_of(solid, part.item));
        let low_ends = [first.1, last.1].map(|v| out.vertices[v]);
        let lines =
            contacts(solid, part, (from, up, side), r, rolls[k], low_ends).ok_or_else(refused)?;
        if !stays_on(solid, part.wall, &lines.top, lines.range) {
            return Err(refused());
        }
        let top = out.add_edge(lines.top, lines.range, high[before(k)], high[k], false);
        let low = match lines.low {
            Some((curve, range)) => {
                if !stays_on(solid, lp.floor, &curve, range) {
                    return Err(refused());
                }
                Some(out.add_edge(curve, range, first.1, last.1, false))
            }
            None => None,
        };
        made.push(Some(Made {
            top,
            low,
            surface: lines.surface,
            reversed: lines.reversed,
        }));
    }
    let low: Vec<EdgeId> = made.iter().flatten().filter_map(|m| m.low).collect();
    let touched: Vec<EdgeId> = (0..n)
        .filter(|&k| rolls[k] != Roll::Cut)
        .map(|k| lp.parts[k].item.edge)
        .collect();
    if !keeps_clear(solid, &touched, &out, &low, r) {
        return Err(does_not_fit());
    }
    // The circles around the sharp corners, on the floor.
    let mut turns: Vec<Option<EdgeId>> = vec![None; n];
    for (k, part) in lp.parts.iter().enumerate() {
        let next = after(k);
        let (Turn::Sharp, Some(from), Some(to)) = (part.turn, &last[k], &first[next]) else {
            continue;
        };
        let (a, b) = (normal(k, part.end), normal(next, part.end));
        let circle = Circle {
            center: place(k),
            x: a,
            y: up.cross(a),
            radius: r,
        };
        let angle = a.cross(b).dot(up).atan2(a.dot(b));
        let curve = Curve::Circle(circle);
        turns[k] = Some(out.add_edge(curve, [0.0, angle], from.1, to.1, false));
    }
    // The walls end at the upper contacts, the floor at the lower ones.
    for (k, part) in lp.parts.iter().enumerate() {
        let new = match (&made[k], &run_offs[k]) {
            (Some(m), _) => vec![CoEdge::fwd(m.top)],
            (None, Some(x)) => vec![CoEdge::fwd(x.up), CoEdge::fwd(x.down)],
            (None, None) => return Err(does_not_fit()),
        };
        for l in &mut out.faces[part.wall].loops {
            if let Some(i) = l.iter().position(|ce| ce.edge == part.item.edge) {
                l.splice(i..=i, new.iter().copied());
            }
        }
    }
    let mut rim = Vec::new();
    for k in (0..n).rev() {
        let low = made[k].as_ref().and_then(|m| m.low);
        rim.extend(low.map(CoEdge::rev));
        rim.extend(turns[before(k)].map(CoEdge::rev));
    }
    let edges = lp.edges();
    let on_floor = out.faces[lp.floor]
        .loops
        .iter_mut()
        .find(|l| l.iter().any(|ce| ce.edge == edges[0]))
        .ok_or(GeneralError::Unsupported(
            "the foot is not a loop of its floor",
        ))?;
    *on_floor = rim;
    // The new faces.
    let mut new = Vec::new();
    let mut origins = Vec::new();
    for (k, m) in made.into_iter().enumerate() {
        let (Some(m), Some(first), Some(last)) = (m, &first[k], &last[k]) else {
            continue;
        };
        let mut lp_k: Vec<CoEdge> = m.low.map(CoEdge::fwd).into_iter().collect();
        lp_k.extend(last.0.iter().rev().map(|ce| CoEdge {
            reversed: !ce.reversed,
            ..*ce
        }));
        lp_k.push(CoEdge::rev(m.top));
        lp_k.extend(&first.0);
        new.push(out.add_face(m.surface, m.reversed, vec![lp_k]));
        // An edge without a fillet of its own belongs to the one before.
        let next = after(k);
        let merged = (rolls[next] == Roll::Cut).then(|| edges[next]);
        origins.push(FilletFace::Fillet {
            edge: edges[k],
            merged: merged.into_iter().collect(),
        });
    }
    for (k, turn) in turns.iter().enumerate() {
        let Some(turn) = *turn else { continue };
        let part = &lp.parts[k];
        let next = (k + 1) % n;
        let middle = normal(k, part.end) + normal(next, part.end);
        let surface = horn(solid.vertices[part.end], up, -middle.normalize(), r).ok_or(
            GeneralError::Unsupported("the corner patch could not be fitted"),
        )?;
        let (Some(from), Some(to)) = (&last[k], &first[next]) else {
            continue;
        };
        let lp_k = vec![from.0[0], CoEdge::fwd(turn), CoEdge::rev(to.0[0].edge)];
        new.push(out.add_face(surface, true, vec![lp_k]));
        origins.push(FilletFace::Corner { vertex: part.end });
    }
    let shell = out
        .shells
        .iter()
        .position(|s| s.faces.contains(&lp.floor))
        .unwrap_or(0);
    out.shells[shell].faces.extend(&new);
    drop_edges(&mut out, &edges);
    check_solid(&out).map_err(GeneralError::Invalid)?;
    Ok((out, origins))
}

/// The contacts of the ball along one part, over its walk, and the surface
/// between them.
struct Contacts {
    top: Curve,
    range: [f64; 2],
    low: Option<(Curve, [f64; 2])>,
    surface: Surface,
    /// The surface's normal leaves the ball: that of the face at a foot is the
    /// other.
    reversed: bool,
}

/// Whether the contacts `low` on the floor of the filleted solid `out` are
/// nowhere nearer to the edges `foot` than the radius: between walls that stand too
/// close together the ball does not get down to the floor.
fn keeps_clear(solid: &Solid, foot: &[EdgeId], out: &Solid, low: &[EdgeId], r: f64) -> bool {
    let feet: Vec<_> = foot.iter().map(|&e| &solid.edges[e]).collect();
    low.iter().all(|&e| {
        let edge = &out.edges[e];
        (0..=SAMPLES).all(|i| {
            let p = edge.eval(edge.t0 + (edge.t1 - edge.t0) * i as f64 / SAMPLES as f64);
            feet.iter().all(|f| {
                let near = f.eval(f.curve.project_in(p, f.t0, f.t1));
                near.distance(p) >= r - tol::LINEAR
            })
        })
    })
}

/// `from`: the wall's outward normal at the start, with the floor's and the
/// side of the loop; `low`: where the contact on the floor starts and ends.
/// `None` where the ball has no room between two hollow corners.
fn contacts(
    solid: &Solid,
    part: &Part,
    (from, up, side): (DVec3, DVec3, f64),
    r: f64,
    roll: Roll,
    low: [DVec3; 2],
) -> Option<Contacts> {
    let edge = &solid.edges[part.item.edge];
    let p = solid.vertices[start_of(solid, part.item)];
    // The direction of the walk.
    let dir = up.cross(from) * side;
    let span = edge.t1 - edge.t0;
    let Path::Arc { circle, .. } = element(solid, part.item.edge).ok()?.path else {
        let line = |origin: DVec3| Curve::Line(Line { origin, dir });
        let length = solid.vertices[part.end].distance(p);
        let below = (low[1] - low[0]).dot(dir);
        if below <= tol::LINEAR {
            return None;
        }
        return Some(Contacts {
            top: line(p + up * (side * r)),
            range: [0.0, length],
            low: Some((line(low[0]), [0.0, below])),
            surface: Surface::Cylinder(Cylinder {
                frame: Frame {
                    origin: p + (up + from) * (side * r),
                    x: from,
                    y: dir.cross(from),
                    z: dir,
                },
                radius: r,
            }),
            reversed: side > 0.0,
        });
    };
    let radial = (p - circle.center) / circle.radius;
    let along = |center: DVec3, radius: f64| {
        Curve::Circle(Circle {
            center,
            x: radial,
            y: dir,
            radius,
        })
    };
    let major = circle.radius + side * from.dot(radial).signum() * r;
    let frame = Frame {
        origin: circle.center + up * (side * r),
        x: radial,
        y: dir,
        z: radial.cross(dir),
    };
    let (surface, outward) = match roll {
        Roll::Turn => (ball(&frame, up * side, span, r), true),
        Roll::Close => ring(&frame, up * side, [circle.radius, major], r)?,
        _ => {
            let minor = r;
            let torus = Torus {
                frame,
                major,
                minor,
            };
            (Surface::Torus(torus), true)
        }
    };
    Some(Contacts {
        top: along(frame.origin, circle.radius),
        range: [0.0, span],
        low: (roll != Roll::Turn).then(|| (along(circle.center, major), [0.0, span])),
        surface,
        reversed: outward == (side > 0.0),
    })
}

/// Does `curve` stay on face `f` between its ends?
fn stays_on(solid: &Solid, f: FaceId, curve: &Curve, range: [f64; 2]) -> bool {
    let Ok(grid) = FaceGrid::new(solid, f) else {
        return false;
    };
    (1..SAMPLES).all(|i| {
        let t = range[0] + (range[1] - range[0]) * i as f64 / SAMPLES as f64;
        grid.contains(grid.uv_of(curve.eval(t)))
    })
}

/// The surface of a ball of radius `r` rolling around the line through `p`
/// along `up` while it touches the plane square to it in `p`: closed in `u`
/// from the direction `x`, in `v` from the pole on the line down to the
/// plane.
fn horn(p: DVec3, up: DVec3, x: DVec3, r: f64) -> Option<Surface> {
    let y = up.cross(x);
    let point = |uv: DVec2| {
        let e = x * uv.x.cos() + y * uv.x.sin();
        let (s, c) = uv.y.sin_cos();
        p + (up + e) * r - (e * c + up * s) * r
    };
    let target = FitTarget {
        point: &point,
        weight: None,
    };
    // Degree 5: few spans reach the tolerance, and the checks of the solid
    // take time by the span.
    let around = KnotSpace::uniform(5, -PI, TAU - PI, 24, true).ok()?;
    let down = KnotSpace::uniform(5, 0.0, FRAC_PI_2, 5, false).ok()?;
    let fit = BsplineSurface::approximate(&target, around, down, OFFSET_TOLERANCE).ok()?;
    Some(Surface::Bspline(Arc::new(fit.surface)))
}
