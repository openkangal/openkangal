// SPDX-License-Identifier: AGPL-3.0-or-later
//! A bearing in a soft seat: springs around its outer ring and a film of oil
//! squeezed between ring and housing (docs/design/bearings.md, "Soft
//! supports").

use crate::error::{check, not_negative, positive};
use crate::{Answer, BearingError};
use glam::{DMat4, DVec4};
use std::f64::consts::PI;

/// A film of oil around a ring that does not turn, open at both ends, as
/// Reynolds' equation gives it for a ring that circles about the middle once a
/// turn: the closed formula of a short film times what a film of this length
/// has of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Squeeze {
    /// Diameter and length of the film and its thickness all round, mm.
    pub diameter: f64,
    pub length: f64,
    pub gap: f64,
    /// Of the oil as warm as it is there, mPa·s.
    pub viscosity: f64,
    /// How far the ring goes out over the gap, 0 to below 1.
    pub reach: f64,
    /// The film fills the gap all round, as under high feed pressure; else it
    /// tears off behind the narrowest place, over half the way round.
    pub whole: bool,
}

/// The seat of the outer ring.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Support {
    /// N/mm.
    pub stiffness: f64,
    /// Of its own, N·s/mm.
    pub damping: f64,
    pub film: Option<Squeeze>,
}

/// mPa·s in N·s/mm².
pub(crate) const VISCOUS: f64 = 1e-9;
/// The film is taken to rest no lower than this, rad/s: at rest there is
/// nothing to work out, and the damping stays as it is just above.
const SLOWEST: f64 = 1.0;

impl Squeeze {
    pub fn check(&self) -> Result<(), BearingError> {
        positive(self.diameter, "the diameter of the squeezed film")?;
        positive(self.length, "the length of the squeezed film")?;
        positive(self.gap, "the thickness of the squeezed film")?;
        positive(self.viscosity, "the viscosity of the squeezed oil")?;
        check(
            (0.0..1.0).contains(&self.reach),
            "how far the ring goes out in the film",
        )
    }

    /// Its stiffness (N/mm) and damping (N·s/mm), the same all round, when the
    /// ring circles with `speed`.
    pub fn answer(&self, speed: f64) -> (f64, f64) {
        let (k, c) = self.short(speed);
        let long = self.length / self.diameter;
        let [stiff, damped] = crate::film::share_of_short(long, self.reach, self.whole);
        (stiff * k, damped * c)
    }

    /// The same for a film that is short against its diameter.
    pub(crate) fn short(&self, speed: f64) -> (f64, f64) {
        let long = (self.length / self.gap).powi(3);
        let scale = VISCOUS * self.viscosity * 0.5 * self.diameter * long;
        let open = 1.0 - self.reach * self.reach;
        let damping = scale * PI / (2.0 * open.powf(1.5));
        if self.whole {
            // Both halves of the film work, and their pulls inward cancel.
            return (0.0, 2.0 * damping);
        }
        (scale * 2.0 * self.reach / (open * open) * speed, damping)
    }
}

impl Support {
    pub fn check(&self) -> Result<(), BearingError> {
        positive(self.stiffness, "the stiffness of the soft support")?;
        not_negative(self.damping, "the damping of the soft support")?;
        self.film.map_or(Ok(()), |f| f.check())
    }

    /// The bearing and its seat one behind the other for a shaft that whirls
    /// with `speed`: stiffness and damping of both together. The mass of the
    /// ring between them is left out.
    pub fn with(&self, bearing: &Answer, speed: f64) -> Result<Answer, BearingError> {
        self.check()?;
        if !speed.is_finite() {
            return Err(BearingError::BadInput("the speed of the shaft"));
        }
        let w = speed.max(SLOWEST);
        let (k, c) = self.film.map_or((0.0, 0.0), |f| f.answer(speed));
        let (k, c) = (k + self.stiffness, c + self.damping);
        let seat = Answer {
            stiffness: [[k, 0.0], [0.0, k]],
            damping: [[c, 0.0], [0.0, c]],
        };
        let (a, b) = (turning(bearing, w), turning(&seat, w));
        // Stiffnesses in a row: A (A + B)⁻¹ B, also where A carries nothing.
        let whole = a * (a + b).inverse() * b;
        let at = |i: usize, j: usize| whole.col(j)[i];
        let out = Answer {
            stiffness: [[at(0, 0), at(0, 1)], [at(1, 0), at(1, 1)]],
            damping: [[at(2, 0) / w, at(2, 1) / w], [at(3, 0) / w, at(3, 1) / w]],
        };
        let mut all = (out.stiffness.iter().chain(&out.damping)).flatten();
        check(all.all(|v| v.is_finite()), "the soft support")?;
        Ok(out)
    }
}

/// The complex stiffness `K + i w C` as a real matrix of twice the size.
fn turning(a: &Answer, w: f64) -> DMat4 {
    let (k, c) = (a.stiffness, a.damping.map(|row| row.map(|v| w * v)));
    let column = |j: usize| DVec4::new(k[0][j], k[1][j], c[0][j], c[1][j]);
    let quarter = |j: usize| DVec4::new(-c[0][j], -c[1][j], k[0][j], k[1][j]);
    DMat4::from_cols(column(0), column(1), quarter(0), quarter(1))
}
