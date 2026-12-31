// SPDX-License-Identifier: AGPL-3.0-or-later
//! The outline a cam needs for a lift (docs/design/motion.md, "Cams"). The cam
//! turns about the origin; its follower stands above it and goes up and down.

use crate::lift::shape;
use crate::{CamShape, Law, MotionError};
use std::f64::consts::TAU;

/// What runs on a cam.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Follower {
    /// A plate across the way it goes.
    Flat,
    /// A roller, whose way runs `beside` the axis of the cam.
    Roller { radius: f64, beside: f64 },
}

/// A cam from its lift over its angle, one turn.
#[derive(Clone, Debug)]
pub struct CamOutline {
    lift: Law,
    /// The radius of the cam where the lift is 0.
    base: f64,
    follower: Follower,
}

/// Places at which a cam under a plate is looked at.
const LOOKS: usize = 3600;

impl CamOutline {
    pub fn new(lift: Law, base: f64, follower: Follower) -> Result<CamOutline, MotionError> {
        let bad = |why: &str| Err(MotionError::BadValue(format!("a cam {why}")));
        if !base.is_finite() || base <= 0.0 {
            return bad("without a base radius");
        }
        if let Follower::Roller { radius, beside } = follower {
            if !radius.is_finite() || radius <= 0.0 {
                return bad("under a roller without a radius");
            }
            if !beside.is_finite() || beside.abs() >= base + radius {
                return bad("whose roller goes past it");
            }
        }
        Ok(CamOutline {
            lift,
            base,
            follower,
        })
    }

    /// The middle of the roller above the axis, at a lift of 0.
    fn height(radius: f64, base: f64, beside: f64) -> f64 {
        ((base + radius).powi(2) - beside * beside).sqrt()
    }

    /// The point of the outline that touches the follower with the cam turned
    /// by `angle`, as the cam lies at an angle of 0.
    pub fn at(&self, angle: f64) -> [f64; 2] {
        let [s, slope, _] = self.lift.at(angle);
        let [x, y] = match self.follower {
            Follower::Flat => [slope, self.base + s],
            Follower::Roller { radius, beside } => {
                let up = Self::height(radius, self.base, beside) + s;
                // Across the way of the middle, away from the cam.
                let out = [beside - slope, up];
                let long = out[0].hypot(out[1]);
                [beside - radius * out[0] / long, up - radius * out[1] / long]
            }
        };
        let (sin, cos) = angle.sin_cos();
        [x * cos + y * sin, -x * sin + y * cos]
    }

    /// The least radius of the outline where it bulges (not above 0: it cannot
    /// be made so), and of a roller how far the push leans.
    pub fn shape(&self) -> CamShape {
        if let Follower::Roller { radius, beside } = self.follower {
            let up = Self::height(radius, self.base, beside);
            return shape(&self.lift, up, radius, beside);
        }
        let bend = |k: usize| {
            let [s, _, bend] = self.lift.at(TAU * k as f64 / LOOKS as f64);
            self.base + s + bend
        };
        CamShape {
            leans: 0.0,
            leans_at: 0.0,
            sharpest: (0..LOOKS).map(bend).fold(f64::INFINITY, f64::min),
        }
    }

    /// How far beside the middle of a plate the cam touches it: the plate has
    /// to reach so far to both sides.
    pub fn reach(&self) -> f64 {
        let slope = |k: usize| self.lift.at(TAU * k as f64 / LOOKS as f64)[1].abs();
        (0..LOOKS).map(slope).fold(0.0, kangal_field::larger)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{table, Between};

    /// Up 20 in 120 degrees, held to 180, back in 120, held.
    fn lift() -> Law {
        let rows = [
            [0.0, 0.0],
            [120.0, 20.0],
            [180.0, 20.0],
            [300.0, 0.0],
            [360.0, 0.0],
        ];
        let rows = rows.map(|[a, s]: [f64; 2]| [a.to_radians(), s]);
        table(&rows, Between::Rest, true).unwrap()
    }

    /// The highest point of the outline with the cam turned by `angle`.
    fn turned(points: &[[f64; 2]], angle: f64) -> impl Iterator<Item = [f64; 2]> + '_ {
        let (sin, cos) = angle.sin_cos();
        points
            .iter()
            .map(move |[x, y]| [x * cos - y * sin, x * sin + y * cos])
    }

    fn outline(cam: &CamOutline) -> Vec<[f64; 2]> {
        (0..36000)
            .map(|k| cam.at(TAU * f64::from(k) / 36000.0))
            .collect()
    }

    /// Known answers: methods, Q53. A plate laid on the outline, and a roller
    /// that keeps its distance from it, give the lift back.
    #[test]
    fn the_outline_gives_its_lift_back() {
        let flat = CamOutline::new(lift(), 40.0, Follower::Flat).unwrap();
        let points = outline(&flat);
        for k in 0..36 {
            let angle = f64::from(10 * k).to_radians();
            let high = turned(&points, angle)
                .map(|p| p[1])
                .fold(0.0, kangal_field::larger);
            assert!(
                (high - 40.0 - lift().at(angle)[0]).abs() < 1e-5,
                "{k}: {high}"
            );
        }
        assert!((flat.shape().sharpest - 32.164731).abs() < 1e-4);
        assert!((flat.reach() - 17.904931).abs() < 1e-5);

        for beside in [0.0, 10.0] {
            let follower = Follower::Roller {
                radius: 8.0,
                beside,
            };
            let cam = CamOutline::new(lift(), 40.0, follower).unwrap();
            let points = outline(&cam);
            let up = (48f64.powi(2) - beside * beside).sqrt();
            for k in 0..36 {
                let angle = f64::from(10 * k).to_radians();
                let middle = up + lift().at(angle)[0];
                let gap = turned(&points, angle)
                    .map(|[x, y]| (x - beside).hypot(y - middle))
                    .fold(f64::INFINITY, f64::min);
                assert!((gap - 8.0).abs() < 1e-5, "{beside} {k}: {gap}");
            }
            if beside == 0.0 {
                let leans = cam.shape().leans.abs().to_degrees();
                assert!((leans - 17.3709).abs() < 1e-3, "{leans}");
            }
        }
    }

    /// A round disc held 10 beside its middle lifts a plate by 10 (1 - cos a).
    #[test]
    fn a_disc_beside_its_middle() {
        let law = Law::new(|a: f64| [10.0 * (1.0 - a.cos()), 10.0 * a.sin(), 10.0 * a.cos()]);
        let cam = CamOutline::new(law, 40.0, Follower::Flat).unwrap();
        for k in 0..90 {
            let [x, y] = cam.at(TAU * f64::from(k) / 90.0);
            assert!((x.hypot(y + 10.0) - 50.0).abs() < 1e-9, "{x} {y}");
        }
        assert!((cam.shape().sharpest - 50.0).abs() < 1e-9);
    }

    #[test]
    fn a_cam_without_a_size_is_refused() {
        assert!(CamOutline::new(lift(), 0.0, Follower::Flat).is_err());
        let past = Follower::Roller {
            radius: 8.0,
            beside: 48.0,
        };
        assert!(CamOutline::new(lift(), 40.0, past).is_err());
    }
}
