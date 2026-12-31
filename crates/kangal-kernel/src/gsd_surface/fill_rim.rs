// SPDX-License-Identifier: AGPL-3.0-or-later
//! The boundary of a Fill with what each of its curves asks for
//! (docs/design/gsd-depth.md §2): a continuity with the surface it lies on.

use super::fill_sides::FillSide;
use super::track::ArcTable;
use super::{Chain, SurfError};
use crate::gsd_ops::{normal_curvature, Continuity};
use crate::surface::Surface;
use crate::tol;
use glam::{DVec2, DVec3};
use std::cell::RefCell;

/// Joints that turn less than this are smooth: no corner of the fill.
pub(super) const CORNER: f64 = 5.0 * std::f64::consts::PI / 180.0;

/// The share of a side its tension takes to come up from the corner.
pub(super) const TENSION_EASE: f64 = 0.3;

/// The closed boundary by its length, each curve with its side.
pub(super) struct Rim<'a> {
    pub arc: ArcTable,
    pub sides: &'a [FillSide],
    /// A length of the whole boundary.
    pub size: f64,
    centre: DVec3,
    /// How long the fill keeps to each side's support, 1 as by itself.
    pull: Vec<f64>,
    /// The face and the place on it last found on each side's support.
    last: RefCell<Vec<Option<(usize, DVec2)>>>,
}

/// The boundary at a place.
#[derive(Clone, Copy, Debug)]
pub(super) struct Spot {
    pub at: DVec3,
    /// The unit tangent along the boundary.
    pub t: DVec3,
    /// The curve it is on.
    pub curve: usize,
}

/// The surface a place of the boundary lies on.
#[derive(Clone, Copy)]
pub(super) struct Held<'a> {
    pub surface: &'a Surface,
    pub uv: DVec2,
    pub n: DVec3,
    /// The unit direction out of the surface's face into the fill.
    pub out: DVec3,
}

impl Held<'_> {
    /// The height of the surface's section over its tangent plane, twice
    /// per unit of parameter squared, when it is left with velocity `v`.
    pub fn bend(&self, v: DVec3) -> f64 {
        let l = v.length();
        if l <= 1e-12 {
            return 0.0;
        }
        normal_curvature(self.surface, self.uv, self.n, v / l).unwrap_or(0.0) * l * l
    }
}

impl<'a> Rim<'a> {
    pub fn new(boundary: &Chain, sides: &'a [FillSide]) -> Result<Rim<'a>, SurfError> {
        if !boundary.closed {
            return Err(SurfError::Open);
        }
        if sides.len() != boundary.curves.len() {
            return Err(SurfError::Empty);
        }
        let arc = ArcTable::new(&boundary.curves)?;
        let points = boundary.samples(16);
        let centre = points.iter().copied().sum::<DVec3>() / points.len() as f64;
        let size = points
            .iter()
            .map(|p| p.distance(centre))
            .fold(0.0, f64::max);
        Ok(Rim {
            arc,
            sides,
            size,
            centre,
            pull: vec![1.0; sides.len()],
            last: RefCell::new(vec![None; sides.len()]),
        })
    }

    /// The rim with a tension per side; sides past the list have 1.
    pub fn pulled(mut self, tensions: &[f64]) -> Rim<'a> {
        for (own, t) in self.pull.iter_mut().zip(tensions) {
            *own = *t;
        }
        self
    }

    /// The tension at a place of side `curve`, `x` along it from 0 to 1. Where
    /// two sides of different tension meet both have 1.
    pub fn tension(&self, curve: usize, x: f64) -> f64 {
        let t = self.pull[curve];
        if self.pull.iter().all(|p| *p == t) {
            return t;
        }
        1.0 + (t - 1.0) * step(x / TENSION_EASE) * step((1.0 - x) / TENSION_EASE)
    }

    /// Whether any side is pulled.
    pub fn is_pulled(&self) -> bool {
        self.pull.iter().any(|p| *p != 1.0)
    }

    /// The boundary at length `s` (round and round).
    pub fn spot(&self, s: f64) -> Spot {
        let (curve, x) = self.arc.locate(s.rem_euclid(self.arc.length()));
        self.spot_on(curve, x)
    }

    /// At the parameter `x` of curve `curve`.
    pub fn spot_on(&self, curve: usize, x: f64) -> Spot {
        let c = &self.arc.curves[curve];
        Spot {
            at: c.eval(x),
            t: c.d1(x).normalize_or_zero(),
            curve,
        }
    }

    /// The angle the boundary turns at the start of curve `k`.
    pub fn corner(&self, k: usize) -> f64 {
        let n = self.arc.curves.len();
        let a = self.arc.curves[(k + n - 1) % n].end_tangent();
        a.angle_between(self.arc.curves[k].start_tangent())
    }

    pub fn continuity(&self, curve: usize) -> Continuity {
        let side = &self.sides[curve];
        if side.faces.is_empty() {
            Continuity::Point
        } else {
            side.continuity
        }
    }

    /// The face of the support nearest to `spot` and the place on it. The one
    /// found last on this side is tried first: a surface with many spans is
    /// slow to search.
    fn on_support(&self, spot: &Spot) -> Option<(usize, DVec2)> {
        let faces = &self.sides[spot.curve].faces;
        let last = self.last.borrow()[spot.curve];
        let near = last.and_then(|(f, seed)| match &faces[f].surface {
            Surface::Bspline(b) => Some((f, b.project_from(spot.at, seed, tol::LINEAR)?)),
            _ => None,
        });
        let found = near.or_else(|| {
            faces
                .iter()
                .enumerate()
                .map(|(k, f)| {
                    let (uv, q) = f.surface.closest(spot.at);
                    (k, uv, q.distance(spot.at))
                })
                .min_by(|a, b| a.2.total_cmp(&b.2))
                .map(|(k, uv, _)| (k, uv))
        });
        self.last.borrow_mut()[spot.curve] = found;
        found
    }

    /// The support at `spot`, for a side that follows one. The fill goes on
    /// away from the material of the support's face; a support without edges
    /// there (a plane) is left the way `inward` points, else towards the
    /// middle.
    pub fn held(&self, spot: &Spot, inward: DVec3) -> Option<Held<'a>> {
        let side = &self.sides[spot.curve];
        if self.continuity(spot.curve) == Continuity::Point {
            return None;
        }
        let (f, uv) = self.on_support(spot)?;
        let face = &side.faces[f];
        let n = face.surface.normal(uv).try_normalize()?;
        let b = n.cross(spot.t).try_normalize()?;
        // The face's own edge along the boundary says where its material is.
        let edge = face
            .edges
            .iter()
            .filter(|e| e.t.dot(spot.t).abs() > 0.5)
            .map(|e| (e.at.distance(spot.at), e.into))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .filter(|e| e.0 <= 0.2 * self.size)
            .map_or(0.0, |e| -e.1.dot(b));
        let sign = [
            edge,
            inward.normalize_or_zero().dot(b),
            (self.centre - spot.at).normalize_or_zero().dot(b),
        ]
        .into_iter()
        .find(|x| x.abs() > 1e-3)
        .unwrap_or(1.0)
        .signum();
        Some(Held {
            surface: &face.surface,
            uv,
            n,
            out: b * sign,
        })
    }

    /// The direction `d` into the fill turned to continue the support, `pull`
    /// times as fast as it is, with the same share along the boundary.
    pub fn steered(&self, spot: &Spot, d: DVec3, pull: f64) -> DVec3 {
        match self.held(spot, d) {
            None => d,
            Some(h) => {
                let along = spot.t * d.dot(spot.t);
                along + h.out * ((d - along).length() * pull)
            }
        }
    }
}

/// `x³(10 - 15x + 6x²)`: 0 to 1, flat to the second order at both ends.
pub(crate) fn step(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    x * x * x * (10.0 - 15.0 * x + 6.0 * x * x)
}
