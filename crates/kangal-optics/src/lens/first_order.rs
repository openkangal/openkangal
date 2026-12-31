// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rays close to the axis: focal length, principal planes, pupils and the
//! two rays the aberrations are computed from (W. Welford, Aberrations of
//! Optical Systems, chapter 3).

use super::beam::Beam;
use super::{Colour, System};
use crate::error::OpticsError;

/// A ray close to the axis: its height, and n times its slope.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Near {
    pub(super) y: f64,
    pub(super) w: f64,
}

/// What a part of a system does with such rays: `y' = a·y + b·w`,
/// `w' = c·y + d·w`.
#[derive(Clone, Copy, Debug)]
struct Matrix {
    a: f64,
    b: f64,
    c: f64,
    d: f64,
}

impl Matrix {
    const NOTHING: Matrix = Matrix {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
    };

    /// After a surface of the power `p`.
    fn bent(self, p: f64) -> Matrix {
        Matrix {
            c: self.c - p * self.a,
            d: self.d - p * self.b,
            ..self
        }
    }

    /// After the reduced way `t`.
    fn on(self, t: f64) -> Matrix {
        Matrix {
            a: self.a + t * self.c,
            b: self.b + t * self.d,
            ..self
        }
    }
}

/// What a lens does close to its axis. Places are along z in the frame of the
/// system.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FirstOrder {
    /// The effective focal length: the inverse of the power, for air on both
    /// sides; positive when the lens gathers light.
    pub focal: f64,
    /// The two focal points and the two principal planes.
    pub front_focus: f64,
    pub back_focus: f64,
    pub front_principal: f64,
    pub back_principal: f64,
    /// The pupils, as seen from the object and from the image. Endless when
    /// the stop stands in a focus.
    pub entrance: f64,
    pub exit: f64,
    /// The half diameter of the entrance pupil and of the stop's opening the
    /// beam fills.
    pub pupil: f64,
    pub opening: f64,
    /// Where the image of the beam's object is.
    pub image: f64,
    /// The focal length over the diameter of the entrance pupil.
    pub f_number: f64,
    /// n·sin of the half angle of the light at the image, by the rays near
    /// the axis.
    pub image_aperture: f64,
    /// Height at the stop over height in the entrance pupil.
    pub(super) to_stop: f64,
}

fn gap(system: &System, i: usize) -> f64 {
    system.surfaces[i + 1].place - system.surfaces[i].place
}

impl System {
    pub(super) fn power(&self, i: usize, n: &[f64]) -> f64 {
        (n[i + 1] - n[i]) * self.surfaces[i].shape.curvature
    }

    /// `ray` before each surface and behind the last: heights at the surface.
    pub(super) fn near(&self, ray: Near, n: &[f64]) -> Vec<Near> {
        let mut out = Vec::with_capacity(self.surfaces.len() + 1);
        let mut now = ray;
        for i in 0..self.surfaces.len() {
            out.push(now);
            now.w -= now.y * self.power(i, n);
            if i + 1 < self.surfaces.len() {
                now.y += now.w * gap(self, i) / n[i + 1];
            }
        }
        out.push(now);
        out
    }

    pub fn first_order(&self, beam: &Beam, colour: &Colour) -> Result<FirstOrder, OpticsError> {
        let n = self.signed(colour);
        let count = self.surfaces.len();
        let mut whole = Matrix::NOTHING;
        let mut to_stop = Matrix::NOTHING;
        for i in 0..count {
            if i == self.stop {
                to_stop = whole;
            }
            whole = whole.bent(self.power(i, &n));
            if i + 1 < count {
                whole = whole.on(gap(self, i) / n[i + 1]);
            }
        }
        let power = -whole.c;
        if !power.is_finite() || power.abs() < 1e-12 {
            return Err(OpticsError::NoPower);
        }
        // A stop in a focus has its pupil endlessly far away.
        if to_stop.a.abs() < 1e-9 {
            return Err(OpticsError::Value("the place of the stop"));
        }
        let (first, last) = (self.surfaces[0].place, self.surfaces[count - 1].place);
        let (before, behind) = (n[0], n[count]);
        let entrance = first + before * to_stop.b / to_stop.a;
        // The stop's middle as the image side sees it: the ray through it.
        let through = Near {
            y: before * to_stop.b / to_stop.a,
            w: -before,
        };
        let ends = self.near(through, &n)[count];
        let exit = last - ends.y * behind / ends.w;
        let rim = self.surfaces[self.stop].clear;
        let pupil = if beam.width > 0.0 {
            0.5 * beam.width
        } else {
            rim / to_stop.a.abs()
        };
        if !(pupil.is_finite() && pupil > 0.0) {
            return Err(OpticsError::Value("the width of the beam"));
        }
        let own = FirstOrder {
            focal: 1.0 / power,
            front_focus: first - before * whole.d / power,
            back_focus: last + behind * whole.a / power,
            front_principal: first + before * (1.0 - whole.d) / power,
            back_principal: last + behind * (whole.a - 1.0) / power,
            entrance,
            exit,
            pupil,
            opening: pupil * to_stop.a.abs(),
            image: 0.0,
            f_number: 0.5 / (power.abs() * pupil),
            image_aperture: 0.0,
            to_stop: to_stop.a,
        };
        let rim_ray = self.near(self.marginal(&own, beam, &n), &n)[count];
        Ok(FirstOrder {
            image: last - rim_ray.y * behind / rim_ray.w,
            image_aperture: rim_ray.w.abs().atan().sin(),
            ..own
        })
    }

    /// The ray from the middle of the object to the rim of the pupil.
    pub(super) fn marginal(&self, f: &FirstOrder, beam: &Beam, n: &[f64]) -> Near {
        if beam.distance.is_infinite() {
            return Near { y: f.pupil, w: 0.0 };
        }
        let into = f.entrance - self.surfaces[0].place;
        let slope = f.pupil / (beam.distance + into);
        Near {
            y: slope * beam.distance,
            w: n[0] * slope,
        }
    }

    /// The ray under the angle `angle` through the middle of the pupil.
    pub(super) fn chief(&self, f: &FirstOrder, angle: f64, n: &[f64]) -> Near {
        let slope = angle.tan();
        Near {
            y: slope * (self.surfaces[0].place - f.entrance),
            w: n[0] * slope,
        }
    }
}
