// SPDX-License-Identifier: AGPL-3.0-or-later
//! Stamps of a sheet (docs/design/sheetmetal-stamps.md): dimples, beads,
//! louvres, bridges, tabs and collars, kept as records on the wall they are
//! pressed into, in its plane coordinates.
//!
//! In the folded solid the wall has an opening with the outline of the stamp
//! and the pressed metal ([`super::pressed`]) stands in it, joined at the rim.
//! In the flat pattern a stamp is a sign: only what is cut for it is cut.

use super::bead::{bead_rim, middle_of};
use super::cut_over::join;
use super::flat::segment_distance;
use super::pressed::{bent, circle_rim, disc, opening, pressed, Rim, Section, Side};
use super::{cutout, part_way, CutCopy, SheetError, SheetPart, Wall};
use crate::brep::{FaceId, Solid};
use crate::geom::Plane;
use crate::profile::{contains, Loop, Region, Seg};
use crate::surface::Surface;
use crate::tol::LINEAR;
use glam::{DVec2, DVec3};
use std::f64::consts::{FRAC_PI_2, PI};

/// The faces along the slits of a stamp are numbered from here on.
const SLIT: usize = 5000;

const fn refused(why: &'static str) -> SheetError {
    SheetError::Refused(why)
}

/// What the metal of a stamp does at its rim.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Press {
    /// Up a side to a floor.
    Raised(Side),
    /// Up, across `span` and down again.
    Bridge { side: Side, span: f64 },
    /// Round a bend and on.
    Bent {
        radius: f64,
        turn: f64,
        straight: f64,
    },
}

impl Press {
    fn section(&self, t: f64) -> Result<Section, SheetError> {
        match self {
            Press::Raised(side) => side.section(t),
            Press::Bridge { side, span } => side.bridge(t, *span),
            Press::Bent {
                radius,
                turn,
                straight,
            } => Ok(bent(t, *radius, *turn, *straight)),
        }
    }
}

/// A stamp in the plane coordinates of its wall.
#[derive(Clone, Debug, PartialEq)]
pub struct Stamp {
    /// The caller's: whose it is.
    pub tag: usize,
    /// Pressed towards the wall's normal.
    pub up: bool,
    /// Where it hangs on the sheet.
    rim: Rim,
    /// The other corners of the opening it stands in, from the end of an open
    /// rim round to its start.
    rest: Vec<DVec2>,
    /// `None`: pressed part way through ([`part_way`]), as far as its height.
    press: Option<Press>,
    /// The lines the cutter goes along.
    cuts: Vec<[DVec2; 2]>,
    /// The hole of the flat sheet that a collar is drawn from.
    hole: Option<(DVec2, f64)>,
    pub centre: DVec2,
    /// How far it stands out, from a face of the sheet to the same face of the
    /// stamp.
    pub height: f64,
    /// How much longer the metal gets across it, a share of its length.
    pub stretch: f64,
}

/// What to press, in coordinates of its own: its place is the origin.
#[derive(Clone, Debug)]
pub enum StampShape {
    /// A round one of the diameter at the rim.
    Dimple { diameter: f64, side: Side },
    /// The area inside a closed outline.
    Field { outline: Loop, side: Side },
    /// Along a line of lines and arcs, its ends round. `width` is that of the
    /// rim.
    Bead {
        points: Vec<DVec2>,
        segs: Vec<Seg>,
        width: f64,
        side: Side,
    },
    /// Cut along `length` and raised behind the cut over `width`; `corner` is
    /// the round of the rim, or the tightest that can be.
    Louvre {
        length: f64,
        width: f64,
        corner: Option<f64>,
        side: Side,
        gap: f64,
    },
    /// A strip `width` wide between two cuts, hanging on both ends `span` apart.
    Bridge {
        width: f64,
        span: f64,
        side: Side,
        gap: f64,
    },
    /// A tab cut on three sides and bent out by `turn`. `neutral` is the radius
    /// that keeps its length.
    Tab {
        width: f64,
        straight: f64,
        turn: f64,
        radius: f64,
        neutral: f64,
        gap: f64,
    },
    /// The rim of a hole drawn out, as for a thread: the inner diameter, the
    /// height from the far face of the sheet, the inner radius at the root.
    Collar {
        diameter: f64,
        height: f64,
        radius: f64,
    },
    /// Pressed on by less than the thickness, so that it stays joined: round at
    /// a single point, or along a line with round ends.
    PartWay {
        points: Vec<DVec2>,
        segs: Vec<Seg>,
        width: f64,
        depth: f64,
    },
}

fn good(v: f64) -> bool {
    v.is_finite() && v > LINEAR
}

/// The diameter of the hole a collar is drawn from. `middle` is the diameter
/// of the middle of its wall: the middle of the metal keeps its length.
pub fn collar_hole(middle: f64, height: f64, radius: f64, thickness: f64) -> f64 {
    let round = radius * (2.0 - FRAC_PI_2) + thickness * (1.5 - FRAC_PI_2 / 2.0);
    middle - 2.0 * (height - round)
}

/// A stamp of `shape` at the origin of its own coordinates, in a sheet of the
/// thickness `t`.
fn shaped(shape: &StampShape, t: f64) -> Result<Stamp, SheetError> {
    let blank = |rim: Rim, press: Option<Press>| Stamp {
        tag: 0,
        up: true,
        rim,
        rest: Vec::new(),
        press,
        cuts: Vec::new(),
        hole: None,
        centre: DVec2::ZERO,
        height: 0.0,
        stretch: 0.0,
    };
    let size = SheetError::BadValue("the sizes of the stamp must be greater than 0");
    // Raised over `width` between two sides, or between one and a cut.
    let over = |side: &Side, width: f64, sides: f64| -> Result<f64, SheetError> {
        let r = side.run(t)?;
        Ok(sides * (r.middle - r.run) / width)
    };
    Ok(match shape {
        StampShape::Dimple { diameter, side } => {
            if !good(*diameter) {
                return Err(size);
            }
            Stamp {
                height: side.depth,
                stretch: over(side, *diameter, 2.0)?,
                ..blank(
                    circle_rim(DVec2::ZERO, diameter / 2.0),
                    Some(Press::Raised(*side)),
                )
            }
        }
        StampShape::Field { outline, side } => {
            let rim = Rim::of_loop(outline)?;
            let ring = outline.outline();
            let box_of =
                |f: fn(DVec2, DVec2) -> DVec2, from: DVec2| ring.iter().fold(from, |a, p| f(a, *p));
            let lo = box_of(DVec2::min, DVec2::INFINITY);
            let hi = box_of(DVec2::max, DVec2::NEG_INFINITY);
            Stamp {
                centre: (lo + hi) / 2.0,
                height: side.depth,
                stretch: over(side, (hi - lo).min_element(), 2.0)?,
                ..blank(rim, Some(Press::Raised(*side)))
            }
        }
        StampShape::Bead {
            points,
            segs,
            width,
            side,
        } => {
            if !good(*width) {
                return Err(size);
            }
            let rim = bead_rim(points, segs, width / 2.0)?;
            Stamp {
                centre: middle_of(points, segs),
                height: side.depth,
                stretch: over(side, *width, 2.0)?,
                ..blank(rim, Some(Press::Raised(*side)))
            }
        }
        StampShape::PartWay {
            points,
            segs,
            width,
            depth,
        } => {
            if !good(*width) || points.is_empty() {
                return Err(size);
            }
            part_way::check(*depth, t)?;
            let rim = part_way::rim(points, segs, *width)?;
            Stamp {
                centre: middle_of(points, segs),
                height: *depth,
                ..blank(rim, None)
            }
        }
        StampShape::Louvre {
            length,
            width,
            corner,
            side,
            gap,
        } => {
            if !(good(*length) && good(*width) && good(*gap)) {
                return Err(size);
            }
            let least = side.run(t)?.run + side.top + t;
            let r = corner.unwrap_or(least + 0.1 * t);
            let half = length / 2.0;
            if r > half - LINEAR || r > width - LINEAR {
                return Err(refused(
                    "the louvre is too small for its height, its angle and the round of its corners",
                ));
            }
            let arc = |x: f64| Seg::Arc {
                center: DVec2::new(x, width - r),
                radius: r,
                ccw: true,
            };
            let rim = Rim {
                points: vec![
                    DVec2::new(half, 0.0),
                    DVec2::new(half, width - r),
                    DVec2::new(half - r, *width),
                    DVec2::new(r - half, *width),
                    DVec2::new(-half, width - r),
                    DVec2::new(-half, 0.0),
                ],
                segs: vec![
                    Seg::Line,
                    arc(half - r),
                    Seg::Line,
                    arc(r - half),
                    Seg::Line,
                ],
                closed: false,
            };
            Stamp {
                rest: vec![DVec2::new(-half, -gap), DVec2::new(half, -gap)],
                cuts: vec![[DVec2::new(-half, 0.0), DVec2::new(half, 0.0)]],
                centre: DVec2::new(0.0, width / 2.0),
                height: side.depth,
                stretch: over(side, *width, 1.0)?,
                ..blank(rim, Some(Press::Raised(*side)))
            }
        }
        StampShape::Bridge {
            width,
            span,
            side,
            gap,
        } => {
            if !(good(*width) && good(*span) && good(*gap)) {
                return Err(size);
            }
            let (w, h) = (width / 2.0, span / 2.0);
            let rim = Rim {
                points: vec![DVec2::new(-w, -h), DVec2::new(w, -h)],
                segs: vec![Seg::Line],
                closed: false,
            };
            let press = Press::Bridge {
                side: *side,
                span: *span,
            };
            let slit = w + gap;
            Stamp {
                rest: vec![
                    DVec2::new(slit, -h),
                    DVec2::new(slit, h),
                    DVec2::new(w, h),
                    DVec2::new(-w, h),
                    DVec2::new(-slit, h),
                    DVec2::new(-slit, -h),
                ],
                cuts: vec![
                    [DVec2::new(w, -h), DVec2::new(w, h)],
                    [DVec2::new(-w, h), DVec2::new(-w, -h)],
                ],
                height: side.depth,
                stretch: over(side, *span, 2.0)?,
                ..blank(rim, Some(press))
            }
        }
        StampShape::Tab {
            width,
            straight,
            turn,
            radius,
            neutral,
            gap,
        } => {
            let sizes = [width, straight, radius, neutral, gap];
            if !sizes.iter().all(|v| good(**v)) {
                return Err(size);
            }
            if !(turn.is_finite() && *turn > 1e-6 && *turn < PI - 1e-6) {
                return Err(SheetError::BadValue(
                    "a tab is bent by more than 0 and less than 180 degrees",
                ));
            }
            let (w, long) = (width / 2.0, turn * neutral + straight);
            let rim = Rim {
                points: vec![DVec2::new(-w, 0.0), DVec2::new(w, 0.0)],
                segs: vec![Seg::Line],
                closed: false,
            };
            let press = Press::Bent {
                radius: *radius,
                turn: *turn,
                straight: *straight,
            };
            let (sin, cos) = turn.sin_cos();
            let slit = w + gap;
            Stamp {
                rest: vec![
                    DVec2::new(slit, 0.0),
                    DVec2::new(slit, long + gap),
                    DVec2::new(-slit, long + gap),
                    DVec2::new(-slit, 0.0),
                ],
                cuts: vec![
                    [DVec2::new(w, 0.0), DVec2::new(w, long)],
                    [DVec2::new(w, long), DVec2::new(-w, long)],
                    [DVec2::new(-w, long), DVec2::new(-w, 0.0)],
                ],
                centre: DVec2::new(0.0, long / 2.0),
                height: radius * (1.0 - cos) + straight * sin,
                ..blank(rim, Some(press))
            }
        }
        StampShape::Collar {
            diameter,
            height,
            radius,
        } => {
            if !(good(*diameter) && good(*height) && good(*radius)) {
                return Err(size);
            }
            let straight = height - radius - t;
            if straight < -LINEAR {
                return Err(refused(
                    "the collar is lower than the round at its root; make it higher or the radius smaller",
                ));
            }
            let middle = diameter + t;
            let hole = collar_hole(middle, *height, *radius, t);
            if hole <= LINEAR {
                return Err(refused(
                    "there is not enough metal inside the collar for this height",
                ));
            }
            let press = Press::Bent {
                radius: *radius,
                turn: FRAC_PI_2,
                straight: straight.max(0.0),
            };
            Stamp {
                hole: Some((DVec2::ZERO, hole / 2.0)),
                height: height - t,
                stretch: middle / hole - 1.0,
                ..blank(
                    circle_rim(DVec2::ZERO, diameter / 2.0 + radius + t),
                    Some(press),
                )
            }
        }
    })
}

impl Stamp {
    /// The same stamp under another tag.
    pub(super) fn tagged(self, tag: usize) -> Stamp {
        Stamp { tag, ..self }
    }

    /// Itself moved by `f`, which keeps lengths; `mirrored`: and turns the
    /// plane over.
    pub(super) fn map(&self, f: &dyn Fn(DVec2) -> DVec2, mirrored: bool) -> Stamp {
        let mut rest: Vec<DVec2> = self.rest.iter().map(|p| f(*p)).collect();
        if mirrored {
            rest.reverse();
        }
        Stamp {
            rim: self.rim.map(f, mirrored),
            rest,
            cuts: self.cuts.iter().map(|c| c.map(f)).collect(),
            hole: self.hole.map(|(c, r)| (f(c), r)),
            centre: f(self.centre),
            ..self.clone()
        }
    }

    /// The opening of the wall it stands in.
    pub fn outline(&self) -> Loop {
        opening(&self.rim, &self.rest)
    }

    /// The lines that are cut for it: slits, and none for a pressed one.
    pub fn slits(&self) -> &[[DVec2; 2]] {
        &self.cuts
    }

    /// The hole the flat sheet has for it.
    pub fn flat_hole(&self) -> Option<Region> {
        self.hole.map(|(c, r)| disc(c, r))
    }

    /// Is it pressed only part of the way through?
    pub(super) fn is_part_way(&self) -> bool {
        self.press.is_none()
    }

    /// The face the punch meets, its normal the way the stamp is pressed, and
    /// the rim on it, in the wall with the plane `plane` whose metal begins at
    /// the height `offset`.
    pub(super) fn seat(&self, plane: &Plane, offset: f64, t: f64) -> (Plane, Rim) {
        if self.up {
            let base = Plane {
                origin: plane.point(DVec2::ZERO, offset),
                ..*plane
            };
            return (base, self.rim.clone());
        }
        let base = Plane {
            origin: plane.point(DVec2::ZERO, offset + t),
            x: plane.x,
            y: -plane.y,
        };
        (base, self.rim.map(&|p| DVec2::new(p.x, -p.y), true))
    }

    /// The pressed metal that stands in the opening of the wall ([`Stamp::seat`]);
    /// `None` for one pressed part way, which has no opening.
    fn piece(&self, plane: &Plane, offset: f64, t: f64) -> Result<Option<Solid>, SheetError> {
        let Some(press) = &self.press else {
            return Ok(None);
        };
        let (base, rim) = self.seat(plane, offset, t);
        pressed(&base, &rim, &press.section(t)?).map(Some)
    }

    /// Does it lie where `other` does?
    fn same_place(&self, other: &Stamp) -> bool {
        let (p, q) = (self.outline(), other.outline());
        let ring = q.outline();
        // A round is a polygon here: its corners may lie elsewhere.
        let near = LINEAR + 2e-3 * q.exact_area().abs().sqrt();
        let there = |p: &DVec2| ring_distance(&[*p], &ring) <= near;
        self.up == other.up
            && self.centre.distance(other.centre) <= LINEAR
            && (p.exact_area() - q.exact_area()).abs() <= 1e-6 * q.exact_area().abs()
            && p.points.iter().all(there)
    }
}

/// How near two closed outlines come; 0 when one is in the other or they
/// cross.
pub(super) fn rings_apart(a: &[DVec2], b: &[DVec2]) -> f64 {
    if a.first().is_some_and(|p| contains(b, *p)) || b.first().is_some_and(|p| contains(a, *p)) {
        return 0.0;
    }
    ring_distance(a, b)
}

pub(super) fn ring_distance(a: &[DVec2], b: &[DVec2]) -> f64 {
    let mut least = f64::INFINITY;
    for (p, q) in a.iter().zip(a.iter().cycle().skip(1)) {
        for (r, s) in b.iter().zip(b.iter().cycle().skip(1)) {
            least = least.min(segment_distance(*p, *q, *r, *s));
        }
    }
    least
}

/// Why `stamp` cannot lie in `wall` beside the stamps `others`.
fn misfit<'a>(
    wall: &Wall,
    stamp: &Stamp,
    mut others: impl Iterator<Item = &'a Stamp>,
) -> Option<SheetError> {
    let ring = stamp.outline().outline();
    let outer = wall.region.outer.outline();
    if !ring.iter().all(|p| contains(&outer, *p)) || ring_distance(&ring, &outer) <= LINEAR {
        return Some(refused(
            "a stamp has to lie inside one wall, clear of its edges and bends",
        ));
    }
    let holes = cutout::hole_outlines(wall);
    if holes.iter().any(|h| rings_apart(&ring, h) <= LINEAR) {
        return Some(refused("a stamp lies on an opening of the wall"));
    }
    let on = |o: &Stamp| rings_apart(&ring, &o.outline().outline()) <= LINEAR;
    others
        .any(on)
        .then_some(refused("two stamps lie on each other"))
}

impl SheetPart {
    pub(super) fn has_stamps(&self) -> bool {
        self.walls.iter().any(|w| !w.stamps.is_empty())
    }

    /// Refuses stamps that something else of the sheet has come upon.
    pub(super) fn check_stamps(&self) -> Result<(), SheetError> {
        for wall in &self.walls {
            for (k, stamp) in wall.stamps.iter().enumerate() {
                if let Some(why) = misfit(wall, stamp, wall.stamps[..k].iter()) {
                    return Err(why);
                }
            }
        }
        Ok(())
    }

    /// The part with an opening for every stamp that stands in one, and no
    /// stamps.
    pub(super) fn with_openings(&self) -> SheetPart {
        let mut out = self.clone();
        for wall in &mut out.walls {
            let stamps = std::mem::take(&mut wall.stamps);
            let open = stamps.iter().filter(|s| !s.is_part_way());
            let holes = open.map(|s| s.outline().reversed());
            wall.region.holes.extend(holes);
        }
        out
    }

    /// The part as its blank is cut: with the holes collars are drawn from.
    pub(super) fn with_flat_holes(&self) -> SheetPart {
        let mut out = self.clone();
        for wall in &mut out.walls {
            let holes = wall.stamps.iter().filter_map(Stamp::flat_hole);
            let cuts = holes.map(|region| super::Cut {
                tag: usize::MAX,
                region,
            });
            wall.cuts.extend(cuts);
        }
        out
    }

    /// `folded`, made of [`SheetPart::opened`], with the stamps in their
    /// openings, those pressed part way after them.
    pub(super) fn stamped(&self, folded: Solid) -> Result<Solid, SheetError> {
        let t = self.params.thickness;
        let mut pieces = vec![folded];
        for wall in &self.walls {
            for stamp in &wall.stamps {
                pieces.extend(stamp.piece(&wall.plane, self.offset, t)?);
            }
        }
        let mut solid = match pieces.len() {
            1 => pieces.remove(0),
            _ => join(&pieces),
        };
        for wall in &self.walls {
            for stamp in wall.stamps.iter().filter(|s| s.is_part_way()) {
                let (plane, rim) = stamp.seat(&wall.plane, self.offset, t);
                solid = part_way::press(&solid, &plane, &rim, stamp.height, t)?;
            }
        }
        Ok(solid)
    }

    /// Is the point `q` of wall `w` in the opening of a stamp?
    pub(super) fn in_stamp(&self, w: usize, q: DVec2) -> bool {
        let stamps = &self.walls[w].stamps;
        stamps.iter().any(|s| contains(&s.outline().outline(), q))
    }

    /// The faces of the folded solid that belong to stamps: the face, the wall
    /// and the number of the stamp in it, and the number of the face among
    /// those of the stamp, which stays while its shape does.
    pub fn stamp_faces(&self, solid: &Solid) -> Vec<(FaceId, usize, usize, usize)> {
        let mut out = self.part_way_faces(solid);
        let t = self.params.thickness;
        for (w, wall) in self.walls.iter().enumerate() {
            for (n, stamp) in wall.stamps.iter().enumerate() {
                let Ok(Some(piece)) = stamp.piece(&wall.plane, self.offset, t) else {
                    continue;
                };
                let outline = stamp.outline();
                let ring = &outline.points;
                let first = stamp.rim.segs.len();
                for (f, face) in solid.faces.iter().enumerate() {
                    let own = |o: &crate::brep::Face| {
                        o.surface == face.surface && o.reversed == face.reversed
                    };
                    if let Some(k) = piece.faces.iter().position(own) {
                        out.push((f, w, n, k));
                        continue;
                    }
                    if stamp.rest.is_empty() || !matches!(face.surface, Surface::Plane(_)) {
                        continue;
                    }
                    let Some(p) = super::inside(solid, f) else {
                        continue;
                    };
                    let h = (p - wall.plane.origin).dot(wall.plane.normal()) - self.offset;
                    if !(LINEAR..=t - LINEAR).contains(&h) {
                        continue;
                    }
                    let q = wall.plane.project(p);
                    let on = |k: &usize| {
                        let (a, b) = (ring[*k], ring[(*k + 1) % ring.len()]);
                        segment_distance(q, q, a, b) <= LINEAR
                    };
                    if let Some(k) = (first..ring.len()).find(on) {
                        out.push((f, w, n, SLIT + k - first));
                    }
                }
            }
        }
        out
    }
}

/// The wall that the point `at` of a sketch on `plane` lies over: parallel to
/// it, the nearest one.
pub fn wall_under(part: &SheetPart, plane: &Plane, at: DVec2) -> Option<usize> {
    let n = plane.normal();
    let p = plane.point(at, 0.0);
    let middle = part.offset + 0.5 * part.params.thickness;
    let far = |w: usize| {
        let own = &part.walls[w].plane;
        ((p - own.origin).dot(own.normal()) - middle).abs()
    };
    let over = |w: &usize| {
        let wall = &part.walls[*w];
        n.cross(wall.plane.normal()).length() < 1e-7
            && contains(&wall.region.outer.outline(), wall.plane.project(p))
    };
    (0..part.walls.len())
        .filter(over)
        .min_by(|a, b| far(*a).total_cmp(&far(*b)))
}

/// A place for a stamp on a sketch plane: the point, and the direction of its
/// own first axis there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StampPlace {
    pub at: DVec2,
    pub turn: f64,
}

/// `part` with a stamp of `shape` at each of `places` on `plane`, a sketch
/// plane along a wall; pressed along the normal of that plane, or against it
/// with `back`. The first has the tag `tag`, every other one the next.
pub fn stamp(
    part: &SheetPart,
    plane: &Plane,
    shape: &StampShape,
    places: &[StampPlace],
    back: bool,
    tag: usize,
) -> Result<(SheetPart, Solid), SheetError> {
    part.validate()?;
    let made = shaped(shape, part.params.thickness)?;
    let mut out = part.clone();
    for (i, place) in places.iter().enumerate() {
        let axis = DVec2::from_angle(place.turn);
        let on = |p: DVec2| plane.point(place.at + axis * p.x + axis.perp() * p.y, 0.0);
        let centre = plane.project(on(made.centre));
        let w = wall_under(part, plane, centre).ok_or(refused(
            "a stamp lies over no wall; draw its sketch on the wall it is pressed into",
        ))?;
        let to = part.walls[w].plane;
        let along = to.normal().dot(plane.normal()) > 0.0;
        let mut own = made.map(&|p| to.project(on(p)), !along);
        own.up = along != back;
        own.tag = tag + i;
        out.walls[w].stamps.push(own);
    }
    let solid = out.solid()?;
    Ok((out, solid))
}

/// Where the first stamp with the tag `tag` is, in the middle of the sheet.
pub fn stamp_middle(part: &SheetPart, tag: usize) -> Option<DVec3> {
    let height = part.offset + 0.5 * part.params.thickness;
    part.walls.iter().find_map(|w| {
        let own = w.stamps.iter().find(|s| s.tag == tag)?;
        Some(w.plane.point(own.centre, height))
    })
}

/// The stamps of tag `source` again at each of `copies`, on the walls they are
/// in. The last list has the places in `copies` of those there is no room for.
pub fn copy_stamps(
    part: &SheetPart,
    source: usize,
    copies: &[CutCopy],
) -> Result<(SheetPart, Solid, Vec<usize>), SheetError> {
    part.validate()?;
    let mut out = part.clone();
    let mut left = Vec::new();
    for (n, copy) in copies.iter().enumerate() {
        let mut whole = true;
        for (w, wall) in part.walls.iter().enumerate() {
            let (plane, m) = (wall.plane, &copy.motion);
            let normal = plane.normal();
            // The sheet itself is moved: into its own plane, its faces as they
            // were.
            let moved = m.point(plane.origin) - plane.origin;
            let stays =
                m.vector(normal).dot(normal) > 1.0 - 1e-9 && moved.dot(normal).abs() < LINEAR;
            let turned = m.vector(plane.x).cross(m.vector(plane.y)).dot(normal) < 0.0;
            for own in wall.stamps.iter().filter(|s| s.tag == source) {
                let there = |p: DVec2| plane.project(m.point(plane.point(p, 0.0)));
                let mut new = own.map(&there, turned);
                new.tag = copy.tag;
                let walls = &mut out.walls[w];
                match stays && misfit(walls, &new, walls.stamps.iter()).is_none() {
                    true => walls.stamps.push(new),
                    false => whole = false,
                }
            }
        }
        if !whole {
            left.push(n);
        }
    }
    let solid = out.solid()?;
    Ok((out, solid, left))
}

/// The stamps of both halves of a wall, each place once.
pub(super) fn both_halves(own: &[Stamp], images: Vec<Stamp>) -> Vec<Stamp> {
    let mut out = own.to_vec();
    for i in images {
        if !own.iter().any(|o| o.same_place(&i)) {
            out.push(i);
        }
    }
    out
}

/// `outline` with every sharp corner between two straight edges rounded with
/// the radius `r`.
pub fn rounded(outline: &Loop, r: f64) -> Result<Loop, SheetError> {
    let n = outline.points.len();
    if outline.segs.len() != n || n < 3 {
        return Ok(outline.clone());
    }
    let line = |j: usize| matches!(outline.segs[j], Seg::Line);
    let way = |j: usize| (outline.points[(j + 1) % n] - outline.points[j]).normalize_or_zero();
    // How much each corner takes of the edges beside it.
    let turn = |i: usize| {
        let (before, after) = ((i + n - 1) % n, i);
        if !(line(before) && line(after)) {
            return 0.0;
        }
        let (u, v) = (way(before), way(after));
        u.perp_dot(v).atan2(u.dot(v))
    };
    let takes: Vec<f64> = (0..n).map(|i| r * (turn(i).abs() / 2.0).tan()).collect();
    let mut out = Loop {
        points: Vec::new(),
        segs: Vec::new(),
        src: Vec::new(),
        kind: outline.kind,
    };
    let mut put = |p: DVec2, seg: Seg, src: usize| {
        out.points.push(p);
        out.segs.push(seg);
        out.src.push(src);
    };
    for i in 0..n {
        let j = (i + 1) % n;
        let (p, src) = (outline.points[i], outline.src[i]);
        let long = p.distance(outline.points[j]);
        if line(i) && takes[i] + takes[j] > long + LINEAR {
            return Err(refused(
                "the corner radius of the stamp is too large for its outline",
            ));
        }
        let angle = turn(i);
        if takes[i] <= LINEAR {
            put(p, outline.segs[i].clone(), src);
            continue;
        }
        let (u, v) = (way((i + n - 1) % n), way(i));
        let start = p - u * takes[i];
        let center = start + u.perp() * (r * angle.signum());
        let arc = Seg::Arc {
            center,
            radius: r,
            ccw: angle > 0.0,
        };
        put(start, arc, src);
        if long - takes[i] - takes[j] > LINEAR {
            put(p + v * takes[i], Seg::Line, src);
        }
    }
    Ok(out)
}
