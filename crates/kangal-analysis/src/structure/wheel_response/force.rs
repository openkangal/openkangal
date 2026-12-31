// SPDX-License-Identifier: AGPL-3.0-or-later
//! Loads that stand around a wheel, as forces on the waves of a sector.
//!
//! `count` equal loads around the wheel push on a place at the angle `a` from
//! the first sector with `P_m cos(m count (a + W t))`, `m` = 1, 2, ... So the
//! phase runs along the sector too, taken at each node.

use super::super::loads::body_loads;
use super::super::{BodyFace, Load, Structure, WheelPlan};
use crate::{Action, AnalysisError, Meshed};
use glam::DVec3;
use kangal_fe::loaded::WheelWave;
use kangal_response::Complex;

/// Which way a load pushes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Acts {
    /// Square to the faces, into the part.
    Into,
    /// Along the axis.
    Along,
    /// Around the axis, with the turning.
    Around,
}

/// Loads evenly around a wheel, all the same, such as the vanes a wheel turns
/// past, brake pads or the teeth of the other gear.
#[derive(Clone, Debug, PartialEq)]
pub struct RoundLoad {
    pub faces: Vec<BodyFace>,
    pub acts: Acts,
    /// How many stand around the wheel.
    pub count: usize,
    /// MPa on the faces: the amplitude that comes `count` times a turn, twice
    /// as often, and so on.
    pub amplitudes: Vec<f64>,
}

impl RoundLoad {
    pub(super) fn is_usable(&self) -> bool {
        let sound = |a: &f64| a.is_finite() && *a >= 0.0;
        self.count > 0
            && !self.faces.is_empty()
            && !self.amplitudes.is_empty()
            && self.amplitudes.iter().all(sound)
    }

    /// The amplitude that comes `order` times a turn, MPa.
    fn at(&self, order: usize) -> f64 {
        let m = order / self.count;
        let whole = order % self.count == 0 && m > 0;
        let own = whole.then(|| self.amplitudes.get(m - 1)).flatten();
        own.copied().unwrap_or(0.0)
    }
}

/// The forces of a load of 1 MPa on the nodes.
struct Unit {
    forces: Vec<DVec3>,
}

/// The loads of a plan on the mesh of its sector.
pub(super) struct Forces<'a> {
    loads: &'a [RoundLoad],
    units: Vec<Unit>,
    /// The angle of each node about the axis.
    angles: Vec<f64>,
}

impl<'a> Forces<'a> {
    pub fn new(
        structure: &Structure,
        meshed: &Meshed,
        wheel: &WheelPlan,
        loads: &'a [RoundLoad],
    ) -> Result<Forces<'a>, AnalysisError> {
        let axis = wheel.direction.normalize();
        let nodes = meshed.mesh.nodes.iter().map(|p| DVec3::from(*p));
        let out: Vec<DVec3> = nodes
            .map(|p| (p - wheel.point).reject_from_normalized(axis))
            .collect();
        let first = axis.any_orthonormal_vector();
        let second = axis.cross(first);
        let angles = out.iter().map(|r| r.dot(second).atan2(r.dot(first)));
        let on = |action: Action, faces: &[BodyFace]| -> Result<Vec<DVec3>, AnalysisError> {
            let faces = faces.to_vec();
            let own = [Load::Faces { action, faces }];
            let mesh = std::slice::from_ref(&*meshed.mesh);
            let made = body_loads(structure, mesh, &own)?.swap_remove(0);
            Ok(crate::compute::vectors(&made.forces))
        };
        let unit = |l: &RoundLoad| -> Result<Unit, AnalysisError> {
            let pressed = on(Action::Pressure(1.0), &l.faces)?;
            if l.acts == Acts::Into {
                return Ok(Unit { forces: pressed });
            }
            // The area: how much more than a force of 1 a pressure of 1 is.
            let one = on(Action::NormalForce(1.0), &l.faces)?;
            let size = |v: &[DVec3]| v.iter().map(|f| f.length_squared()).sum::<f64>().sqrt();
            let area = size(&pressed) / size(&one);
            let along = on(Action::Force(axis * area), &l.faces)?;
            let turned = |(f, r): (&DVec3, &DVec3)| {
                let around = axis.cross(*r).normalize_or_zero();
                around * f.dot(axis)
            };
            let forces = match l.acts {
                Acts::Around => along.iter().zip(&out).map(turned).collect(),
                _ => along,
            };
            Ok(Unit { forces })
        };
        Ok(Forces {
            units: loads.iter().map(unit).collect::<Result<_, _>>()?,
            angles: angles.collect(),
            loads,
        })
    }

    /// The force that comes `order` times a turn on every wave, `uᴴ F`; `uᵀ F`
    /// when the driven wave runs `back`.
    pub fn on_waves(&self, order: usize, waves: &[WheelWave], back: bool) -> Vec<Complex> {
        let n = self.angles.len();
        let mut total = vec![[DVec3::ZERO; 2]; n];
        for (load, unit) in self.loads.iter().zip(&self.units) {
            let amplitude = load.at(order);
            if amplitude == 0.0 {
                continue;
            }
            for ((t, f), angle) in total.iter_mut().zip(&unit.forces).zip(&self.angles) {
                let (s, c) = (order as f64 * angle).sin_cos();
                t[0] += *f * (amplitude * c);
                t[1] += *f * (amplitude * s);
            }
        }
        let way = if back { 1.0 } else { -1.0 };
        let on = |w: &WheelWave| {
            let shape = w.re.chunks_exact(3).zip(w.im.chunks_exact(3));
            let mut sum = Complex::ZERO;
            for ((re, im), [now, later]) in shape.zip(&total) {
                let [re, im] = [re, im].map(DVec3::from_slice);
                sum += Complex::new(
                    re.dot(*now) - way * im.dot(*later),
                    re.dot(*later) + way * im.dot(*now),
                );
            }
            sum
        };
        waves.iter().map(on).collect()
    }
}
