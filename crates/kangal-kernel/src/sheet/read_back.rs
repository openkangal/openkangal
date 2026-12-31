// SPDX-License-Identifier: AGPL-3.0-or-later
//! What other tools did to a folded sheet, read back as steps on its records
//! (docs/design/sheetmetal-steps.md, "Read back"): only what the faces prove.
//! Every face has to stand square on one wall and go through all of its
//! thickness. A closed ring of such faces inside the wall is an opening; one
//! between two sides of the outline is a round or a cut corner.

use super::corners::{free_corners, Corner, CornerShape};
use super::cutout::hole_outlines;
use super::flat::{in_outline, segment_distance};
use super::SheetPart;
use crate::brep::Solid;
use crate::curve::Curve;
use crate::profile::{contains, Loop, LoopKind, Region, Seg};
use crate::surface::Surface;
use crate::tol::LINEAR;
use glam::{DVec2, DVec3};

/// Places that agree so well are one, mm.
const SAME: f64 = 1e-6;

/// The top rim of a face that stands square on a wall and is as high as the
/// sheet is thick: from, to, and what runs between.
struct Rim {
    face: usize,
    from: DVec2,
    to: DVec2,
    seg: Seg,
}

impl Rim {
    fn turned(self) -> Rim {
        Rim {
            from: self.to,
            to: self.from,
            seg: match self.seg {
                Seg::Arc {
                    center,
                    radius,
                    ccw,
                } => Seg::Arc {
                    center,
                    radius,
                    ccw: !ccw,
                },
                other => other,
            },
            face: self.face,
        }
    }
}

fn rim(part: &SheetPart, w: usize, solid: &Solid, face: usize) -> Option<Rim> {
    let plane = &part.walls.get(w)?.plane;
    let normal = plane.normal();
    let f = solid.faces.get(face)?;
    let square = match &f.surface {
        Surface::Plane(p) => p.normal().dot(normal).abs() < 1e-9,
        Surface::Cylinder(c) => c.frame.z.cross(normal).length() < 1e-9,
        _ => false,
    };
    let [ring] = f.loops.as_slice() else {
        return None;
    };
    if !square || ring.len() != 4 {
        return None;
    }
    let heights = [part.offset, part.offset + part.params.thickness];
    let height = |p: DVec3| (p - plane.origin).dot(normal);
    let mut found = None;
    for ce in ring {
        let e = solid.edges.get(ce.edge)?;
        let [a, m, b] = [e.t0, 0.5 * (e.t0 + e.t1), e.t1].map(|t| e.eval(t));
        let level = |p: DVec3| heights.iter().position(|h| (height(p) - h).abs() < SAME);
        let (la, lb) = (level(a)?, level(b)?);
        if la != lb {
            if !matches!(e.curve, Curve::Line(_)) {
                return None;
            }
            continue;
        }
        if level(m) != Some(la) {
            return None;
        }
        if la == 0 {
            continue;
        }
        let seg = match &e.curve {
            Curve::Line(_) => Seg::Line,
            Curve::Circle(c) => Seg::Arc {
                center: plane.project(c.center),
                radius: c.radius,
                ccw: c.normal().dot(normal) > 0.0,
            },
            _ => return None,
        };
        found = Some(Rim {
            face,
            from: plane.project(a),
            to: plane.project(b),
            seg,
        });
    }
    found
}

/// The openings that `faces` of the folded `solid` make through wall `w`:
/// the outline, whose edges have the place of their face in the list beside it
/// as `src`.
pub fn square_openings(
    part: &SheetPart,
    w: usize,
    solid: &Solid,
    faces: &[usize],
) -> Vec<(Region, Vec<usize>)> {
    let Some(wall) = part.walls.get(w) else {
        return Vec::new();
    };
    let mut left: Vec<Rim> = (faces.iter())
        .filter_map(|f| rim(part, w, solid, *f))
        .collect();
    let mut out = Vec::new();
    while let Some(first) = left.pop() {
        let start = first.from;
        let mut chain = vec![first];
        loop {
            let end = chain[chain.len() - 1].to;
            if end.distance(start) < SAME {
                break;
            }
            let near = |r: &Rim| r.from.distance(end).min(r.to.distance(end)) < SAME;
            let Some(k) = left.iter().position(near) else {
                break;
            };
            let next = left.swap_remove(k);
            chain.push(match next.from.distance(end) < SAME {
                true => next,
                false => next.turned(),
            });
        }
        let closed = chain[chain.len() - 1].to.distance(start) < SAME;
        if !closed || chain.len() < 2 {
            continue;
        }
        let own: Vec<usize> = chain.iter().map(|r| r.face).collect();
        let mut outer = Loop {
            points: chain.iter().map(|r| r.from).collect(),
            kind: LoopKind::Chain,
            src: (0..chain.len()).collect(),
            segs: chain.into_iter().map(|r| r.seg).collect(),
        };
        if outer.exact_area() < 0.0 {
            outer = outer.reversed();
        }
        let ring = outer.outline();
        let around = wall.region.outer.outline();
        let holes = hole_outlines(wall);
        let inside = ring.iter().all(|p| in_outline(&around, &holes, *p))
            && clear(&ring, &around)
            && holes
                .iter()
                .all(|h| clear(&ring, h) && !contains(&ring, h[0]));
        if inside {
            let holes = Vec::new();
            out.push((Region { outer, holes }, own));
        }
    }
    out
}

/// Do two closed outlines keep off each other?
fn clear(a: &[DVec2], b: &[DVec2]) -> bool {
    let next = |r: &[DVec2], i: usize| r[(i + 1) % r.len()];
    (0..a.len()).all(|i| {
        (0..b.len()).all(|k| segment_distance(a[i], next(a, i), b[k], next(b, k)) > LINEAR)
    })
}

/// The corner of a wall that `face` of the folded `solid` rounds or cuts, and
/// how.
pub fn read_corner(part: &SheetPart, solid: &Solid, face: usize) -> Option<(Corner, CornerShape)> {
    let corners = free_corners(part);
    (0..part.walls.len()).find_map(|w| {
        let rim = rim(part, w, solid, face)?;
        corners.iter().filter(|c| c.wall == w).find_map(|c| {
            let wall = &part.walls[w];
            let l = match (c.cut, c.ring) {
                (Some(k), _) => &wall.cuts[k].region.outer,
                (None, 0) => &wall.region.outer,
                (None, k) => &wall.region.holes[k - 1],
            };
            let n = l.points.len();
            let u = (l.points[(c.at + n - 1) % n] - c.point).normalize();
            let v = (l.points[(c.at + 1) % n] - c.point).normalize();
            let on = |way: DVec2, p: DVec2| {
                let along = (p - c.point).dot(way);
                let off = (p - c.point).perp_dot(way).abs();
                (off < SAME && along > SAME).then_some(along)
            };
            let ends = |a: DVec2, b: DVec2| Some([on(u, a)?, on(v, b)?]);
            let takes = ends(rim.from, rim.to).or_else(|| ends(rim.to, rim.from))?;
            let fits = (0..2).all(|k| takes[k] <= c.room[k] + SAME);
            let shape = match rim.seg {
                Seg::Line => CornerShape::Cut(takes[0], takes[1]),
                Seg::Arc { center, radius, .. } => {
                    let shape = CornerShape::Round(radius);
                    let [t, _] = shape.takes(c.angle);
                    let off = radius / (c.angle / 2.0).sin();
                    let middle = c.point + (u + v).normalize() * off;
                    let tangent = takes.iter().all(|a| (a - t).abs() < SAME);
                    if !tangent || middle.distance(center) > SAME {
                        return None;
                    }
                    shape
                }
                Seg::Spline { .. } => return None,
            };
            fits.then_some((*c, shape))
        })
    })
}
