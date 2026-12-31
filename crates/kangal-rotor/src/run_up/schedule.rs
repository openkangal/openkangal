// SPDX-License-Identifier: AGPL-3.0-or-later
//! The speed over the time, and how far the shaft has turned by then.

use crate::RotorError;

/// The turning at one moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Moment {
    pub time: f64,
    /// rad since the start.
    pub angle: f64,
    pub speed: f64,
    pub gain: f64,
}

pub(super) struct Schedule {
    points: Vec<[f64; 2]>,
    /// The angle at each of them.
    angles: Vec<f64>,
}

impl Schedule {
    pub fn of(points: &[[f64; 2]]) -> Result<Schedule, RotorError> {
        let sound = |p: &[f64; 2]| p.iter().all(|v| v.is_finite()) && p[1] >= 0.0;
        let rising = points.windows(2).all(|w| w[1][0] > w[0][0]);
        let turns = points.iter().any(|p| p[1] > 0.0);
        if points.len() < 2 || !rising || !turns || !points.iter().all(sound) {
            return Err(RotorError::BadValue("the speed over the time"));
        }
        let mut angles = vec![0.0; points.len()];
        for (i, w) in points.windows(2).enumerate() {
            angles[i + 1] = angles[i] + 0.5 * (w[0][1] + w[1][1]) * (w[1][0] - w[0][0]);
        }
        Ok(Schedule {
            points: points.to_vec(),
            angles,
        })
    }

    pub fn start(&self) -> f64 {
        self.points[0][0]
    }

    pub fn length(&self) -> f64 {
        self.points[self.points.len() - 1][0] - self.start()
    }

    pub fn highest(&self) -> f64 {
        self.points
            .iter()
            .map(|p| p[1])
            .fold(0.0, kangal_field::larger)
    }

    pub fn at(&self, time: f64) -> Moment {
        let last = self.points.len() - 1;
        let next = self.points.partition_point(|p| p[0] <= time);
        let i = next.clamp(1, last) - 1;
        let ([from, slow], [to, fast]) = (self.points[i], self.points[i + 1]);
        let gain = (fast - slow) / (to - from);
        let since = time - from;
        Moment {
            time,
            angle: self.angles[i] + since * (slow + 0.5 * gain * since),
            speed: slow + gain * since,
            gain,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_angle_is_the_area_under_the_speed() {
        let own = Schedule::of(&[[1.0, 0.0], [3.0, 10.0], [4.0, 10.0]]).unwrap();
        assert_eq!((own.start(), own.length(), own.highest()), (1.0, 3.0, 10.0));
        let half = own.at(2.0);
        assert!((half.angle - 2.5).abs() < 1e-12 && (half.speed - 5.0).abs() < 1e-12);
        assert_eq!(half.gain, 5.0);
        let end = own.at(4.0);
        assert!((end.angle - 20.0).abs() < 1e-12 && end.gain == 0.0);
        assert!(Schedule::of(&[[0.0, 1.0]]).is_err());
        assert!(Schedule::of(&[[0.0, 1.0], [0.0, 2.0]]).is_err());
        assert!(Schedule::of(&[[0.0, 0.0], [1.0, 0.0]]).is_err());
    }
}
