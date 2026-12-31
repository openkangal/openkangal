// SPDX-License-Identifier: AGPL-3.0-or-later
//! The other half of a sheet (docs/design/sheetmetal-steps.md, "Mirror"):
//! the image of every wall and bend in a plane, as records. Walls that the
//! plane meets square become one with their image, and a bend that runs up to
//! the plane becomes one bend of both halves.
//!
//! The image of a wall with the plane `o, x, y` has the plane `Mo, Mx, -My`:
//! its normal is the image of the normal, so the sheet lies on the same side
//! of it and every bend keeps its side. Plane coordinates `(u, v)` become
//! `(u, -v)`, so outlines are run through the other way round.

use super::corners::{feet, CORNER_SRC};
use super::cutout::map_to;
use super::flat::same_cut;
use super::marks::marks_of_both;
use super::outline::edge_under;
use super::stamp::both_halves;
use super::wall::{relief_of, RELIEF_SRC};
use super::{Cut, SheetError, SheetPart, Wall};
use crate::brep::Solid;
use crate::geom::Plane;
use crate::profile::{contains, regions, Loop, LoopKind, Region, Seg};
use crate::tol::LINEAR;
use crate::transform::Transform;
use glam::{DVec2, DVec3};

/// A sheet with its image.
#[derive(Clone, Debug)]
pub struct Mirrored {
    pub part: SheetPart,
    pub solid: Solid,
    /// The walls that came after those there were: of which each is the image.
    pub walls: Vec<usize>,
    /// The same of the bends.
    pub bends: Vec<usize>,
    /// Edges of an image that a wall of the first half took over, as wall and
    /// `src` they are the image of: number `k` has the `src`
    /// `CORNER_SRC + first + k`.
    pub edges: Vec<(usize, usize)>,
}

const fn refused(why: &'static str) -> SheetError {
    SheetError::Refused(why)
}

const OPENING: SheetError =
    refused("an opening lies where the image has material; mirror the sheet before it is cut");
const SLANTED: SheetError = refused("a bend meets the mirror plane at a slant");
const APART: SheetError = refused("the two halves do not meet along an edge");

struct Halves<'a> {
    part: &'a SheetPart,
    motion: Transform,
    plane: Plane,
    /// The tags of an image's cut, of its stamp and of its mark are so much higher.
    tags: [usize; 3],
    /// The number of the first image edge taken over.
    first: usize,
    /// Walls the plane goes through or ends at.
    met: Vec<bool>,
    /// Where the image of each wall and bend is kept, if it is one of its own.
    wall_at: Vec<Option<usize>>,
    bend_at: Vec<Option<usize>>,
}

/// `part` with its image in `plane`. The tags of the image of a cut, a stamp and a mark are
/// `tags` higher; `first`: see [`Mirrored::edges`]. The first wall has to meet the
/// plane.
pub fn mirror_sheet(
    part: &SheetPart,
    plane: &Plane,
    tags: [usize; 3],
    first: usize,
) -> Result<Mirrored, SheetError> {
    part.validate()?;
    let met = met(part, plane)?;
    let number = |own: Vec<bool>| {
        let mut next = own.len();
        let place = |joined: bool| {
            (!joined).then(|| {
                next += 1;
                next - 1
            })
        };
        own.into_iter().map(place).collect::<Vec<_>>()
    };
    let joined = |b: &super::BendRecord| met[b.parent] && met[b.child];
    let bend_at = number(part.bends.iter().map(joined).collect());
    let halves = Halves {
        part,
        motion: Transform::mirror(plane),
        plane: *plane,
        tags,
        first,
        wall_at: number(met.clone()),
        bend_at,
        met,
    };
    halves.made()
}

/// Which walls the plane meets, all of them square and all hanging together
/// from the first one; the others lie on one side of it.
fn met(part: &SheetPart, plane: &Plane) -> Result<Vec<bool>, SheetError> {
    let n = plane.normal();
    let mut met = Vec::new();
    let mut side = 0.0;
    for wall in &part.walls {
        let heights = [part.offset, part.offset + part.params.thickness];
        let ring = wall.region.outer.outline();
        let off = heights.iter().flat_map(|h| {
            let far = move |p: &DVec2| (wall.plane.point(*p, *h) - plane.origin).dot(n);
            ring.iter().map(far)
        });
        let start = (f64::INFINITY, f64::NEG_INFINITY);
        let (lo, hi) = off.fold(start, |a, d| (a.0.min(d), a.1.max(d)));
        let square = wall.plane.normal().dot(n).abs() < 1e-9;
        let through = lo < -LINEAR && hi > LINEAR;
        if through && !square {
            return Err(refused("the mirror plane goes through a wall at a slant"));
        }
        let here = square && lo <= LINEAR && hi >= -LINEAR;
        met.push(here);
        if !here {
            let own = if hi > LINEAR { 1.0 } else { -1.0 };
            if side * own < 0.0 {
                return Err(refused(
                    "the sheet has walls on both sides of the mirror plane",
                ));
            }
            side = own;
        }
    }
    if !met[0] {
        return Err(refused("the first wall has to reach the mirror plane"));
    }
    for b in &part.bends {
        if met[b.child] && !met[b.parent] {
            return Err(refused("the sheet and its image would close to a ring"));
        }
        if met[b.child] && b.axis_dir.cross(n).length() > 1e-9 {
            return Err(SLANTED);
        }
    }
    Ok(met)
}

impl Halves<'_> {
    fn off(&self, p: DVec3) -> f64 {
        (p - self.plane.origin).dot(self.plane.normal())
    }

    /// The plane of the image of `plane`.
    fn image(&self, plane: &Plane) -> Plane {
        Plane {
            origin: self.motion.point(plane.origin),
            x: self.motion.vector(plane.x),
            y: -self.motion.vector(plane.y),
        }
    }

    /// The image of a point of wall `w` in the plane coordinates of `w`.
    fn across(&self, w: usize, p: DVec2) -> DVec2 {
        let plane = &self.part.walls[w].plane;
        plane.project(self.motion.point(plane.point(p, 0.0)))
    }

    /// The source of the image of an edge with the source `src`.
    fn image_src(&self, src: usize) -> usize {
        match relief_of(src) {
            Some((bend, end, piece)) => {
                let (bend, end) = match self.bend_at.get(bend) {
                    Some(Some(own)) => (*own, end),
                    // One bend of both halves: its other end.
                    _ => (bend, 1 - end),
                };
                RELIEF_SRC + 8 * bend + 4 * end + piece
            }
            None => src,
        }
    }

    fn made(&self) -> Result<Mirrored, SheetError> {
        let part = self.part;
        let mut out = part.clone();
        let mut edges = Vec::new();
        let mut walls = Vec::new();
        for (w, wall) in part.walls.iter().enumerate() {
            if self.met[w] {
                out.walls[w] = self.joined(w, &mut edges)?;
                continue;
            }
            let mut region = flip_region(&wall.region);
            for s in &mut region.outer.src {
                *s = self.image_src(*s);
            }
            let cut = |c: &Cut| Cut {
                tag: c.tag + self.tags[0],
                region: flip_region(&c.region),
            };
            walls.push(w);
            out.walls.push(Wall {
                plane: self.image(&wall.plane),
                region,
                cuts: wall.cuts.iter().map(cut).collect(),
                stamps: wall
                    .stamps
                    .iter()
                    .map(|s| {
                        let image = s.map(&|p| DVec2::new(p.x, -p.y), true);
                        image.tagged(s.tag + self.tags[1])
                    })
                    .collect(),
                marks: wall
                    .marks
                    .iter()
                    .map(|m| super::Mark {
                        tag: m.tag + self.tags[2],
                        ..m.map(&|p| DVec2::new(p.x, -p.y), true)
                    })
                    .collect(),
            });
        }
        let bends = self.bends(&mut out)?;
        let solid = out.solid()?;
        if solid.lumps.len() > 1 {
            return Err(APART);
        }
        Ok(Mirrored {
            part: out,
            solid,
            walls,
            bends,
            edges,
        })
    }

    /// Wall `w` and its image as one wall.
    fn joined(&self, w: usize, edges: &mut Vec<(usize, usize)>) -> Result<Wall, SheetError> {
        let wall = &self.part.walls[w];
        let from = self.image(&wall.plane);
        let mut taken = |l: &Loop| {
            let mut l = map_to(&flip(l), &from, &wall.plane);
            for s in &mut l.src {
                if relief_of(*s).is_some() {
                    *s = self.image_src(*s);
                } else {
                    edges.push((w, *s));
                    *s = CORNER_SRC + self.first + edges.len() - 1;
                }
            }
            l
        };
        let own = &wall.region.outer;
        let other = taken(own);
        let whole = regions(&[own.clone(), other.clone()]);
        let Ok([whole]) = <[Region; 1]>::try_from(whole) else {
            return Err(APART);
        };
        let mut region = whole;
        self.straighten(w, &mut region.outer);
        // Openings: those of each half, and one where both have the same.
        let rings: Vec<Cut> = (wall.region.holes.iter())
            .map(|h| Cut {
                tag: 0,
                region: alone(h.clone()),
            })
            .collect();
        let images: Vec<Cut> = (wall.region.holes.iter())
            .map(|h| Cut {
                tag: 0,
                region: alone(taken(h)),
            })
            .collect();
        let holes = self.openings(w, &other, rings, images)?;
        region
            .holes
            .extend(holes.into_iter().map(|c| c.region.outer));
        let image = |c: &Cut| {
            let turned = |l: &Loop| map_to(&flip(l), &from, &wall.plane);
            Cut {
                tag: c.tag + self.tags[0],
                region: Region {
                    outer: turned(&c.region.outer),
                    holes: c.region.holes.iter().map(turned).collect(),
                },
            }
        };
        let images = wall.cuts.iter().map(image).collect();
        Ok(Wall {
            plane: wall.plane,
            region,
            cuts: self.openings(w, &other, wall.cuts.clone(), images)?,
            stamps: {
                let image = |s: &super::Stamp| {
                    let own = s.map(&|p| self.across(w, p), true);
                    own.tagged(s.tag + self.tags[1])
                };
                both_halves(&wall.stamps, wall.stamps.iter().map(image).collect())
            },
            marks: {
                let image = |m: &super::Mark| super::Mark {
                    tag: m.tag + self.tags[2],
                    ..m.map(&|p| self.across(w, p), true)
                };
                marks_of_both(&wall.marks, wall.marks.iter().map(image).collect())
            },
        })
    }

    /// The openings of both halves of wall `w`; refused where the other
    /// half, with the outline `other`, would close one.
    fn openings(
        &self,
        w: usize,
        other: &Loop,
        own: Vec<Cut>,
        images: Vec<Cut>,
    ) -> Result<Vec<Cut>, SheetError> {
        let plane = &self.part.walls[w].plane;
        let cover = other.outline();
        for c in &own {
            if images.iter().any(|i| same_cut(c, i)) {
                continue;
            }
            let ring = c.region.outer.outline();
            let off: Vec<f64> = ring
                .iter()
                .map(|p| self.off(plane.point(*p, 0.0)))
                .collect();
            let across = off.iter().any(|d| *d > LINEAR) && off.iter().any(|d| *d < -LINEAR);
            let covered = |(p, d): (&DVec2, &f64)| d.abs() > LINEAR && contains(&cover, *p);
            if across || ring.iter().zip(&off).any(covered) {
                return Err(OPENING);
            }
        }
        let new = |i: &Cut| !own.iter().any(|c| same_cut(c, i));
        let images: Vec<Cut> = images.into_iter().filter(new).collect();
        Ok(own.into_iter().chain(images).collect())
    }

    /// Two edges in line that meet at the mirror plane are one.
    fn straighten(&self, w: usize, l: &mut Loop) {
        if l.kind != LoopKind::Chain {
            return;
        }
        let plane = &self.part.walls[w].plane;
        loop {
            let n = l.points.len();
            let found = (0..n).find(|&i| {
                let h = (i + n - 1) % n;
                let (a, b, c) = (l.points[h], l.points[i], l.points[(i + 1) % n]);
                let (u, v) = (b - a, c - b);
                n > 3
                    && l.segs[h] == Seg::Line
                    && l.segs[i] == Seg::Line
                    && self.off(plane.point(b, 0.0)).abs() <= LINEAR
                    && u.dot(v) > 0.0
                    && u.perp_dot(v).abs() <= LINEAR * u.length().max(v.length())
            });
            let Some(i) = found else { return };
            let h = (i + n - 1) % n;
            // Named by the first half.
            let image = |s: usize| (CORNER_SRC + self.first..RELIEF_SRC).contains(&s);
            if image(l.src[h]) {
                l.src[h] = l.src[i];
            }
            l.points.remove(i);
            l.segs.remove(i);
            l.src.remove(i);
        }
    }

    /// The bends of `out`, whose walls are made; returns those that were
    /// added, by what each is the image of.
    fn bends(&self, out: &mut SheetPart) -> Result<Vec<usize>, SheetError> {
        let part = self.part;
        let isos = part.flat_maps();
        let mut added = Vec::new();
        for (i, b) in part.bends.iter().enumerate() {
            let [pa, pb] = b.edge_points;
            let way = (pb - pa).normalize();
            let image_foot = [self.across(b.parent, pb), self.across(b.parent, pa)];
            let on = |w: usize, foot| edge_under(&out.walls[w].region.outer, foot).ok_or(APART);
            if self.bend_at[i].is_none() {
                let foot = one_foot(b.edge_points, image_foot)?;
                let of_child = feet(part, &isos, b.child);
                let own = of_child.iter().find(|f| f.0 == b.child_edge);
                let own = own.ok_or(APART)?.1;
                let image = [own[1], own[0]].map(|p| self.across(b.child, p));
                let edge = on(b.parent, foot)?;
                let child_edge = on(b.child, one_foot(own, image)?)?;
                let r = &mut out.bends[i];
                r.edge = edge;
                r.child_edge = child_edge;
                r.edge_points = foot;
                r.axis_origin = b.axis_origin + b.axis_dir * (foot[0] - pa).dot(way);
                let shifted = b.cuts.iter().map(|t| t + self.tags[0]);
                r.cuts.extend(shifted);
                continue;
            }
            let parent = &part.walls[b.parent];
            let child = &part.walls[b.child];
            let turned = |w: &Wall, e: usize| {
                let n = w.region.outer.points.len();
                (2 * n - 2 - e) % n
            };
            let mut image = b.clone();
            image.axis_origin = self.motion.point(b.axis_origin + b.axis_dir * b.length());
            image.axis_dir = -self.motion.vector(b.axis_dir);
            image.child = self.wall_at[b.child].ok_or(APART)?;
            image.child_edge = turned(child, b.child_edge);
            image.cuts = b.cuts.iter().map(|t| t + self.tags[0]).collect();
            match self.wall_at[b.parent] {
                Some(own) => {
                    image.parent = own;
                    image.edge = turned(parent, b.edge);
                    image.edge_points = [pb, pa].map(|p| DVec2::new(p.x, -p.y));
                }
                None => {
                    let own = on(b.parent, b.edge_points)?;
                    image.edge = on(b.parent, image_foot)?;
                    image.edge_points = image_foot;
                    // An opening both halves have is kept once.
                    image.cuts.extend(&b.cuts);
                    let r = &mut out.bends[i];
                    r.edge = own;
                    r.cuts.extend(b.cuts.iter().map(|t| t + self.tags[0]));
                }
            }
            added.push(i);
            out.bends.push(image);
        }
        Ok(added)
    }
}

/// Two stretches of one edge, in the same sense, as one.
fn one_foot(a: [DVec2; 2], b: [DVec2; 2]) -> Result<[DVec2; 2], SheetError> {
    let way = (a[1] - a[0]).normalize();
    let at = |p: DVec2| (p - a[0]).dot(way);
    let in_line = b.iter().all(|p| (*p - a[0]).perp_dot(way).abs() <= LINEAR);
    let apart = at(b[0]) > at(a[1]) + LINEAR || at(b[1]) < at(a[0]) - LINEAR;
    if !in_line {
        return Err(SLANTED);
    }
    if apart {
        return Err(refused("the sheet and its image would close to a ring"));
    }
    Ok([
        if at(b[0]) < 0.0 { b[0] } else { a[0] },
        if at(b[1]) > at(a[1]) { b[1] } else { a[1] },
    ])
}

fn alone(outer: Loop) -> Region {
    Region {
        outer,
        holes: Vec::new(),
    }
}

/// `(u, v)` as `(u, -v)`, run through the other way round.
fn flip(l: &Loop) -> Loop {
    let down = Plane {
        y: -Plane::XY.y,
        ..Plane::XY
    };
    map_to(l, &Plane::XY, &down)
}

fn flip_region(r: &Region) -> Region {
    Region {
        outer: flip(&r.outer),
        holes: r.holes.iter().map(flip).collect(),
    }
}
