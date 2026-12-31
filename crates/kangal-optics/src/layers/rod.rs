// SPDX-License-Identifier: AGPL-3.0-or-later
//! A glass rod whose index falls from its axis outwards: light swings to and
//! fro in it (M. Born, E. Wolf, Principles of Optics, 3.2.1: the way of a ray
//! in a medium that changes from place to place).

use crate::error::OpticsError;
use glam::DVec3;
use std::f64::consts::{FRAC_PI_2, TAU};

/// The square of the index is `n0²·(1 - (g·r)² + fourth·(g·r)⁴)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rod {
    pub on_axis: f64,
    /// How fast it falls, 1/mm.
    pub falls: f64,
    pub fourth: f64,
    /// mm.
    pub radius: f64,
    pub long: f64,
}

/// How a ray went through.
#[derive(Clone, Debug, PartialEq)]
pub struct Through {
    /// Its places, the last one on the far end or where it met the side.
    pub points: Vec<DVec3>,
    /// Its direction at the last place, times the index there.
    pub along: DVec3,
    /// The way of the light: index times length.
    pub way: f64,
    /// Did it meet the side of the rod?
    pub left: bool,
}

/// The step is this part of the way over which light swings once.
const PART: f64 = 1.0 / 240.0;
const MOST: usize = 200_000;

impl Rod {
    pub fn sound(&self) -> Result<(), OpticsError> {
        let sizes = [self.on_axis, self.falls, self.radius, self.long];
        if !sizes.iter().all(|v| v.is_finite() && *v > 0.0) {
            return Err(OpticsError::Value("a size of the rod"));
        }
        if !(self.square(self.radius) >= 1.0) {
            return Err(OpticsError::Value(
                "the index at the side of the rod, smaller than that of air,",
            ));
        }
        Ok(())
    }

    /// Of the index, `r` from the axis.
    pub fn square(&self, r: f64) -> f64 {
        let x = (self.falls * r).powi(2);
        self.on_axis * self.on_axis * (1.0 - x + self.fourth * x * x)
    }

    /// Half the slope of the square of the index.
    fn pull(&self, p: DVec3) -> DVec3 {
        let g2 = self.falls * self.falls;
        let x = g2 * (p.x * p.x + p.y * p.y);
        let by = self.on_axis * self.on_axis * g2 * (2.0 * self.fourth * x - 1.0);
        DVec3::new(p.x * by, p.y * by, 0.0)
    }

    /// Rays near the axis swing once to and fro over this length, mm.
    pub fn pitch(&self) -> f64 {
        TAU / self.falls
    }

    /// The focal length of the rod in air, and how far behind its end it
    /// brings light from far away together. `None`: it leaves as it came.
    pub fn focal(&self) -> Option<[f64; 2]> {
        let (sin, cos) = (self.falls * self.long).sin_cos();
        let power = self.on_axis * self.falls * sin;
        (power.abs() > 1e-9 * self.falls).then(|| [1.0 / power, cos / power])
    }

    /// The sine of the steepest angle in air at which light on the axis is
    /// taken in and kept.
    pub fn aperture(&self) -> f64 {
        let n2 = self.on_axis * self.on_axis - self.square(self.radius);
        n2.max(0.0).sqrt().min(1.0)
    }

    /// A quarter of the pitch: light from a point on one end leaves the
    /// other one side by side.
    pub fn quarter(&self) -> f64 {
        FRAC_PI_2 / self.falls
    }

    /// Follows a ray that is at `at` (x, y) on the near end and goes in air
    /// with the sines `lean` of its angles towards x and y.
    pub fn follow(&self, at: [f64; 2], lean: [f64; 2]) -> Result<Through, OpticsError> {
        self.sound()?;
        let start = DVec3::new(at[0], at[1], 0.0);
        // Along the end n·sin stays as it is.
        let across = lean[0] * lean[0] + lean[1] * lean[1];
        let left = self.square(start.x.hypot(start.y)) - across;
        let sound = left > 0.0 && across < 1.0 && start.length() <= self.radius;
        if !sound {
            return Err(OpticsError::Value("the ray at the end of the rod"));
        }
        let speed = left.sqrt();
        // The part along the axis never changes: the time through is known.
        let whole = self.long / speed;
        let usual = PART * self.pitch() / self.on_axis;
        let count = (whole / usual).ceil().max(1.0) as usize;
        if count > MOST {
            return Err(OpticsError::Value("the length of the rod"));
        }
        self.steps(start, DVec3::new(lean[0], lean[1], speed), whole, count)
    }

    /// The rule of Runge and Kutta, of the fourth order.
    fn steps(
        &self,
        start: DVec3,
        along: DVec3,
        whole: f64,
        count: usize,
    ) -> Result<Through, OpticsError> {
        let h = whole / count as f64;
        let (mut r, mut t, mut way) = (start, along, 0.0);
        let mut points = vec![r];
        let mut left = false;
        let square = |p: DVec3| self.square(p.x.hypot(p.y));
        for _ in 0..count {
            let (k1, l1) = (t, self.pull(r));
            let (k2, l2) = (t + 0.5 * h * l1, self.pull(r + 0.5 * h * k1));
            let (k3, l3) = (t + 0.5 * h * l2, self.pull(r + 0.5 * h * k2));
            let (k4, l4) = (t + h * l3, self.pull(r + h * k3));
            let ends = square(r) + square(r + h * k3);
            way += h / 6.0 * (ends + 4.0 * square(r + 0.5 * h * k2));
            r += h / 6.0 * (k1 + 2.0 * k2 + 2.0 * k3 + k4);
            t += h / 6.0 * (l1 + 2.0 * l2 + 2.0 * l3 + l4);
            points.push(r);
            if !r.is_finite() {
                return Err(OpticsError::Value("the index of the rod"));
            }
            if r.x.hypot(r.y) > self.radius {
                left = true;
                break;
            }
        }
        Ok(Through {
            points,
            along: t,
            way,
            left,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROD: Rod = Rod {
        on_axis: 1.6,
        falls: 0.1,
        fourth: 0.0,
        radius: 2.0,
        long: 30.0,
    };

    /// x = x0·cos(n0·g·t), y = T_y/(n0·g)·sin(n0·g·t), at the time 30.
    #[test]
    fn a_ray_swings_as_its_closed_form_says() {
        let start = DVec3::new(0.5, 0.0, 0.0);
        let along = DVec3::new(0.0, 0.1, (ROD.square(0.5) - 0.01).sqrt());
        let mut last = f64::INFINITY;
        for (count, off) in [(60, 8.2e-7), (120, 5.1e-8), (240, 3.2e-9)] {
            let r = ROD.steps(start, along, 30.0, count).unwrap();
            let end = r.points[count];
            let far = (end.x - 0.043_749_5).abs().max((end.y + 0.622_602_9).abs());
            assert!(far < off + 6e-8, "{count}: {end}");
            // Its speed is the index of the place.
            let index = ROD.square(end.x.hypot(end.y));
            let kept = (r.along.length_squared() - index).abs();
            assert!(kept < 0.2 * last, "{count}: {kept}");
            last = kept.max(1e-15);
        }
    }

    #[test]
    fn a_quarter_of_the_pitch_makes_light_from_a_point_even() {
        let quarter = Rod {
            long: ROD.quarter(),
            ..ROD
        };
        let [focal, behind] = quarter.focal().unwrap();
        assert!((focal - 6.25).abs() < 1e-9 && behind.abs() < 1e-9);
        // Light side by side meets on the axis at the far end.
        let r = quarter.follow([0.01, 0.0], [0.0, 0.0]).unwrap();
        assert!(!r.left && r.points.last().unwrap().x.abs() < 1e-6);
        assert!((r.points.last().unwrap().z - quarter.long).abs() < 1e-9);
        assert!((quarter.aperture() - 0.32).abs() < 1e-12);
    }

    #[test]
    fn a_steep_ray_meets_the_side() {
        let r = ROD.follow([0.0, 0.0], [0.5, 0.0]).unwrap();
        assert!(r.left && r.points.last().unwrap().z < ROD.long);
        assert!(ROD.follow([3.0, 0.0], [0.0, 0.0]).is_err());
        let hollow = Rod { radius: 9.0, ..ROD };
        assert!(hollow.sound().is_err());
    }
}
