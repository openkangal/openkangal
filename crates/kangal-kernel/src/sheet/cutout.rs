// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cutouts (docs/design/sheetmetal-flanges.md): a profile cut through one
//! wall, normal to it. The cut is kept as a record on the wall, in the
//! wall's plane coordinates, so the folded solid, the flat pattern and the
//! point maps all follow from it.

use super::cut_over::{beside_bend, lay_out};
use super::flat::{in_outline, is_simple};
use super::{EdgeRef, SheetError, SheetFace, SheetPart, Wall};
use crate::boolean::{subtract, BooleanResult};
use crate::brep::Solid;
use crate::geom::Plane;
use crate::prism::prism;
use crate::profile::{circle_points, contains, Loop, LoopKind, Region, Seg};
use crate::tol::{ANGULAR, LINEAR};
use glam::DVec2;
use std::sync::Arc;

/// One profile cut through a wall. `tag` is the caller's: which cutout it
/// came from (its faces are named after it).
#[derive(Clone, Debug)]
pub struct Cut {
    pub tag: usize,
    pub region: Region,
}

/// The holes of a wall: its profile's and its cutouts'.
pub(super) fn hole_outlines(wall: &Wall) -> Vec<Vec<DVec2>> {
    wall.region
        .holes
        .iter()
        .map(Loop::outline)
        .chain(wall.cuts.iter().map(|c| c.region.outer.outline()))
        .collect()
}

/// `solid` (between heights `h0` and `h0 + t` of `plane`) with `cuts` cut
/// through it.
pub(super) fn subtract_cuts<'a>(
    mut solid: Solid,
    plane: &Plane,
    cuts: impl Iterator<Item = &'a Cut>,
    h0: f64,
    t: f64,
) -> Result<Solid, SheetError> {
    for cut in cuts {
        let tool = prism(
            plane,
            std::slice::from_ref(&cut.region),
            h0 - t,
            h0 + 2.0 * t,
        )
        .0;
        match subtract(&solid, &tool).map_err(SheetError::Boolean)? {
            BooleanResult::Solid { solid: s, .. } => solid = s,
            BooleanResult::Empty => {
                return Err(SheetError::Refused("the cutout removes the whole wall"))
            }
        }
    }
    Ok(solid)
}

/// Whether the closed outline `ring` reaches the segment `a`-`b`: crosses
/// it, touches it, or holds it.
fn reaches(ring: &[DVec2], a: DVec2, b: DVec2) -> bool {
    let m = ring.len();
    if contains(ring, (a + b) / 2.0) {
        return true;
    }
    (0..m).any(|i| {
        let (c, d) = (ring[i], ring[(i + 1) % m]);
        let side = |o: DVec2, p: DVec2, q: DVec2| (p - o).perp_dot(q - o);
        let crosses = side(c, d, a) * side(c, d, b) < 0.0 && side(a, b, c) * side(a, b, d) < 0.0;
        let near = |p: DVec2, s: DVec2, e: DVec2| {
            let v = e - s;
            let u = if v.length_squared() > 0.0 {
                ((p - s).dot(v) / v.length_squared()).clamp(0.0, 1.0)
            } else {
                0.0
            };
            p.distance(s + v * u) <= LINEAR
        };
        // An end of the segment on the cut counts, and so does a corner of
        // the cut on the segment.
        crosses || near(c, a, b) || near(a, c, d) || near(b, c, d)
    })
}

/// Whether any of `cuts` reaches the segment `a`-`b` of the wall.
pub(super) fn touch_segment(cuts: &[Cut], a: DVec2, b: DVec2) -> bool {
    cuts.iter()
        .any(|c| reaches(&c.region.outer.outline(), a, b))
}

/// A wall on an edge may stand on no place a cutout reaches (`foot`, the
/// part of the edge it takes), nor cut its strip off through a cutout
/// (`ends`, the same on the bend's tangent line).
pub(super) fn check_support(
    cuts: &[Cut],
    foot: [DVec2; 2],
    ends: [DVec2; 2],
    edge: EdgeRef,
) -> Result<(), SheetError> {
    if touch_segment(cuts, foot[0], foot[1]) {
        return Err(SheetError::DoesNotFit {
            edge,
            what: "a cutout reaches the edge",
        });
    }
    if touch_segment(cuts, ends[0], ends[1]) {
        return Err(SheetError::DoesNotFit {
            edge,
            what: "a cutout lies where the wall is cut back for the bend",
        });
    }
    Ok(())
}

/// The cutout face of wall `wall` among `cuts` that `edge_of` finds: the
/// cut, the ring of its profile and the edge.
pub(super) fn cut_face(
    wall: usize,
    cuts: &[Cut],
    edge_of: impl Fn(&Loop) -> Option<usize>,
) -> Option<SheetFace> {
    cuts.iter().enumerate().find_map(|(cut, c)| {
        std::iter::once(&c.region.outer)
            .chain(&c.region.holes)
            .enumerate()
            .find_map(|(ring, l)| {
                edge_of(l).map(|edge| SheetFace::Cut {
                    wall,
                    cut,
                    ring,
                    edge,
                })
            })
    })
}

/// `lp` of a sketch on `from` in the coordinates of `to`, a parallel plane.
pub(super) fn map_to(lp: &Loop, from: &Plane, to: &Plane) -> Loop {
    let f = |p: DVec2| to.project(from.point(p, 0.0));
    let mirrored = from.normal().dot(to.normal()) < 0.0;
    match lp.kind {
        LoopKind::Circle { center, radius } => {
            let center = f(center);
            Loop {
                points: circle_points(center, radius),
                kind: LoopKind::Circle { center, radius },
                src: lp.src.clone(),
                segs: Vec::new(),
            }
        }
        LoopKind::Chain => {
            let segs = lp
                .segs
                .iter()
                .map(|s| match s {
                    Seg::Line => Seg::Line,
                    Seg::Arc {
                        center,
                        radius,
                        ccw,
                    } => Seg::Arc {
                        center: f(*center),
                        radius: *radius,
                        ccw: *ccw != mirrored,
                    },
                    Seg::Spline { curve, reversed } => Seg::Spline {
                        curve: Arc::new(curve.map_points(f)),
                        reversed: *reversed,
                    },
                })
                .collect();
            let out = Loop {
                points: lp.points.iter().map(|&p| f(p)).collect(),
                kind: LoopKind::Chain,
                src: lp.src.clone(),
                segs,
            };
            if mirrored {
                out.reversed()
            } else {
                out
            }
        }
    }
}

/// The wall a profile on `plane` cuts: parallel to it, overlapping the
/// profile, the one whose face the sketch lies on before the nearest one
/// along the normal.
pub(super) fn target(
    part: &SheetPart,
    plane: &Plane,
    regions: &[Region],
) -> Result<usize, SheetError> {
    let n = plane.normal();
    let t = part.params.thickness;
    let mut best: Option<(f64, usize)> = None;
    let mut parallel = false;
    for (w, wall) in part.walls.iter().enumerate() {
        if n.cross(wall.plane.normal()).length() > ANGULAR.max(1e-7) {
            continue;
        }
        parallel = true;
        let h = (plane.origin - wall.plane.origin).dot(wall.plane.normal());
        let away = if h >= part.offset - LINEAR && h <= part.offset + t + LINEAR {
            0.0
        } else {
            (h - part.offset).abs().min((h - part.offset - t).abs())
        };
        let outline = wall.region.outer.outline();
        let overlaps = regions.iter().any(|r| {
            let cut = map_to(&r.outer, plane, &wall.plane).outline();
            let m = cut.len();
            cut.iter().any(|&q| contains(&outline, q))
                || outline.iter().any(|&q| contains(&cut, q))
                || (0..m).any(|i| contains(&outline, (cut[i] + cut[(i + 1) % m]) / 2.0))
        });
        if overlaps && best.is_none_or(|(d, _)| away < d - LINEAR) {
            best = Some((away, w));
        }
    }
    match best {
        Some((_, w)) => Ok(w),
        None if parallel => Err(SheetError::Refused("the profile does not cut any wall")),
        None => Err(SheetError::Refused(
            "the profile's sketch is not parallel to a wall; draw it on a wall, and let it go over the bends if it is to reach the next one",
        )),
    }
}

/// The bare wall that lies in `plane`.
fn touched(part: &SheetPart, plane: &Plane) -> Option<usize> {
    let n = plane.normal();
    (0..part.walls.len()).find(|&w| {
        let own = &part.walls[w].plane;
        let h = (plane.origin - own.origin).dot(own.normal()) - part.offset;
        part.is_bare(w)
            && n.cross(own.normal()).length() <= ANGULAR.max(1e-7)
            && (-LINEAR..=part.params.thickness + LINEAR).contains(&h)
    })
}

const NOT_CUT: SheetError = SheetError::Refused("a part of the profile does not cut the wall");

/// Cuts the closed `regions` of a profile drawn on `plane` through the wall
/// they face, normal to it. Returns the new records, the folded solid and
/// the wall cut.
pub fn cutout(
    part: &SheetPart,
    plane: &Plane,
    regions: &[Region],
    tag: usize,
) -> Result<(SheetPart, Solid, usize), SheetError> {
    cut_through(part, plane, regions, tag, false)
}

/// [`cutout`] of a profile laid out in the flat sheet from the wall it faces
/// on: it goes on over the bends into the walls behind them, each of which
/// loses its share. The wall returned is the one the profile is drawn on.
pub fn cutout_over_bends(
    part: &SheetPart,
    plane: &Plane,
    regions: &[Region],
    tag: usize,
) -> Result<(SheetPart, Solid, usize), SheetError> {
    // Only a sheet that lies flat without overlap has one place for it.
    part.flat_pattern()?;
    cut_through(part, plane, regions, tag, true)
}

/// Does the closed outline `ring` take something of the wall?
pub(super) fn cuts_wall(wall: &Wall, ring: &[DVec2]) -> bool {
    let outline = wall.region.outer.outline();
    let holes = hole_outlines(wall);
    let m = ring.len();
    ring.iter().any(|&q| in_outline(&outline, &holes, q))
        || (0..m).any(|i| in_outline(&outline, &holes, (ring[i] + ring[(i + 1) % m]) / 2.0))
        || outline.iter().any(|&q| contains(ring, q))
}

/// Does the closed outline `ring` reach a bend of wall `w`?
pub(super) fn bend_reached(part: &SheetPart, w: usize, ring: &[DVec2]) -> bool {
    let o = &part.walls[w].region.outer;
    part.bends.iter().any(|b| {
        // The bend may be shorter than the edge (a relieved corner).
        let (a, c) = if b.parent == w {
            (b.edge_points[0], b.edge_points[1])
        } else if b.child == w {
            let edge = b.child_edge;
            (o.points[edge], o.points[(edge + 1) % o.points.len()])
        } else {
            return false;
        };
        reaches(ring, a, c)
    })
}

fn cut_through(
    part: &SheetPart,
    plane: &Plane,
    regions: &[Region],
    tag: usize,
    over: bool,
) -> Result<(SheetPart, Solid, usize), SheetError> {
    part.validate()?;
    if regions.is_empty() {
        return Err(SheetError::NoProfile);
    }
    let w = match target(part, plane, regions) {
        // A round sheet has no flat wall to draw on: the profile lies on a
        // plane that touches it where it begins or ends. One smaller than the
        // strip of a bend may miss both walls beside it.
        Err(e) if over => touched(part, plane)
            .or_else(|| beside_bend(part, plane, regions))
            .ok_or(e)?,
        found => found?,
    };
    let mut out = part.clone();
    for region in regions {
        let wall = &part.walls[w];
        let mapped = Region {
            outer: map_to(&region.outer, plane, &wall.plane),
            holes: region
                .holes
                .iter()
                .map(|h| map_to(h, plane, &wall.plane))
                .collect(),
        };
        let ring = mapped.outer.outline();
        if !is_simple(&ring) {
            return Err(SheetError::Refused("the cutout profile crosses itself"));
        }
        if over {
            if !lay_out(&mut out, w, &mapped, tag) {
                return Err(NOT_CUT);
            }
            continue;
        }
        if !cuts_wall(wall, &ring) {
            return Err(NOT_CUT);
        }
        if bend_reached(part, w, &ring) {
            return Err(SheetError::Refused(
                "the cutout reaches a bend; let it go over the bends to cut them too",
            ));
        }
        out.walls[w].cuts.push(Cut {
            tag,
            region: mapped,
        });
    }
    let solid = out.solid()?;
    if solid.lumps.len() > 1 {
        return Err(SheetError::Refused("the cutout splits the part in pieces"));
    }
    Ok((out, solid, w))
}
