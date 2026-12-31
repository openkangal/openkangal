// SPDX-License-Identifier: AGPL-3.0-or-later
//! Liquid that comes in through a flat area: one layer of parcels after the
//! other, which keep their speed until they are clear of it.

use super::Study;
use crate::error::ParticleError;
use glam::DVec3;

#[derive(Clone, Debug)]
pub struct Inflow {
    pub name: String,
    /// Flat.
    pub area: Vec<[DVec3; 3]>,
    /// m/s.
    pub velocity: DVec3,
    /// s; it may never end.
    pub from: f64,
    pub to: f64,
}

impl Inflow {
    pub(super) fn check(&self) -> Result<(), ParticleError> {
        let name = &self.name;
        let good = self.velocity.is_finite() && self.from.is_finite() && !self.to.is_nan();
        if !good || self.flow() <= 0.0 {
            return ParticleError::input(format!("{name}: nothing comes through its area"));
        }
        Ok(())
    }

    /// Twice the area, square to it.
    fn doubled(&self) -> DVec3 {
        let of = |t: &[DVec3; 3]| (t[1] - t[0]).cross(t[2] - t[0]);
        let first = self.area.first().map_or(DVec3::ZERO, of);
        let same = |v: DVec3| if v.dot(first) < 0.0 { -v } else { v };
        self.area.iter().map(|t| same(of(t))).sum()
    }

    /// m³/s.
    pub fn flow(&self) -> f64 {
        0.5 * self.doubled().dot(self.velocity).abs()
    }

    /// m³ that should have come in up to `time`.
    pub fn wanted(&self, time: f64) -> f64 {
        self.flow() * (time.min(self.to) - self.from).max(0.0)
    }
}

/// An inflow at work.
#[derive(Clone, Debug)]
pub(super) struct Coming {
    of: usize,
    /// The places of a layer on the area.
    layer: Vec<DVec3>,
    /// Layers that came so far.
    layers: usize,
    /// s between two layers.
    every: f64,
}

/// A parcel that comes in.
#[derive(Clone, Copy, Debug)]
pub(super) struct Entering {
    pub at: DVec3,
    pub velocity: DVec3,
    /// Up to this time it keeps its speed, s.
    pub free_at: f64,
}

impl Coming {
    pub fn new(study: &Study, of: usize) -> Coming {
        let inflow = &study.inflows[of];
        let layer = places(inflow, study.spacing);
        let every = layer.len() as f64 * study.spacing.powi(3) / inflow.flow();
        Coming {
            of,
            layer,
            layers: 0,
            every,
        }
    }

    /// When the next layer comes, s.
    pub fn again(&self, study: &Study) -> f64 {
        let inflow = &study.inflows[self.of];
        let next = inflow.from + self.layers as f64 * self.every;
        if next < inflow.to {
            next
        } else {
            f64::INFINITY
        }
    }

    pub fn enter(&mut self, study: &Study, time: f64, reach: f64) -> Vec<Entering> {
        let inflow = &study.inflows[self.of];
        let speed = inflow.velocity.length();
        let mut out = Vec::new();
        while time >= self.again(study) {
            // A little of the way is done when it is noticed.
            let late = time - self.again(study);
            let way = inflow.velocity * (late + 0.5 * study.spacing / speed);
            out.extend(self.layer.iter().map(|p| Entering {
                at: *p + way,
                velocity: inflow.velocity,
                free_at: time + (reach + study.spacing) / speed,
            }));
            self.layers += 1;
        }
        out
    }

    /// Parcels that came so far.
    pub fn came(&self) -> usize {
        self.layers * self.layer.len()
    }
}

/// A square lattice on the area; its middle when it is smaller than a parcel.
fn places(inflow: &Inflow, spacing: f64) -> Vec<DVec3> {
    let normal = inflow.doubled().normalize_or_zero();
    let along = normal.any_orthonormal_vector();
    let across = normal.cross(along);
    let origin = inflow.area[0][0];
    let flat = |p: DVec3| [(p - origin).dot(along), (p - origin).dot(across)];
    let area: Vec<[[f64; 2]; 3]> = inflow.area.iter().map(|t| t.map(flat)).collect();
    let all = || area.iter().flatten();
    let lo = [0, 1].map(|k| all().map(|p| p[k]).fold(f64::INFINITY, f64::min));
    let hi = [0, 1].map(|k| all().map(|p| p[k]).fold(f64::NEG_INFINITY, f64::max));
    let counts = [0, 1].map(|k| ((hi[k] - lo[k]) / spacing).round().max(1.0) as usize);
    // In the middle of the area, and off the sides of the triangles.
    let at = |k: usize, i: usize| {
        let half = 0.5 * counts[k] as f64;
        0.5 * (lo[k] + hi[k]) + (i as f64 + 0.500_123 - half) * spacing
    };
    let mut out = Vec::new();
    for j in 0..counts[1] {
        for i in 0..counts[0] {
            let p = [at(0, i), at(1, j)];
            if area.iter().any(|t| holds(t, p)) {
                out.push(origin + along * p[0] + across * p[1]);
            }
        }
    }
    if out.is_empty() {
        let whole: DVec3 = inflow.area.iter().flatten().sum();
        out.push(whole / (3 * inflow.area.len()) as f64);
    }
    out
}

fn holds(t: &[[f64; 2]; 3], p: [f64; 2]) -> bool {
    let side =
        |a: [f64; 2], b: [f64; 2]| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
    let all = [side(t[0], t[1]), side(t[1], t[2]), side(t[2], t[0])];
    all.iter().all(|v| *v >= 0.0) || all.iter().all(|v| *v <= 0.0)
}
