// SPDX-License-Identifier: AGPL-3.0-or-later
//! Short pieces of current, of which every antenna and every skin is made, and
//! their fields (C. A. Balanis, Antenna Theory, chapter 4).

use crate::SkinError;
use faer::c64;
use kangal_field::vec3::{norm, sub, V3};
use kangal_waves::{C3, J, Z0};
use std::f64::consts::PI;

/// A current times its length, A mm.
#[derive(Clone, Copy, Debug)]
pub struct Element {
    pub at: V3,
    pub moment: C3,
}

/// An antenna far smaller than a wave, such as a short rod.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SmallAntenna {
    pub at: V3,
    /// Its rod, of length one.
    pub way: V3,
}

impl SmallAntenna {
    pub fn of(at: V3, way: V3) -> Result<SmallAntenna, SkinError> {
        let length = norm(way);
        if !(length > 0.0 && length.is_finite() && at.iter().all(|v| v.is_finite())) {
            return Err(SkinError::BadValue("the direction of an antenna".into()));
        }
        let way = way.map(|v| v / length);
        Ok(SmallAntenna { at, way })
    }

    /// With 1 A mm.
    pub fn element(&self) -> Element {
        Element {
            at: self.at,
            moment: self.way.map(|v| c64::new(v, 0.0)),
        }
    }
}

/// W, sent by 1 A mm alone in the open.
pub fn alone(wave_number: f64) -> f64 {
    Z0 * wave_number * wave_number / (12.0 * PI)
}

/// `exp(-jx)`.
pub(crate) fn turned(x: f64) -> c64 {
    let (sin, cos) = x.sin_cos();
    c64::new(cos, -sin)
}

pub(crate) fn dot_c(a: C3, b: V3) -> c64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub(crate) fn cross_c(a: C3, b: V3) -> C3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// The square of the size of a field.
pub(crate) fn square(a: C3) -> f64 {
    a.iter().map(|v| v.norm_sqr()).sum()
}

impl Element {
    /// Its electric and magnetic field at `p`, near and far.
    pub fn field(&self, k: f64, p: V3) -> (C3, C3) {
        let way = sub(p, self.at);
        let r = norm(way);
        let n = way.map(|v| v / r);
        let g = turned(k * r) * (1.0 / (4.0 * PI * r));
        let near = c64::new(0.0, -1.0 / (k * r));
        let more = near + near * near;
        let along = dot_c(self.moment, n);
        let electric = [0, 1, 2].map(|i| {
            let (own, along) = (self.moment[i], along * n[i]);
            -(J * g * (k * Z0)) * ((own - along) + (own - along * 3.0) * more)
        });
        let turn = J * g * k * (near + 1.0);
        (electric, cross_c(self.moment, n).map(|v| v * turn))
    }

    /// What it adds far away in the direction `s`: the field times the way there,
    /// without `exp(-jkr)`, V, and with the part along `s` still in it.
    pub(crate) fn far(&self, k: f64, s: V3) -> C3 {
        let along = self.at[0] * s[0] + self.at[1] * s[1] + self.at[2] * s[2];
        let turn = turned(-k * along) * c64::new(0.0, -k * Z0 / (4.0 * PI));
        self.moment.map(|m| m * turn)
    }
}
