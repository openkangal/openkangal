// SPDX-License-Identifier: AGPL-3.0-or-later
//! Free corners of a sheet, rounded or cut (docs/design/sheetmetal-steps.md,
//! "Corners"): on the records, so the folded sheet, the flat pattern and the
//! checks all have them.

use super::flat::{in_outline, map_cut, same_cut};
use super::wall::{relief_of, RELIEF_SRC};
use super::{outward, Iso2, SheetError, SheetPart, Wall};
use crate::brep::Solid;
use crate::profile::{contains, Loop, LoopKind, Region, Seg};
use glam::DVec2;
use std::collections::{BTreeSet, HashMap};

/// The `src` of edges that later steps put into a wall's outlines: the
/// number behind it is the caller's ([`corner_of`]). Below them are the edges
/// of the wall's own profile, above them those of corner reliefs.
pub const CORNER_SRC: usize = 1 << (usize::BITS - 3);

/// The caller's number of an edge that a later step made.
pub fn corner_of(src: usize) -> Option<usize> {
    (CORNER_SRC..RELIEF_SRC)
        .contains(&src)
        .then(|| src - CORNER_SRC)
}

/// Edges that turn less than this are no corner, radians.
const STRAIGHT: f64 = std::f64::consts::PI / 180.0;

/// What is left of a corner that was made smaller to fit.
const FITS: f64 = 0.999;

/// A corner between two straight edges that ends at no bend and no relief.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Corner {
    pub wall: usize,
    /// Of a cutout of the wall; `None`: of its own outline or a hole of it.
    pub cut: Option<usize>,
    /// 0: the outer loop; k: hole k - 1.
    pub ring: usize,
    /// The corner is the start of this edge.
    pub at: usize,
    /// In the plane coordinates of the wall.
    pub point: DVec2,
    /// The sheet lies around it, not in it.
    pub hollow: bool,
    /// Between its two edges, in (0, pi).
    pub angle: f64,
    /// How much of the edge before and of the edge after is free.
    pub room: [f64; 2],
    /// That edge is free up to its other end, so a corner there shares it.
    pub shared: [bool; 2],
    /// The `src` of the edge before it.
    pub before: usize,
}

impl Corner {
    /// Does it lie on an opening?
    pub fn on_opening(&self) -> bool {
        self.cut.is_some() || self.ring > 0
    }
}

/// What a corner becomes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CornerShape {
    /// An arc of this radius, tangent to both edges.
    Round(f64),
    /// A straight cut: so much off the edge before and the edge after.
    Cut(f64, f64),
}

impl CornerShape {
    fn validate(self) -> Result<(), SheetError> {
        let good = |v: f64| v.is_finite() && v > crate::tol::LINEAR;
        let ok = match self {
            CornerShape::Round(r) => good(r),
            CornerShape::Cut(a, c) => good(a) && good(c),
        };
        match ok {
            true => Ok(()),
            false => Err(SheetError::BadValue(
                "the size of a corner must be greater than 0",
            )),
        }
    }

    /// What it takes from the two edges of a corner of `angle`.
    pub fn takes(self, angle: f64) -> [f64; 2] {
        match self {
            CornerShape::Round(r) => [r / (angle / 2.0).tan(); 2],
            CornerShape::Cut(a, c) => [a, c],
        }
    }

    fn scaled(self, f: f64) -> CornerShape {
        match self {
            CornerShape::Round(r) => CornerShape::Round(r * f),
            CornerShape::Cut(a, c) => CornerShape::Cut(a * f, c * f),
        }
    }
}

/// Where bends stand on the edges of wall `w`: the edge and the stretch of
/// it, in the plane coordinates of the wall, as its outline runs.
pub(super) fn feet(part: &SheetPart, isos: &[Iso2], w: usize) -> Vec<(usize, [DVec2; 2])> {
    let mut out = Vec::new();
    for b in &part.bends {
        let [pa, pb] = b.edge_points;
        if b.parent == w {
            out.push((b.edge, [pa, pb]));
        }
        if b.child == w {
            let o = outward(pa, pb) * b.allowance();
            let back = isos[b.parent].then(&isos[w].inverse());
            // The outline of the new wall runs against that of its support.
            out.push((b.child_edge, [pb + o, pa + o].map(|p| back.apply(p))));
        }
    }
    out
}

/// Is the flat point in a wall or in the strip of a bend?
fn on_sheet(part: &SheetPart, isos: &[Iso2], flat: DVec2) -> bool {
    let in_wall = |(wall, iso): (&Wall, &Iso2)| {
        in_outline(&wall.region.outer.outline(), &[], iso.invert(flat))
    };
    part.walls.iter().zip(isos).any(in_wall)
        || (0..part.bends.len()).any(|i| {
            let iso = &isos[part.bends[i].parent];
            in_outline(&part.strip(i).outer.outline(), &[], iso.invert(flat))
        })
}

/// The corners of a closed outline between straight edges: where they start,
/// their angle, and whether the outline turns to the left there.
fn turns(l: &Loop) -> Vec<(usize, f64, bool)> {
    if l.kind != LoopKind::Chain {
        return Vec::new();
    }
    let n = l.points.len();
    let mut out = Vec::new();
    for i in 0..n {
        let h = (i + n - 1) % n;
        if l.segs[h] != Seg::Line || l.segs[i] != Seg::Line {
            continue;
        }
        if relief_of(l.src[h]).is_some() || relief_of(l.src[i]).is_some() {
            continue;
        }
        let (u, v) = (
            l.points[h] - l.points[i],
            l.points[(i + 1) % n] - l.points[i],
        );
        let angle = u.perp_dot(v).abs().atan2(u.dot(v));
        if angle > STRAIGHT && std::f64::consts::PI - angle > STRAIGHT {
            out.push((i, angle, u.perp_dot(v) < 0.0));
        }
    }
    out
}

/// Every free corner of the walls and of their openings.
pub fn free_corners(part: &SheetPart) -> Vec<Corner> {
    if part.validate().is_err() {
        return Vec::new();
    }
    let isos = part.flat_maps();
    let mut out = Vec::new();
    for (w, wall) in part.walls.iter().enumerate() {
        let feet = feet(part, &isos, w);
        let cuts: Vec<Vec<DVec2>> = wall.cuts.iter().map(|c| c.region.outer.outline()).collect();
        let own = std::iter::once(&wall.region.outer).chain(&wall.region.holes);
        let own = own.enumerate().map(|(ring, l)| (None, ring, l));
        let opened = wall.cuts.iter().enumerate();
        let opened = opened.map(|(k, c)| (Some(k), 0, &c.region.outer));
        for (cut, ring, l) in own.chain(opened) {
            let n = l.points.len();
            // The sheet lies on the left of its outer outline, on the right
            // of a hole's when that runs to the left too.
            let left = l.exact_area() > 0.0;
            let outside = cut.is_some() || ring > 0;
            for (at, angle, turns_left) in turns(l) {
                let p = l.points[at];
                let gone = |k: usize, r: &Vec<DVec2>| cut != Some(k) && !in_clear(r, p);
                if cuts.iter().enumerate().any(|(k, r)| gone(k, r)) {
                    continue;
                }
                if cut.is_some() && !on_sheet(part, &isos, isos[w].apply(p)) {
                    continue;
                }
                let h = (at + n - 1) % n;
                let ends = [l.points[h], l.points[(at + 1) % n]];
                let mut room = ends.map(|q| q.distance(p));
                let mut shared = [true; 2];
                if cut.is_none() && ring == 0 {
                    for (side, edge) in [h, at].into_iter().enumerate() {
                        for (_, foot) in feet.iter().filter(|f| f.0 == edge) {
                            let near = foot[0].distance(p).min(foot[1].distance(p));
                            room[side] = room[side].min(near);
                            shared[side] = false;
                        }
                    }
                }
                if room[0].min(room[1]) <= crate::tol::LINEAR {
                    continue;
                }
                out.push(Corner {
                    wall: w,
                    cut,
                    ring,
                    at,
                    point: p,
                    hollow: (turns_left == left) == outside,
                    angle,
                    room,
                    shared,
                    before: l.src[h],
                });
            }
        }
    }
    // An opening over bends is one outline kept by several walls: its corner is
    // free only if it is so in all of them.
    let laid = |w: usize, k: usize| map_cut(&part.walls[w].cuts[k], &isos[w]);
    let everywhere = |c: &Corner| {
        let Some(k) = c.cut else { return true };
        let (own, at) = (laid(c.wall, k), isos[c.wall].apply(c.point));
        let there = |o: &&Corner| {
            let near = isos[o.wall].apply(o.point).distance(at) <= crate::tol::LINEAR;
            near && o
                .cut
                .is_some_and(|j| part.walls[o.wall].cuts[j].tag == own.tag)
        };
        let shares = part.walls.iter().enumerate().flat_map(|(w, wall)| {
            let of_tag = (0..wall.cuts.len()).filter(|j| wall.cuts[*j].tag == own.tag);
            of_tag.map(move |j| (w, j)).collect::<Vec<_>>()
        });
        let kept = shares
            .filter(|(w, j)| same_cut(&laid(*w, *j), &own))
            .count();
        out.iter().filter(there).count() == kept
    };
    out.iter().filter(|c| everywhere(c)).copied().collect()
}

/// Is `p` outside of the closed outline and off it?
fn in_clear(ring: &[DVec2], p: DVec2) -> bool {
    !contains(ring, p) && !in_outline(ring, &[], p)
}

/// A sheet after a step on its records.
#[derive(Clone, Debug)]
pub struct Cornered {
    pub part: SheetPart,
    pub solid: Solid,
    /// How many corners were made smaller than asked.
    pub smaller: usize,
}

const TOO_LARGE: SheetError =
    SheetError::Refused("a corner takes more than its edge has; make it smaller or take what fits");

/// Gives each of `corners` (of [`free_corners`] of the same part) the shape.
/// The number beside a corner is the `src` of its new edge. With `fit` a
/// corner too large for its edges becomes as large as they allow, else it is
/// refused.
pub fn shape_corners(
    part: &SheetPart,
    corners: &[(Corner, usize)],
    shape: CornerShape,
    fit: bool,
) -> Result<Cornered, SheetError> {
    part.validate()?;
    shape.validate()?;
    let mut out = part.clone();
    let mut smaller = BTreeSet::new();
    let mut loops: HashMap<(usize, Option<usize>, usize), Vec<&(Corner, usize)>> = HashMap::new();
    for c in corners {
        let key = (c.0.wall, c.0.cut, c.0.ring);
        loops.entry(key).or_default().push(c);
    }
    for ((w, cut, ring), own) in loops {
        let wall = out.walls.get_mut(w).ok_or(SheetError::UnknownWall(w))?;
        let tag = cut.and_then(|k| wall.cuts.get(k)).map(|c| c.tag);
        let region: &mut Region = match cut {
            Some(k) => {
                let held = wall.cuts.get_mut(k);
                &mut held.ok_or(SheetError::UnknownWall(w))?.region
            }
            None => &mut wall.region,
        };
        let l = match ring {
            0 => &mut region.outer,
            k => {
                let held = region.holes.get_mut(k - 1);
                held.ok_or(SheetError::UnknownWall(w))?
            }
        };
        let (made, moved, less) = shaped(l, &own, shape, fit)?;
        *l = made;
        // An opening over bends is kept by every wall it meets, and told once.
        smaller.extend(less.into_iter().map(|src| (tag, src)));
        if cut.is_none() && ring == 0 {
            for b in &mut out.bends {
                if b.parent == w {
                    b.edge = moved[b.edge];
                }
                if b.child == w {
                    b.child_edge = moved[b.child_edge];
                }
            }
        }
    }
    let solid = out.solid()?;
    Ok(Cornered {
        part: out,
        solid,
        smaller: smaller.len(),
    })
}

/// `l` with the corners shaped, where each of its edges is now, and the `src`
/// of the corners that were made smaller.
fn shaped(
    l: &Loop,
    corners: &[&(Corner, usize)],
    shape: CornerShape,
    fit: bool,
) -> Result<(Loop, Vec<usize>, Vec<usize>), SheetError> {
    let n = l.points.len();
    let at = |i: usize| corners.iter().find(|c| c.0.at == i);
    let mut points = Vec::new();
    let mut segs = Vec::new();
    let mut src = Vec::new();
    let mut moved = Vec::with_capacity(n);
    let mut smaller = Vec::new();
    for i in 0..n {
        let Some((c, own)) = at(i) else {
            moved.push(points.len());
            points.push(l.points[i]);
            segs.push(l.segs[i].clone());
            src.push(l.src[i]);
            continue;
        };
        let takes = shape.takes(c.angle);
        // The corner at the other end of an edge takes its part of it.
        let others = [
            at((i + n - 1) % n)
                .filter(|_| c.shared[0])
                .map(|o| shape.takes(o.0.angle)[1]),
            at((i + 1) % n)
                .filter(|_| c.shared[1])
                .map(|o| shape.takes(o.0.angle)[0]),
        ];
        let part = |k: usize| c.room[k] / (takes[k] + others[k].unwrap_or(0.0));
        let share = part(0).min(part(1));
        let own_shape = match share > 1.0 + 1e-9 {
            true => shape,
            false if fit => {
                smaller.push(*own);
                shape.scaled(share.min(1.0) * FITS)
            }
            false => return Err(TOO_LARGE),
        };
        let takes = own_shape.takes(c.angle);
        let p = l.points[i];
        let u = (l.points[(i + n - 1) % n] - p).normalize();
        let v = (l.points[(i + 1) % n] - p).normalize();
        points.push(p + u * takes[0]);
        segs.push(match own_shape {
            CornerShape::Round(radius) => Seg::Arc {
                center: p + (u + v).normalize() * (radius / (c.angle / 2.0).sin()),
                radius,
                ccw: u.perp_dot(v) < 0.0,
            },
            CornerShape::Cut(..) => Seg::Line,
        });
        src.push(*own);
        moved.push(points.len());
        points.push(p + v * takes[1]);
        segs.push(l.segs[i].clone());
        src.push(l.src[i]);
    }
    let made = Loop {
        points,
        kind: LoopKind::Chain,
        src,
        segs,
    };
    Ok((made, moved, smaller))
}
