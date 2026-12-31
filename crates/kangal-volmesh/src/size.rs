// SPDX-License-Identifier: AGPL-3.0-or-later
//! The size field: target edge length at any point.
//!
//! Every size comes from a source, a shape with a size `h_i` that grows
//! away from it: `h_i + s d_i(x)`, `d_i` the distance and `s = g - 1` for the
//! growth rate `g`, so neighbouring elements differ by about the factor `g`.
//! Three groups of sources are combined at a point:
//!
//! 1. **automatic** sizes (the global size, curvature): the smallest;
//! 2. **lifts** (the pieces of an edge with a coarse number of divisions)
//!    raise the automatic size near them: `h_i - s d_i(x)`, the largest;
//! 3. **controls** (sizes asked for at a place): the smallest, below 1 and 2.
//!
//! The result stays between the smallest and the largest size. Without lifts
//! this is the minimum over all sources and the global size.
//!
//! Design: `docs/design/mesh-sizing.md`.

use crate::body_sizes::BodySize;
use crate::sources::{Shape, Source, SourceTree};
use glam::{DVec2, DVec3};
use kangal_geom::surface::Surface;

/// Largest growth per unit of distance around a control that may be small
/// against the elements: with a steeper one an element much larger than the
/// control would not notice it.
const CONTROL_SLOPE: f64 = 0.75;

/// Smallest decrease per unit of distance of a lift: a coarse edge must not
/// coarsen the whole part.
const LIFT_SLOPE: f64 = 1.0;

#[derive(Clone, Debug)]
pub struct SizeField {
    /// The size far from every source.
    pub global: f64,
    pub min: f64,
    pub growth: f64,
    automatic: SourceTree,
    lifts: SourceTree,
    controls: SourceTree,
    /// Controls too: few, and each a search of its own.
    bodies: Vec<BodySize>,
    /// Largest size anywhere: `global`, or the largest lift.
    top: f64,
    /// Smallest size given to [`SizeField::control`].
    finest: f64,
}

impl SizeField {
    pub fn new(global: f64, min: f64, growth: f64) -> SizeField {
        SizeField {
            global,
            min: min.min(global),
            growth: growth.max(1.0 + 1e-6),
            automatic: SourceTree::default(),
            lifts: SourceTree::default(),
            controls: SourceTree::default(),
            bodies: Vec::new(),
            top: global,
            finest: f64::INFINITY,
        }
    }

    /// Add an automatic triangle source of size `h` (a segment: repeat a
    /// corner).
    pub fn add(&mut self, tri: [DVec3; 3], h: f64) {
        let h = h.max(self.min);
        if h >= self.global * 0.999 {
            return;
        }
        self.automatic.push(Source {
            shape: Shape::Triangle(tri),
            h,
            slope: self.growth - 1.0,
        });
    }

    /// Add a triangle of a face with a size of its own.
    pub(crate) fn face_control(&mut self, tri: [DVec3; 3], h: f64) {
        let h = h.max(self.min);
        // About the global size is the global size; it only counts where a
        // lift raises that.
        let h = if h >= self.global * 0.999 {
            h.max(self.global)
        } else {
            h
        };
        self.controls.push(Source {
            shape: Shape::Triangle(tri),
            h,
            slope: self.growth - 1.0,
        });
    }

    /// Add a control of size `h` on a shape that may be small.
    pub(crate) fn control(&mut self, shape: Shape, h: f64) {
        let h = h.max(self.min);
        self.finest = self.finest.min(h);
        self.controls.push(Source {
            shape,
            h,
            slope: (self.growth - 1.0).min(CONTROL_SLOPE),
        });
    }

    /// Add a control inside a body.
    pub(crate) fn control_in_body(&mut self, mut body: BodySize) {
        body.size = body.size.max(self.min);
        self.finest = self.finest.min(body.size);
        self.bodies.push(body);
    }

    /// Raise the automatic size to `h` on the segment `a-b`.
    pub(crate) fn lift(&mut self, a: DVec3, b: DVec3, h: f64) {
        if h <= self.global {
            return;
        }
        self.top = self.top.max(h);
        // The tree finds minima: the negative of `h - slope * distance`.
        self.lifts.push(Source {
            shape: Shape::Triangle([a, b, b]),
            h: -h,
            slope: (self.growth - 1.0).max(LIFT_SLOPE),
        });
    }

    /// Build the search trees; call after the last source.
    pub fn finish(&mut self) {
        self.automatic.build();
        self.lifts.build();
        self.controls.build();
    }

    /// The smallest size of a control below the global size, if any.
    pub(crate) fn finest_control(&self) -> Option<f64> {
        (self.finest < self.global).then_some(self.finest)
    }

    /// Whether a lift decides over the automatic size at `p`.
    pub(crate) fn lifted(&self, p: DVec3) -> bool {
        !self.lifts.is_empty() && {
            let h = self.automatic.lowest(p, self.global);
            self.lifts.lowest(p, -h) < -h
        }
    }

    /// Target edge length at `p`.
    pub fn at(&self, p: DVec3) -> f64 {
        let mut h = self.automatic.lowest(p, self.global);
        if !self.lifts.is_empty() {
            h = -self.lifts.lowest(p, -h);
        }
        h = self.controls.lowest(p, h);
        let slope = (self.growth - 1.0).min(CONTROL_SLOPE);
        for b in &self.bodies {
            h = b.lowest(p, slope, h);
        }
        h.clamp(self.min, self.top)
    }
}

/// Edge length that keeps the chord of an arc of radius `r` within `sag`
/// of the arc and turns by at most `max_turn` radians per element.
pub fn curvature_size(r: f64, sag: f64, max_turn: f64) -> f64 {
    let by_sag = if sag < r {
        2.0 * (2.0 * r * sag - sag * sag).sqrt()
    } else {
        2.0 * r
    };
    by_sag.min(r * max_turn)
}

/// Largest absolute principal curvature of `s` at `uv` (fundamental forms).
pub(crate) fn max_curvature(s: &Surface, uv: DVec2) -> f64 {
    let [su, sv] = s.d1(uv);
    let [suu, suv, svv] = s.d2(uv);
    let n = su.cross(sv);
    let nl = n.length();
    if nl <= 1e-300 || !nl.is_finite() {
        return 0.0;
    }
    let n = n / nl;
    let (e, f, g) = (su.dot(su), su.dot(sv), sv.dot(sv));
    let (l, m, nn) = (suu.dot(n), suv.dot(n), svv.dot(n));
    let det = e * g - f * f;
    if det <= 1e-300 {
        return 0.0;
    }
    let h = (e * nn - 2.0 * f * m + g * l) / (2.0 * det);
    let k = (l * nn - m * m) / det;
    let k1 = h.abs() + (h * h - k).max(0.0).sqrt();
    if k1.is_finite() {
        k1
    } else {
        0.0
    }
}

#[cfg(test)]
#[path = "size_tests.rs"]
mod tests;
