// SPDX-License-Identifier: AGPL-3.0-or-later
//! Marks on a sheet (docs/design/sheetmetal-stamps.md, "Marks"): lines and
//! letters engraved into one face, or only drawn on it. They are records on
//! their wall like stamps. The cutter never goes along them.

use super::bead::bead_rim;
use super::cutout::map_to;
use super::flat::same_cut;
use super::plane_region::union;
use super::pressed::opening;
use super::stamp::{ring_distance, rings_apart};
use super::{wall_under, SheetError, SheetPart};
use crate::boolean::{subtract_unmerged, BooleanResult};
use crate::brep::{FaceId, Solid};
use crate::geom::Plane;
use crate::prism::prism;
use crate::profile::{contains, Loop, Region, Seg};
use crate::tol::LINEAR;
use glam::DVec2;

const fn refused(why: &'static str) -> SheetError {
    SheetError::Refused(why)
}

/// A line or an arc from `ends[0]` to `ends[1]`.
#[derive(Clone, Debug, PartialEq)]
pub struct MarkLine {
    pub ends: [DVec2; 2],
    pub seg: Seg,
}

/// Letters, their middle at `at`, read along `along`.
#[derive(Clone, Debug, PartialEq)]
pub struct MarkText {
    pub at: DVec2,
    pub along: DVec2,
    pub height: f64,
    pub text: String,
}

/// What one feature marks on one wall, in the wall's plane coordinates.
#[derive(Clone, Debug)]
pub struct Mark {
    /// The caller's: whose it is.
    pub tag: usize,
    /// On the face the wall's normal leaves from.
    pub top: bool,
    pub lines: Vec<MarkLine>,
    /// Areas taken out as a whole, letters for example.
    pub areas: Vec<Region>,
    pub texts: Vec<MarkText>,
    /// Of the groove along the lines.
    pub width: f64,
    /// How deep it is; 0: the lines are only drawn.
    pub depth: f64,
}

/// The narrowest line that is still checked against what lies beside it.
const HAIR: f64 = 0.01;

impl MarkLine {
    /// The groove along it, round at its ends as the cutter leaves it.
    fn strip(&self, width: f64) -> Result<Loop, SheetError> {
        let half = 0.5 * width.max(HAIR);
        let rim = bead_rim(&self.ends, std::slice::from_ref(&self.seg), half);
        let rim = rim.map_err(|_| refused("a mark turns more tightly than half its width"))?;
        Ok(opening(&rim, &[]))
    }

    /// Itself moved by `f`, which keeps lengths.
    fn map(&self, f: &dyn Fn(DVec2) -> DVec2, mirrored: bool) -> MarkLine {
        let ends = self.ends.map(f);
        let seg = match &self.seg {
            Seg::Arc {
                center,
                radius,
                ccw,
            } => Seg::Arc {
                center: f(*center),
                radius: *radius,
                ccw: *ccw != mirrored,
            },
            other => other.clone(),
        };
        MarkLine { ends, seg }
    }
}

/// The loop `l` moved by `f`, which keeps lengths.
fn moved(l: &Loop, f: &dyn Fn(DVec2) -> DVec2) -> Loop {
    // The same as the picture of its plane in another one.
    let origin = f(DVec2::ZERO);
    let [x, y] = [DVec2::X, DVec2::Y].map(|d| f(d) - origin);
    let from = Plane {
        origin: origin.extend(0.0),
        x: x.extend(0.0),
        y: y.extend(0.0),
    };
    map_to(l, &from, &Plane::XY)
}

impl Mark {
    /// Marks it nothing?
    pub(super) fn is_empty(&self) -> bool {
        self.lines.is_empty() && self.areas.is_empty() && self.texts.is_empty()
    }

    pub(super) fn map(&self, f: &dyn Fn(DVec2) -> DVec2, mirrored: bool) -> Mark {
        let text = |t: &MarkText| MarkText {
            at: f(t.at),
            along: f(t.at + t.along) - f(t.at),
            ..t.clone()
        };
        Mark {
            lines: self.lines.iter().map(|l| l.map(f, mirrored)).collect(),
            areas: self
                .areas
                .iter()
                .map(|r| Region {
                    outer: moved(&r.outer, f),
                    holes: r.holes.iter().map(|h| moved(h, f)).collect(),
                })
                .collect(),
            texts: self.texts.iter().map(text).collect(),
            ..self.clone()
        }
    }

    /// The outlines of its grooves.
    pub(super) fn strips(&self) -> Result<Vec<Loop>, SheetError> {
        self.lines.iter().map(|l| l.strip(self.width)).collect()
    }

    /// Its grooves as areas that do not lie on each other.
    fn grooves(&self) -> Result<Vec<Region>, SheetError> {
        let mut out: Vec<Region> = Vec::new();
        for strip in self.strips()? {
            let ring = strip.outline();
            let mut own = Region {
                outer: strip,
                holes: Vec::new(),
            };
            let meets = |r: &Region| {
                let other = r.outer.outline();
                let inside = r.holes.iter().any(|h| {
                    let h = h.outline();
                    contains(&h, ring[0]) && ring_distance(&ring, &h) > LINEAR
                });
                rings_apart(&ring, &other) <= LINEAR && !inside
            };
            let (met, clear): (Vec<Region>, Vec<Region>) = out.into_iter().partition(meets);
            out = clear;
            for r in met {
                let mut both = union(&own, &r)?.into_iter();
                let Some(first) = both.next() else { continue };
                own = first;
                out.extend(both);
            }
            out.push(own);
        }
        out.extend(self.areas.iter().cloned());
        Ok(out)
    }
}

impl SheetPart {
    /// Refuses marks that run off their wall or into a stamp.
    pub(super) fn check_marks(&self) -> Result<(), SheetError> {
        let t = self.params.thickness;
        for wall in &self.walls {
            let outer = wall.region.outer.outline();
            let stamps: Vec<_> = (wall.stamps.iter())
                .map(|s| s.outline().outline())
                .collect();
            for mark in &wall.marks {
                let sizes = mark.depth.is_finite() && mark.width.is_finite();
                if !sizes || mark.depth < 0.0 || mark.depth > t - LINEAR {
                    return Err(refused(
                        "a mark is less deep than the sheet is thick; use Cutout to go through",
                    ));
                }
                if mark.depth > 0.0 && mark.width <= LINEAR {
                    return Err(SheetError::BadValue(
                        "the width of the mark must be greater than 0",
                    ));
                }
                let areas = mark.areas.iter().map(|r| r.outer.clone());
                for strip in mark.strips()?.into_iter().chain(areas) {
                    let ring = strip.outline();
                    let held = ring.iter().all(|p| contains(&outer, *p));
                    if !held || ring_distance(&ring, &outer) <= LINEAR {
                        return Err(refused(
                            "a mark has to lie inside one wall, clear of its edges and bends",
                        ));
                    }
                    if stamps.iter().any(|s| rings_apart(&ring, s) <= LINEAR) {
                        return Err(refused("a mark runs into a stamp"));
                    }
                }
                let off = |x: &MarkText| !contains(&outer, x.at);
                if mark.texts.iter().any(off) {
                    return Err(refused("the letters of a mark lie over no wall"));
                }
            }
        }
        Ok(())
    }

    /// `solid` with the grooves of the marks.
    pub(super) fn engraved(&self, mut solid: Solid) -> Result<Solid, SheetError> {
        let (h0, h1) = (self.offset, self.offset + self.params.thickness);
        for wall in &self.walls {
            for mark in wall.marks.iter().filter(|m| m.depth > 0.0) {
                let [from, to] = match mark.top {
                    true => [h1 - mark.depth, h1 + mark.depth],
                    false => [h0 - mark.depth, h0 + mark.depth],
                };
                for groove in mark.grooves()? {
                    let tool = prism(&wall.plane, std::slice::from_ref(&groove), from, to).0;
                    // The sides of walls and bends lie in one plane and stay
                    // faces of their own, as without the mark.
                    solid = match subtract_unmerged(&solid, &tool).map_err(SheetError::Boolean)? {
                        BooleanResult::Solid { solid, .. } => solid,
                        BooleanResult::Empty => {
                            return Err(refused("the marks leave nothing of the sheet"))
                        }
                    };
                }
            }
        }
        Ok(solid)
    }

    /// The faces of grooves in the folded solid: the face, the wall and the
    /// number of the mark in it, and whether it is a floor.
    pub fn mark_faces(&self, solid: &Solid) -> Vec<(FaceId, usize, usize, bool)> {
        let mut out = Vec::new();
        let (h0, h1) = (self.offset, self.offset + self.params.thickness);
        if self.walls.iter().all(|w| w.marks.is_empty()) {
            return out;
        }
        for f in 0..solid.faces.len() {
            let Some(p) = super::inside(solid, f) else {
                continue;
            };
            for (w, wall) in self.walls.iter().enumerate() {
                let h = (p - wall.plane.origin).dot(wall.plane.normal());
                let q = wall.plane.project(p);
                let own = |m: &Mark| {
                    let floor = match m.top {
                        true => h1 - m.depth,
                        false => h0 + m.depth,
                    };
                    let within = match m.top {
                        true => (floor - LINEAR..h1 - LINEAR).contains(&h),
                        false => (h0 + LINEAR..floor + LINEAR).contains(&h),
                    };
                    // The outline cuts the corners of its arcs.
                    let near = 2e-2_f64.max(2e-3 * m.width);
                    let on = |l: &Loop| {
                        let ring = l.outline();
                        contains(&ring, q) || ring_distance(&[q], &ring) <= near
                    };
                    m.depth > 0.0
                        && within
                        && (m.areas.iter().any(|r| on(&r.outer))
                            || m.strips().is_ok_and(|all| all.iter().any(on)))
                };
                if let Some(n) = wall.marks.iter().position(own) {
                    let depth = wall.marks[n].depth;
                    let level = [h1 - depth, h0 + depth];
                    let floor = level.iter().any(|l| (h - l).abs() <= LINEAR);
                    out.push((f, w, n, floor));
                    break;
                }
            }
        }
        out
    }
}

/// `part` with `mark`, drawn on the sketch plane `plane` along a wall, on the
/// face that plane looks out of, or on the other one with `back`.
pub fn engrave(
    part: &SheetPart,
    plane: &Plane,
    mark: &Mark,
    back: bool,
) -> Result<(SheetPart, Solid), SheetError> {
    part.validate()?;
    let mut out = part.clone();
    let place = |at: DVec2| {
        wall_under(part, plane, at).ok_or(refused(
            "a mark lies over no wall; draw its sketch on the wall it marks",
        ))
    };
    let none = Mark {
        lines: Vec::new(),
        areas: Vec::new(),
        texts: Vec::new(),
        ..mark.clone()
    };
    let mut parts: Vec<(usize, Mark)> = Vec::new();
    for l in &mark.lines {
        parts.push((
            place(0.5 * (l.ends[0] + l.ends[1]))?,
            Mark {
                lines: vec![l.clone()],
                ..none.clone()
            },
        ));
    }
    for r in &mark.areas {
        let ring = r.outer.outline();
        let own = Mark {
            areas: vec![r.clone()],
            ..none.clone()
        };
        parts.push((place(ring.first().copied().unwrap_or(DVec2::ZERO))?, own));
    }
    for t in &mark.texts {
        let own = Mark {
            texts: vec![t.clone()],
            ..none.clone()
        };
        parts.push((place(t.at)?, own));
    }
    for (w, own) in parts {
        let to = part.walls[w].plane;
        let along = to.normal().dot(plane.normal()) > 0.0;
        let mut own = own.map(&|p| to.project(plane.point(p, 0.0)), !along);
        own.top = along != back;
        let marks = &mut out.walls[w].marks;
        match marks.iter_mut().find(|m| m.tag == own.tag) {
            Some(m) => {
                m.lines.extend(own.lines);
                m.areas.extend(own.areas);
                m.texts.extend(own.texts);
            }
            None => marks.push(own),
        }
    }
    let solid = out.solid()?;
    Ok((out, solid))
}

/// The marks of both halves of a wall, those of the image that are the same
/// left out.
pub(super) fn marks_of_both(own: &[Mark], images: Vec<Mark>) -> Vec<Mark> {
    let mut out = own.to_vec();
    for mut i in images {
        let here = |p: DVec2, q: DVec2| p.distance(q) <= LINEAR;
        i.lines.retain(|l| {
            let same = |o: &MarkLine| {
                let [a, b] = l.ends;
                let [c, d] = o.ends;
                (here(a, c) && here(b, d)) || (here(a, d) && here(b, c))
            };
            !own.iter().flat_map(|m| &m.lines).any(same)
        });
        i.texts
            .retain(|t| !own.iter().flat_map(|m| &m.texts).any(|o| here(o.at, t.at)));
        i.areas.retain(|r| {
            let cut = |r: &Region| super::Cut {
                tag: 0,
                region: r.clone(),
            };
            let mine = cut(r);
            !own.iter()
                .flat_map(|m| &m.areas)
                .any(|o| same_cut(&cut(o), &mine))
        });
        if !i.is_empty() {
            out.push(i);
        }
    }
    out
}

/// The area of its grooves.
#[cfg(test)]
pub(super) fn area_of(mark: &Mark) -> f64 {
    let all = mark.grooves().unwrap();
    let area = |r: &Region| {
        let holes: f64 = r.holes.iter().map(|h| h.exact_area().abs()).sum();
        r.outer.exact_area() - holes
    };
    all.iter().map(area).sum()
}
