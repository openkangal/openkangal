// SPDX-License-Identifier: AGPL-3.0-or-later
//! A pattern whose cells run round an axis (docs/design/implicit-core.md,
//! "Cells round an axis"): the place is rolled out, along the turn, along the
//! axis and outwards, and the pattern read there. A whole number of cells
//! makes the turn, so nothing is torn where it closes.

use crate::det;
use crate::eval::{IntervalEval, PointEval};
use crate::interval::Interval;
use crate::kind::DistanceKind;
use crate::leaf::DistanceLeaf;
use crate::tape::Tape;
use crate::texture::{atan2, frame};
use glam::DVec3;
use std::cell::RefCell;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

/// How the cells stand round the axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turn {
    pub origin: DVec3,
    /// A unit vector.
    pub axis: DVec3,
    /// The cells that make one turn.
    pub cells: u32,
    pub cell: f64,
    /// Outwards the cells grow as they do round the axis, so they stay square
    /// across it; else each is `cell` high.
    pub even: bool,
}

impl Turn {
    /// How far from the axis a cell is `cell` wide.
    pub fn radius(&self) -> f64 {
        f64::from(self.cells) * self.cell / TAU
    }
}

/// `pattern`, a distance to the middle of walls or struts, rolled round an
/// axis. Lengths are taken with the least of the three scales, so a wall is
/// never thinner than asked: true where a cell is as wide as asked, and
/// thicker outwards of it as the cells grow.
#[derive(Debug)]
pub struct Round {
    name: String,
    pattern: Tape,
    turn: Turn,
    across: (DVec3, DVec3),
}

thread_local! {
    static EVAL: RefCell<(PointEval, IntervalEval)> =
        RefCell::new((PointEval::new(), IntervalEval::new()));
}

impl Round {
    pub fn new(name: impl Into<String>, pattern: Tape, turn: Turn) -> Round {
        Round {
            name: name.into(),
            pattern,
            across: frame(turn.axis),
            turn,
        }
    }

    /// Outwards of the true width, in the pattern.
    fn outwards(&self, rho: f64) -> f64 {
        let own = self.turn.radius();
        if self.turn.even {
            own * ln((rho / own).max(1e-6))
        } else {
            rho - own
        }
    }

    fn scale(&self, rho: f64) -> f64 {
        (rho / self.turn.radius()).min(1.0)
    }

    /// The place round, across and along the axis.
    fn polar(&self, p: DVec3) -> (f64, f64, f64) {
        let q = p - self.turn.origin;
        let (x, y) = (q.dot(self.across.0), q.dot(self.across.1));
        (atan2(y, x), (x * x + y * y).sqrt(), q.dot(self.turn.axis))
    }
}

impl DistanceLeaf for Round {
    fn name(&self) -> &str {
        &self.name
    }

    fn kind(&self) -> DistanceKind {
        DistanceKind::Field
    }

    fn eval(&self, p: DVec3) -> f64 {
        let (angle, rho, along) = self.polar(p);
        let at = DVec3::new(angle * self.turn.radius(), along, self.outwards(rho));
        let far = EVAL.with_borrow_mut(|e| e.0.eval(&self.pattern, at));
        far * self.scale(rho)
    }

    fn interval(&self, lo: DVec3, hi: DVec3) -> Interval {
        let r = 0.5 * (hi - lo).length() * (1.0 + 1e-9) + 1e-9;
        let (angle, rho, along) = self.polar((lo + hi) * 0.5);
        // The arc sine of x is no more than x times half pi.
        let wide = if rho > r {
            (FRAC_PI_2 * r / rho).min(PI)
        } else {
            PI
        };
        let (near, far) = ((rho - r).max(0.0), rho + r);
        let own = self.turn.radius();
        let least = DVec3::new((angle - wide) * own, along - r, self.outwards(near));
        let most = DVec3::new((angle + wide) * own, along + r, self.outwards(far));
        let slack = DVec3::splat(1e-9 * (1.0 + own));
        let v = EVAL.with_borrow_mut(|e| e.1.eval(&self.pattern, least - slack, most + slack));
        v.mul(Interval::new(self.scale(near), self.scale(far)))
    }
}

/// The natural logarithm of a normal number over zero, by IEEE operations
/// only: the same bits everywhere.
fn ln(x: f64) -> f64 {
    const LN_2: f64 = std::f64::consts::LN_2;
    let bits = x.to_bits();
    let mut power = ((bits >> 52) & 0x7ff) as i64 - 1023;
    let mut m = f64::from_bits((bits & 0x000f_ffff_ffff_ffff) | 0x3ff0_0000_0000_0000);
    if m > std::f64::consts::SQRT_2 {
        m *= 0.5;
        power += 1;
    }
    // ln m = 2 (t + t³/3 + t⁵/5 + ..), t = (m - 1) / (m + 1) under 0.172.
    let t = (m - 1.0) / (m + 1.0);
    let t2 = t * t;
    let mut sum = 0.0;
    for k in (0..12).rev() {
        sum = 1.0 / f64::from(2 * k + 1) + t2 * sum;
    }
    power as f64 * LN_2 + 2.0 * t * sum
}

/// Where a place of the pattern lies in space, for tests and pictures.
impl Round {
    pub fn place(&self, round: f64, along: f64, outwards: f64) -> DVec3 {
        let own = self.turn.radius();
        let rho = if self.turn.even {
            own * (outwards / own).exp()
        } else {
            own + outwards
        };
        let angle = round / own;
        let (e1, e2) = self.across;
        self.turn.origin
            + self.turn.axis * along
            + (e1 * det::cos(angle) + e2 * det::sin(angle)) * rho
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Graph, LatticeKind, TpmsKind};

    fn turn(even: bool) -> Turn {
        Turn {
            origin: DVec3::new(3.0, -2.0, 1.0),
            axis: DVec3::new(1.0, 2.0, 2.0) / 3.0,
            cells: 20,
            cell: TAU,
            even,
        }
    }

    fn struts(even: bool) -> Round {
        let mut g = Graph::new();
        let r = g.constant(1e-9).unwrap();
        let n = g.lattice(LatticeKind::Cubic, TAU, r, 0.0).unwrap();
        Round::new("cells", Tape::new(&g, n).unwrap(), turn(even))
    }

    #[test]
    fn the_logarithm_is_the_platforms() {
        for x in [1e-6, 0.3, 0.9999, 1.0, 1.5, 2.0, 7.25, 1e5f64] {
            assert!((ln(x) - x.ln()).abs() < 1e-14 * (1.0 + x.ln().abs()), "{x}");
        }
    }

    /// Twenty cells of 2 pi are one turn at a radius of 20.
    #[test]
    fn the_nodes_stand_on_rings() {
        for even in [false, true] {
            let r = struts(even);
            assert!((r.turn.radius() - 20.0).abs() < 1e-12);
            for (i, j, k) in [(0, 0, 0), (3, 1, 0), (-10, 2, 1), (10, 2, 1), (7, -1, -1)] {
                let [u, v, w] = [i, j, k].map(|n| f64::from(n) * TAU);
                assert!(r.eval(r.place(u, v, w)).abs() < 1e-6, "{even} {i} {j} {k}");
            }
        }
        // Even cells: a ring is wider than the one before by e^(2 pi / 20).
        let r = struts(true);
        let ring = r.place(0.0, 0.0, TAU).distance(r.turn.origin);
        assert!((ring - 20.0 * (TAU / 20.0).exp()).abs() < 1e-9);
    }

    /// At the true width the distance is the length in space.
    #[test]
    fn a_strut_is_as_thick_as_asked_where_the_cells_are_true() {
        let r = struts(false);
        // Beside a strut along the axis, off it round the turn and outwards.
        let far = r.eval(r.place(0.4, 1.7, 0.0));
        assert!((far - 0.4).abs() < 1e-8, "{far}");
        let far = r.eval(r.place(0.0, 1.7, 0.4));
        assert!((far - 0.4).abs() < 1e-8, "{far}");
    }

    #[test]
    fn a_box_holds_the_values_in_it() {
        let mut g = Graph::new();
        let side = g.tpms_side(TpmsKind::Gyroid, TAU).unwrap();
        let sheet = Tape::new(&g, side).unwrap();
        for even in [false, true] {
            let round = Round::new("cells", sheet.clone(), turn(even));
            for n in 0..200 {
                let c = (crate::infill::spread(n) - DVec3::splat(0.5)) * 70.0;
                let half = DVec3::splat(0.05 + 0.02 * n as f64);
                let held = round.interval(c - half, c + half);
                for m in 0..40 {
                    let p = c + (crate::infill::spread(m) * 2.0 - DVec3::ONE) * half;
                    let v = round.eval(p);
                    assert!(held.lo <= v && v <= held.hi, "{even} {p}: {v} {held:?}");
                }
            }
        }
    }
}
