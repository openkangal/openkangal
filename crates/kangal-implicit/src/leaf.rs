// SPDX-License-Identifier: AGPL-3.0-or-later
//! Distance leaves: outside geometry (a B-rep solid, later a mesh or a
//! sparse grid) entering an expression.

use crate::interval::Interval;
use crate::kind::DistanceKind;
use glam::DVec3;

/// A distance function the expression calls by value. Implementations must
/// be deterministic (the same point gives the same bits).
pub trait DistanceLeaf: Send + Sync + std::fmt::Debug {
    /// The name the leaf is saved under. Reading a document back resolves
    /// leaves by this name (`Graph::from_json`).
    fn name(&self) -> &str;

    /// What the value promises. For [`DistanceKind::Exact`] and
    /// [`DistanceKind::Bound`] the value must be 1-Lipschitz.
    fn kind(&self) -> DistanceKind;

    /// The value at `p`: negative inside.
    fn eval(&self, p: DVec3) -> f64;

    /// Every value over the box `[lo, hi]`. The default uses the Lipschitz
    /// bound: the value at the centre, plus or minus the half diagonal. A
    /// field leaf gets no bound unless it overrides this.
    fn interval(&self, lo: DVec3, hi: DVec3) -> Interval {
        if !self.kind().is_distance() {
            return Interval::EVERYTHING;
        }
        let c = (lo + hi) * 0.5;
        let r = (hi - lo).length() * 0.5;
        let d = self.eval(c);
        // A little slack for the rounding of `r` and of the leaf itself.
        let slack = 1e-9 * (1.0 + d.abs() + r);
        Interval::new(d - r - slack, d + r + slack)
    }

    /// The gradient at `p`. The default takes central differences.
    fn gradient(&self, p: DVec3) -> DVec3 {
        central_difference(p, |q| self.eval(q))
    }

    /// The value and the gradient at `p`: what [`DistanceLeaf::eval`] and
    /// [`DistanceLeaf::gradient`] give, for less where they share work.
    fn eval_gradient(&self, p: DVec3) -> (f64, DVec3) {
        (self.eval(p), self.gradient(p))
    }

    /// How far from its surface the values are distances: a stored grid
    /// holds them only in a band.
    fn reach(&self) -> f64 {
        f64::INFINITY
    }

    /// A box holding the leaf's inside, when it is bounded.
    fn bounds(&self) -> Option<(DVec3, DVec3)> {
        None
    }
}

/// How far from `p` [`central_difference`] looks.
pub(crate) fn difference_step(p: DVec3) -> f64 {
    1e-6 * (1.0 + p.abs().max_element())
}

/// The gradient of `f` at `p` by central differences.
pub(crate) fn central_difference(p: DVec3, f: impl Fn(DVec3) -> f64) -> DVec3 {
    let h = difference_step(p);
    let d = |e: DVec3| (f(p + e * h) - f(p - e * h)) / (2.0 * h);
    DVec3::new(d(DVec3::X), d(DVec3::Y), d(DVec3::Z))
}
