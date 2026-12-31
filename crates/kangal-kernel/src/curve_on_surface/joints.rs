// SPDX-License-Identifier: AGPL-3.0-or-later
//! The corners of a parallel curve on a curved support: where the parallels
//! of two pieces cross inside a turn, and what closes the gap outside it.

use super::{Beside, SMOOTH};
use crate::curve_offset::{Corners, SHARPEST};
use crate::tol;
use crate::wireframe::{fit, Piece, WireError};
use glam::{DQuat, DVec3};

/// The step of the differences that lead to a crossing.
const NUDGE: f64 = 1e-5;

/// The ends of a piece: the share of its range, and the point the curve ends
/// at when a neighbour ends there too.
#[derive(Clone, Copy, Debug)]
pub(super) struct Ends {
    pub from: (f64, Option<DVec3>),
    pub to: (f64, Option<DVec3>),
}

impl Ends {
    pub fn whole() -> Ends {
        Ends {
            from: (0.0, None),
            to: (1.0, None),
        }
    }
}

pub(super) enum Joint {
    /// The pieces run on smoothly.
    Smooth,
    /// One of the parallels does not reach the corner: nothing to close.
    Open,
    /// Curves between the two parallels.
    Filled(Vec<Piece>),
    /// The parallels cross: at `u` of the first, `v` of the second.
    Met { u: f64, v: f64, at: DVec3 },
}

/// The steps along `a` and `b` that come nearest to `miss`.
pub(super) fn least(a: DVec3, b: DVec3, miss: DVec3) -> Option<[f64; 2]> {
    let (aa, ab, bb) = (a.dot(a), a.dot(b), b.dot(b));
    let det = aa * bb - ab * ab;
    if !(det > 1e-12 * aa * bb) {
        return None;
    }
    let (ra, rb) = (a.dot(miss), b.dot(miss));
    Some([(bb * ra - ab * rb) / det, (aa * rb - ab * ra) / det])
}

impl Beside<'_> {
    /// How the parallels of piece `a` and of piece `b`, which starts where
    /// `a` ends, are joined.
    pub(super) fn joint(&self, a: usize, b: usize, corners: Corners) -> Result<Joint, WireError> {
        let (corner, ta) = self.source(a, 1.0);
        let (_, tb) = self.source(b, 0.0);
        let angle = ta.angle_between(tb);
        if angle <= SMOOTH {
            return Ok(Joint::Smooth);
        }
        let bad = WireError::BadValue("corner");
        if self.at(a, 1.0).is_none() || self.at(b, 0.0).is_none() {
            return Ok(Joint::Open);
        }
        let far = self.distance.abs();
        let (spot, side) = self
            .support
            .beside(corner, ta, self.distance, self.reach)
            .ok_or(bad.clone())?;
        let turn = ta.cross(tb).dot(spot.normal);
        let set_back = far * (0.5 * angle.min(SHARPEST)).tan();
        if turn * self.distance > 0.0 {
            // Inside: each parallel is shorter by about the set-back.
            let share = |k: usize| {
                let (c, r) = &self.pieces[k];
                set_back
                    / crate::wireframe::length(c, r[0], r[1])
                        .abs()
                        .max(tol::LINEAR)
            };
            let (u, v, at) = self
                .crossing(a, b, 1.0 - share(a), share(b))
                .ok_or(bad.clone())?;
            if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
                return Err(bad);
            }
            return Ok(Joint::Met { u, v, at });
        }
        if corners == Corners::Sharp && angle < SHARPEST {
            // Beyond the ends a share is as long as the distance.
            let on = set_back / far;
            let (u, v, at) = self.crossing(a, b, 1.0 + on, -on).ok_or(bad.clone())?;
            if u <= 1.0 || v >= 0.0 {
                return Err(bad);
            }
            let going = |k: usize, from: f64, to: f64, end: f64| {
                let foot = |s: f64| if s == end { Some(at) } else { self.at(k, s) };
                fit(&foot, from, to, false)
            };
            return Ok(Joint::Filled(vec![
                going(a, 1.0, u, u)?,
                going(b, v, 0.0, v)?,
            ]));
        }
        // Round: all points at the distance from the corner between the two
        // sides.
        let axis = spot.normal * turn.signum();
        let foot = |w: f64| {
            let dir = DQuat::from_axis_angle(axis, w * angle) * side;
            Some(self.support.walk(spot, dir, self.far())?.0.point)
        };
        if (0..=8).any(|i| foot(i as f64 / 8.0).is_none()) {
            return Ok(Joint::Open);
        }
        Ok(Joint::Filled(vec![fit(&foot, 0.0, 1.0, false)?]))
    }

    /// Where the parallels of the pieces cross, looked for from `u` and `v`.
    fn crossing(&self, a: usize, b: usize, mut u: f64, mut v: f64) -> Option<(f64, f64, DVec3)> {
        let slope = |k: usize, s: f64, here: DVec3| {
            // Never across an end, where the curve becomes its extension.
            let step = if s > 1.0 || (0.0..0.5).contains(&s) {
                NUDGE
            } else {
                -NUDGE
            };
            Some((self.at(k, s + step)? - here) / step)
        };
        for _ in 0..40 {
            let (p, q) = (self.at(a, u)?, self.at(b, v)?);
            let miss = q - p;
            if miss.length() <= 0.1 * tol::LINEAR {
                return Some((u, v, 0.5 * (p + q)));
            }
            let [su, sv] = least(slope(a, u, p)?, -slope(b, v, q)?, miss)?;
            // No farther than a half at once: the first guess is near.
            u += su.clamp(-0.5, 0.5);
            v += sv.clamp(-0.5, 0.5);
        }
        None
    }
}
