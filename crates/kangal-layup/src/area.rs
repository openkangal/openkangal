// SPDX-License-Identifier: AGPL-3.0-or-later
//! Areas on a skin: closed contours of sides, with corners between them.
//!
//! A side is a row of points on the skin, close enough together that the
//! straight lines between them stay within the tolerance it was read with.
//! Whether a place lies inside is asked of the nearest piece of the contour,
//! and "near" counts along the skin: a contour right across a gap, on the
//! other flange of a narrow channel, does not answer for this one.

use crate::error::LayupError;
use crate::skin::{Skin, Spot};
use glam::DVec3;
use kangal_kernel::tol;
use serde::{Deserialize, Serialize};

/// Ends closer than this (mm) meet.
pub(crate) const MEET: f64 = 100.0 * tol::LINEAR;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Side {
    /// At least two, both ends among them.
    pub points: Vec<DVec3>,
}

impl Side {
    pub fn start(&self) -> DVec3 {
        self.points[0]
    }

    pub fn end(&self) -> DVec3 {
        self.points[self.points.len() - 1]
    }

    pub fn length(&self) -> f64 {
        self.points.windows(2).map(|w| w[0].distance(w[1])).sum()
    }

    pub fn reversed(&self) -> Side {
        Side {
            points: self.points.iter().rev().copied().collect(),
        }
    }
}

/// Sides one after another, the last one ending where the first one starts.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Loop {
    pub sides: Vec<Side>,
}

impl Loop {
    pub fn new(sides: Vec<Side>) -> Result<Loop, LayupError> {
        let n = sides.len();
        if n == 0 || sides.iter().any(|s| s.points.len() < 2) {
            return Err(LayupError::NoArea);
        }
        for (i, side) in sides.iter().enumerate() {
            let (at, next) = (side.end(), sides[(i + 1) % n].start());
            let gap = at.distance(next);
            if gap > MEET {
                return Err(LayupError::Open { at, gap });
            }
        }
        Ok(Loop { sides })
    }

    /// Straight sides through corners, each put on the skin in pieces of
    /// `step`.
    pub fn through(skin: &Skin, corners: &[DVec3], step: f64) -> Result<Loop, LayupError> {
        let n = corners.len();
        if n < 3 || !(step > 0.0) {
            return Err(LayupError::NoArea);
        }
        let side = |i: usize| {
            let (a, b) = (corners[i], corners[(i + 1) % n]);
            let pieces = ((b - a).length() / step).ceil().max(1.0) as usize;
            let point = |k: usize| skin.at(a.lerp(b, k as f64 / pieces as f64), None).point;
            Side {
                points: (0..=pieces).map(point).collect(),
            }
        };
        Loop::new((0..n).map(side).collect())
    }

    /// All points around, none twice.
    pub fn points(&self) -> impl Iterator<Item = DVec3> + '_ {
        let own = |s: &'_ Side| s.points.len() - 1;
        self.sides
            .iter()
            .flat_map(move |s| s.points[..own(s)].iter().copied())
    }

    pub fn reversed(&self) -> Loop {
        Loop {
            sides: self.sides.iter().rev().map(Side::reversed).collect(),
        }
    }
}

/// What lies to the left of all its contours, seen from the top.
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct Area {
    pub loops: Vec<Loop>,
    /// The whole skin.
    whole: bool,
}

/// The place of the contour nearest to a point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Nearest {
    pub point: DVec3,
    pub distance: f64,
    pub inside: bool,
    /// Unit length, the way the contour runs there.
    pub along: DVec3,
}

/// How near the points of the edge of a skin follow it, mm.
const EDGE_CLOSE: f64 = 0.01;

/// How much farther a place counts that lies above or below the skin instead
/// of along it.
const ACROSS: f64 = 4.0;

impl Area {
    /// The first contour is the outer one, the others are holes; all are
    /// turned the right way round.
    pub fn new(skin: &Skin, loops: Vec<Loop>) -> Result<Area, LayupError> {
        let turned = |(n, l): (usize, Loop)| {
            let outer = turns_left(skin, &l)?;
            Ok(if outer == (n == 0) { l } else { l.reversed() })
        };
        let loops: Vec<Loop> = loops
            .into_iter()
            .enumerate()
            .map(turned)
            .collect::<Result<_, LayupError>>()?;
        if loops.is_empty() {
            return Err(LayupError::NoArea);
        }
        Ok(Area {
            loops,
            whole: false,
        })
    }

    /// Contours that are turned the right way already.
    pub(crate) fn turned(loops: Vec<Loop>, whole: bool) -> Area {
        Area { loops, whole }
    }

    /// Does it cover all of the skin it was made on?
    pub fn is_whole(&self) -> bool {
        self.whole
    }

    fn pieces(&self) -> impl Iterator<Item = [DVec3; 2]> + '_ {
        let sides = self.loops.iter().flat_map(|l| &l.sides);
        sides.flat_map(|s| s.points.windows(2).map(|w| [w[0], w[1]]))
    }

    /// The nearest place of the contour to a point of the skin, with the
    /// normal there.
    pub fn nearest(&self, p: DVec3, normal: DVec3) -> Option<Nearest> {
        let mut best: Option<(f64, Nearest)> = None;
        // The side of the pieces that meet in the nearest corner: the one the
        // point lies most to the side of answers.
        let mut side = 0.0f64;
        for [a, b] in self.pieces() {
            let along = b - a;
            let length = along.length_squared();
            if length <= 0.0 {
                continue;
            }
            let t = ((p - a).dot(along) / length).clamp(0.0, 1.0);
            let q = a + along * t;
            let off = p - q;
            let distance = off.length();
            let across = if distance > 0.0 {
                off.dot(normal) / distance
            } else {
                0.0
            };
            let counted = distance * (1.0 + ACROSS * across * across);
            let left = normal.cross(along).dot(off) / length.sqrt();
            let nearest = best.map_or(f64::INFINITY, |(d, _)| d);
            let same = best.is_some() && (counted - nearest).abs() <= 1e-9 * (1.0 + nearest);
            if same && left.abs() <= side.abs() {
                continue;
            }
            if same || counted < nearest {
                side = left;
                let own = Nearest {
                    point: q,
                    distance,
                    inside: left >= 0.0,
                    along: along / length.sqrt(),
                };
                best = Some((counted.min(nearest), own));
            }
        }
        best.map(|(_, n)| n)
    }

    /// Does it lie within `by` of a place? One off the skin is in no area on it,
    /// though it may lie to the left of the nearest piece of a contour.
    pub(crate) fn reaches(&self, spot: &Spot, by: f64) -> bool {
        let near = self.nearest(spot.point, spot.normal);
        near.is_some_and(|n| (n.inside && spot.inside) || n.distance <= by)
    }

    /// The contour itself belongs to it.
    pub fn contains(&self, p: DVec3, normal: DVec3) -> bool {
        self.nearest(p, normal)
            .is_some_and(|n| n.inside || n.distance <= MEET)
    }
}

/// Does the inside lie to the left? On one face its parameters say it, however
/// far the contour goes round. On several faces the edge of the skin says it.
/// Without an edge it is the area under the loop seen along the mean normal of
/// its points.
fn turns_left(skin: &Skin, l: &Loop) -> Result<bool, LayupError> {
    let points: Vec<DVec3> = l.points().collect();
    let normals = points.iter().map(|p| skin.at(*p, None).normal);
    let normal: DVec3 = normals.sum();
    let middle = points.iter().sum::<DVec3>() / points.len() as f64;
    let around = points.iter().zip(points.iter().cycle().skip(1));
    let area: DVec3 = around.map(|(a, b)| (*a - middle).cross(*b - middle)).sum();
    let size = points
        .iter()
        .map(|p| p.distance(middle))
        .fold(0.0, f64::max);
    let least = 1e-9 * size * size;
    if area.length() <= least {
        return Err(LayupError::NoArea);
    }
    if let Some(twice) = skin.turn_on_face(&points) {
        return Ok(twice > 0.0);
    }
    if let Some(left) = runs_with_edge(skin, l) {
        return Ok(left);
    }
    let twice = area.dot(normal.normalize_or_zero());
    if twice.abs() <= least {
        return Err(LayupError::NoArea);
    }
    Ok(twice > 0.0)
}

/// Places around a contour that are asked for the edge of the skin.
const ASKED: f64 = 256.0;

/// Does the loop run the way the outer edge of the skin does where the two are
/// nearest? That edge has the skin to its left and lies on or outside of every
/// contour, so a contour with its inside to the left runs along with it. The
/// directions say so where the contour lies on the edge as well, where no side
/// can be told. A place where they cross counts as farther. `None` without an
/// edge.
fn runs_with_edge(skin: &Skin, l: &Loop) -> Option<bool> {
    let whole = Area::whole(skin, EDGE_CLOSE).ok()?;
    let around = |l: &Loop| l.sides.iter().map(Side::length).sum::<f64>();
    let longest = |a: &Loop, b: &Loop| around(a).total_cmp(&around(b));
    let edge = Area::turned(vec![whole.loops.into_iter().max_by(longest)?], false);
    let apart = around(l) / ASKED;
    let mut best: Option<(f64, bool)> = None;
    let pieces = l.sides.iter().flat_map(|s| s.points.windows(2));
    for (a, b) in pieces.map(|w| (w[0], w[1])) {
        let along = (b - a).normalize_or_zero();
        let places = (a.distance(b) / apart).ceil().max(1.0) as usize;
        for n in 0..places {
            let p = a.lerp(b, (n as f64 + 0.5) / places as f64);
            let spot = skin.at(p, None);
            let near = edge.nearest(spot.point, spot.normal)?;
            let with = along.dot(near.along);
            let counted = (near.distance + EDGE_CLOSE) / with.abs();
            if with != 0.0 && best.is_none_or(|(least, _)| counted < least) {
                best = Some((counted, with > 0.0));
            }
        }
    }
    best.map(|(_, with)| with)
}
