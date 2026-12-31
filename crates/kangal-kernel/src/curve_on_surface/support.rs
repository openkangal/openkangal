// SPDX-License-Identifier: AGPL-3.0-or-later
//! The support of a curve: one surface without borders, or several faces
//! that meet at their edges, and straight walks (geodesics) over it
//! (docs/design/wireframe.md, Parallel Curve).
//!
//! A walk goes in short steps, each laid back onto the face it is on, its
//! direction turned as the face's normal turns. At the border of a face it
//! stops on the edge and goes on over the face beside it, at the same angle
//! to the edge: also over a crease a walk is what it would be with the faces
//! rolled out flat.

use crate::boolean::chart::{FaceChart, Where};
use crate::brep::{FaceId, Solid};
use crate::surface::Surface;
use crate::tol;
use crate::wireframe::WireError;
use glam::{DQuat, DVec3};

/// Steps a walk is divided into.
const STEPS: f64 = 24.0;
/// The most steps: a straight distance is reached later than the way of the
/// same length, and a border costs a step.
const MOST_STEPS: usize = 256;
/// Parts of a way typed in.
const PARTS: usize = 16;
/// Halvings that find a border within a step.
const HALVINGS: usize = 32;
/// The most borders crossed within one step.
const CROSSINGS: usize = 6;

struct Patch {
    surface: Surface,
    /// -1 when the face looks the other way of its surface.
    flip: f64,
    /// `None`: the surface without borders.
    chart: Option<FaceChart>,
}

/// A surface or faces that curves run over.
pub struct Support {
    patches: Vec<Patch>,
}

/// A place on a support.
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    face: usize,
    pub point: DVec3,
    /// Unit; the side the face looks to.
    pub normal: DVec3,
}

/// How far a walk goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reach {
    /// Along the support.
    Along(f64),
    /// Until it is this far from its start in a straight line.
    Straight(f64),
}

impl Support {
    /// The surface without borders.
    pub fn surface(surface: &Surface) -> Support {
        Support {
            patches: vec![Patch {
                surface: surface.clone(),
                flip: 1.0,
                chart: None,
            }],
        }
    }

    /// The faces, each within its borders.
    pub fn faces<'a>(
        faces: impl IntoIterator<Item = (&'a Solid, FaceId)>,
    ) -> Result<Support, WireError> {
        let patches = faces
            .into_iter()
            .map(|(solid, f)| {
                let face = solid
                    .faces
                    .get(f)
                    .ok_or(WireError::BadValue("unknown face"))?;
                let chart = FaceChart::new(&solid.vertices, &solid.edges, face)
                    .map_err(|e| WireError::Face(e.to_string()))?;
                Ok(Patch {
                    surface: face.surface.clone(),
                    flip: if face.reversed { -1.0 } else { 1.0 },
                    chart: Some(chart),
                })
            })
            .collect::<Result<Vec<_>, WireError>>()?;
        if patches.is_empty() {
            return Err(WireError::Empty);
        }
        Ok(Support { patches })
    }

    /// The foot of `p` on patch `face`, when the face holds it.
    fn on(&self, face: usize, p: DVec3) -> Option<Spot> {
        let patch = &self.patches[face];
        let (uv, point) = patch.surface.closest(p);
        if !point.is_finite() {
            return None;
        }
        if let Some(chart) = &patch.chart {
            if chart.contains(point) == Where::Out {
                return None;
            }
        }
        let normal = patch.surface.normal(uv).try_normalize()? * patch.flip;
        Some(Spot {
            face,
            point,
            normal,
        })
    }

    /// The places of the support within `reach` of `p`, one per face.
    fn around(&self, p: DVec3, reach: f64) -> Vec<Spot> {
        (0..self.patches.len())
            .filter_map(|k| self.on(k, p))
            .filter(|s| s.point.distance(p) <= reach)
            .collect()
    }

    /// The place of the support nearest `p`.
    pub fn nearest(&self, p: DVec3) -> Option<Spot> {
        (0..self.patches.len())
            .filter_map(|k| self.on(k, p))
            .min_by(|a, b| a.point.distance(p).total_cmp(&b.point.distance(p)))
    }

    /// Does the support pass `p` within `reach`?
    pub fn holds(&self, p: DVec3, reach: f64) -> bool {
        (0..self.patches.len()).any(|k| self.on(k, p).is_some_and(|s| s.point.distance(p) <= reach))
    }

    /// The place at `p` from which the walk to the side of the tangent `t`
    /// starts (`side` positive: the left of `t` seen from the normal), with
    /// its direction. On an edge the face the walk goes over is taken.
    pub fn beside(&self, p: DVec3, t: DVec3, side: f64, reach: f64) -> Option<(Spot, DVec3)> {
        let mut first = None;
        for spot in self.around(p, reach) {
            let Some(dir) = spot.normal.cross(t).try_normalize() else {
                continue;
            };
            let dir = dir * side.signum();
            let near = (100.0 * reach).max(1e-3);
            if self.on(spot.face, spot.point + dir * near).is_some() {
                return Some((spot, dir));
            }
            first = first.or(Some((spot, dir)));
        }
        first
    }

    /// The place at `p` and the direction `t` laid into the support there.
    pub fn along(&self, p: DVec3, t: DVec3, reach: f64) -> Option<(Spot, DVec3)> {
        let laid = |s: &Spot| (t - s.normal * t.dot(s.normal)).try_normalize();
        let mut first = None;
        for spot in self.around(p, reach) {
            let Some(dir) = laid(&spot) else { continue };
            let near = (100.0 * reach).max(1e-3);
            if self.on(spot.face, spot.point + dir * near).is_some() {
                return Some((spot, dir));
            }
            first = first.or(Some((spot, dir)));
        }
        first
    }

    /// The walk from `spot` in direction `dir` (unit, in the support) as far
    /// as `reach` says: where it ends and its direction there. `None` when
    /// it runs off the support first.
    pub fn walk(&self, spot: Spot, dir: DVec3, reach: Reach) -> Option<(Spot, DVec3)> {
        let start = spot.point;
        let (total, straight) = match reach {
            Reach::Along(d) => (d, false),
            Reach::Straight(d) => (d, true),
        };
        if total <= 0.0 {
            return Some((spot, dir));
        }
        let h = total / STEPS;
        let (mut at, mut dir, mut gone) = (spot, dir, 0.0);
        for _ in 0..MOST_STEPS {
            let step = if straight { h } else { h.min(total - gone) };
            let (next, turned, length) = self.step(at, dir, step, 0)?;
            if length <= 1e-3 * step {
                return None;
            }
            if straight && next.point.distance(start) >= total {
                return self.to_distance(at, dir, step, start, total);
            }
            (at, dir) = (next, turned);
            gone += length;
            if !straight && total - gone <= 1e-9 * total {
                return Some((at, dir));
            }
        }
        None
    }

    /// Straight over the support from `p`: `first` along `dir`, then `second`
    /// square to it, to the left seen from the normal; lengths below 0 go the
    /// other way. On a bent support the order counts. `None` when `p` is
    /// farther than `reach` off, `dir` stands square to the support there, or
    /// the way runs off it.
    pub fn walk_two(
        &self,
        p: DVec3,
        dir: DVec3,
        [first, second]: [f64; 2],
        reach: f64,
    ) -> Option<Spot> {
        let (mut at, mut way) = self.along(p, dir, reach)?;
        for (k, by) in [first, second].into_iter().enumerate() {
            if k == 1 {
                way = at.normal.cross(way);
            }
            let mut go = way * by.signum();
            // Many short walks: the error falls with the square of the step.
            for _ in 0..PARTS {
                (at, go) = self.walk(at, go, Reach::Along(by.abs() / PARTS as f64))?;
            }
            way = go * by.signum();
        }
        Some(at)
    }

    /// The end of a walk whose last step, at most `step` long, brings it to
    /// `total` from `start` in a straight line.
    fn to_distance(
        &self,
        at: Spot,
        dir: DVec3,
        step: f64,
        start: DVec3,
        total: f64,
    ) -> Option<(Spot, DVec3)> {
        let (mut lo, mut hi) = (0.0, step);
        let mut below = at.point.distance(start) - total;
        let mut above = self.step(at, dir, step, 0)?.0.point.distance(start) - total;
        let mut best = None;
        for k in 0..40 {
            // Between the two by their values; halved now and then, so that
            // a bent way cannot hold it up.
            let s = if k % 4 == 3 || above - below <= 0.0 {
                0.5 * (lo + hi)
            } else {
                lo - below * (hi - lo) / (above - below)
            };
            let (spot, turned, _) = self.step(at, dir, s, 0)?;
            let miss = spot.point.distance(start) - total;
            best = Some((spot, turned));
            if miss.abs() <= 1e-10 * total.max(1.0) {
                break;
            }
            if miss < 0.0 {
                (lo, below) = (s, miss);
            } else {
                (hi, above) = (s, miss);
            }
        }
        best
    }

    /// One step: where it leads, the direction there and the length of the
    /// way along the support.
    fn step(&self, at: Spot, dir: DVec3, h: f64, crossed: usize) -> Option<(Spot, DVec3, f64)> {
        let turned = |to: &Spot| {
            let d = DQuat::from_rotation_arc(at.normal, to.normal) * dir;
            (d - to.normal * d.dot(to.normal)).normalize_or(dir)
        };
        // The way along the support over a chord: an arc that turns as the
        // direction does.
        let length = |to: &Spot, there: DVec3| {
            let half = 0.5 * dir.angle_between(there);
            let bend = if half > 1e-6 { half / half.sin() } else { 1.0 };
            at.point.distance(to.point) * bend
        };
        if let Some(to) = self.on(at.face, at.point + dir * h) {
            let there = turned(&to);
            return Some((to, there, length(&to, there)));
        }
        if crossed >= CROSSINGS || self.patches.len() < 2 {
            return None;
        }
        // To the border, then on over the face beside.
        let (mut lo, mut hi, mut edge) = (0.0, 1.0, at);
        for _ in 0..HALVINGS {
            let f = 0.5 * (lo + hi);
            match self.on(at.face, at.point + dir * (h * f)) {
                Some(s) => (lo, edge) = (f, s),
                None => hi = f,
            }
        }
        let there = turned(&edge);
        let gone = length(&edge, there);
        let rest = (1.0 - lo) * h;
        let near = 10.0 * tol::LINEAR;
        for k in (0..self.patches.len()).filter(|&k| k != at.face) {
            let Some(beside) = self.on(k, edge.point) else {
                continue;
            };
            if beside.point.distance(edge.point) > near {
                continue;
            }
            let d = DQuat::from_rotation_arc(edge.normal, beside.normal) * there;
            let Some(d) = (d - beside.normal * d.dot(beside.normal)).try_normalize() else {
                continue;
            };
            // A face the way does not enter is not the one beside it here.
            let into = rest.min((100.0 * near).max(1e-3));
            if self.on(k, beside.point + d * into).is_none() {
                continue;
            }
            if let Some((to, dir, more)) = self.step(beside, d, rest, crossed + 1) {
                return Some((to, dir, gone + more));
            }
        }
        None
    }
}
