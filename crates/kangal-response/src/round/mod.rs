// SPDX-License-Identifier: AGPL-3.0-or-later
//! The forced answer of anything made of equal sectors around an axis to
//! loads that stand around it while it turns (docs/design/wheel-response.md).
//!
//! A load at rest that comes `order` times a turn is, seen from sector `j`,
//! `F exp(i (order j t + w t))` with `t = 2 pi / count` and `w = order` times
//! the speed. It drives the waves whose number fits it ([`driven`]). When the
//! sectors are not quite equal every wave drives the others: the equations
//! between all waves are put together from those of one sector and solved
//! whole ([`Unequal`]). That is the way of the reduced models of mistuned
//! wheels that use the modes of the equal wheel as their basis (Feiner and
//! Griffin, ASME J. Turbomach. 124 (2002), for one family of modes; here with
//! as many families as are given).
//!
//! It knows no meshes: it gets frequencies and products of the modes and
//! gives the weights the modes have.

pub(crate) mod dense;
mod own;
mod peak;
mod tuned;
mod unequal;

pub use own::Own;
pub use peak::largest;
pub use tuned::{driven, swing, ways, Driven};
pub use unequal::{limit, scattered, Unequal};

use crate::{Complex, ResponseError};

/// A mode of the whole wheel without the Coriolis forces: sector `j` moves in
/// its own axes as `u exp(i d j t)`. It stands for the wave the other way too,
/// whose shape is the conjugate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wave {
    /// How many waves there are around the wheel, 0 to half the sectors.
    pub diameters: usize,
    /// The square of its frequency, (rad/s)².
    pub omega2: f64,
}

/// The equal wheel at one speed. The shapes are scaled so that a sector has
/// the modal mass 1: `uᴴ M u = 1`.
#[derive(Clone, Debug, PartialEq)]
pub struct RoundModel {
    /// Of the sectors.
    pub count: usize,
    pub waves: Vec<Wave>,
    /// `2 W u_aᴴ M (axis x u_b)` of the waves `a`, `b`, row by row, with the
    /// speed `W`; zero between waves of other numbers. Empty at rest.
    pub turning: Vec<Complex>,
    /// The products `x_aᵀ K x_b` with the elastic stiffness `K` of a sector.
    /// Wave `i` has two rows, the real part of its shape and the imaginary
    /// one. Only [`Unequal`] needs it.
    pub elastic: Vec<f64>,
    /// The damping of every mode as a part of the critical one.
    pub damping: f64,
    /// What the stream does ([`crate::stream`]): `u_aᴴ f` on the wave `a` of
    /// the forces that the wave `b` moving with 1 causes, row by row, for
    /// waves that run as their shapes say and for those the other way. It
    /// acts beside `damping`. Empty: nothing.
    pub stream: [Vec<Complex>; 2],
}

impl RoundModel {
    fn check(&self) -> Result<(), ResponseError> {
        let n = self.waves.len();
        let fits = |w: &Wave| 2 * w.diameters <= self.count && w.omega2 > 0.0;
        if self.count < 2 || n == 0 || !self.waves.iter().all(fits) {
            return Err(ResponseError::BadValue("the waves of the wheel"));
        }
        if !self.turning.is_empty() && self.turning.len() != n * n {
            return Err(ResponseError::BadValue("the matrix of the Coriolis forces"));
        }
        let sound = |s: &Vec<Complex>| {
            let whole = s.iter().all(|a| a.amplitude().is_finite());
            s.is_empty() || (s.len() == n * n && whole)
        };
        if !self.stream.iter().all(sound) {
            return Err(ResponseError::BadValue("the forces of the stream"));
        }
        if !(self.damping > 0.0 && self.damping < 1.0) {
            return Err(ResponseError::BadValue("the damping"));
        }
        Ok(())
    }

    /// `i w G` between two waves that run the same way, `back`: the other way
    /// than their shapes say.
    fn whirl(&self, a: usize, b: usize, back: bool, omega: Complex) -> Complex {
        let n = self.waves.len();
        let Some(g) = self.turning.get(a * n + b) else {
            return Complex::ZERO;
        };
        // Skew also after rounding.
        let g = (*g - self.turning[b * n + a].conjugate()) * 0.5;
        let g = if back { g.conjugate() } else { g };
        Complex::I * g * omega
    }

    /// The force of the stream on `a` when `b` moves.
    fn blown(&self, a: usize, b: usize, back: bool) -> Complex {
        let own = self.stream[usize::from(back)].get(a * self.waves.len() + b);
        own.copied().unwrap_or(Complex::ZERO)
    }

    /// A stiffness with its damping over the stiffness.
    fn loss(&self) -> Complex {
        Complex::new(1.0, 2.0 * self.damping)
    }

    /// The stiffness of the mode with its damping.
    fn damped(&self, wave: usize) -> Complex {
        self.loss() * self.waves[wave].omega2
    }
}
