// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is drawn from a pack over time.

use crate::error::BatteryError;

/// What the numbers of a load are. Below zero it charges the pack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Draw {
    /// A of the whole pack.
    Current,
    /// W of the whole pack.
    Power,
}

/// Times, s, and what is drawn then: straight between two of them, two at
/// one time are a jump, behind the last one as there.
#[derive(Clone, Debug, PartialEq)]
pub struct Load {
    pub draw: Draw,
    pub points: Vec<[f64; 2]>,
    /// It begins again after its last point.
    pub again: bool,
    /// It ends then at the latest, s.
    pub longest: f64,
}

impl Load {
    /// The same all the time.
    pub fn constant(draw: Draw, value: f64, longest: f64) -> Load {
        Load {
            draw,
            points: vec![[0.0, value]],
            again: false,
            longest,
        }
    }

    pub(crate) fn check(&self) -> Result<(), BatteryError> {
        let finite = self.points.iter().flatten().all(|v| v.is_finite());
        let rises = self.points.windows(2).all(|w| w[0][0] <= w[1][0]);
        let begins = self.points.first().is_some_and(|p| p[0] == 0.0);
        if !(finite && rises && begins) {
            return BatteryError::input("the load must begin at 0 s, and its times must not fall");
        }
        if self.again && !(self.round() > 0.0) {
            return BatteryError::input("a load that begins again must take some time");
        }
        if !(self.longest > 0.0 && self.longest.is_finite()) {
            return BatteryError::input("the longest time must be above zero");
        }
        Ok(())
    }

    fn round(&self) -> f64 {
        self.points.last().map_or(0.0, |p| p[0])
    }

    /// `time` within the table, and what lies before it.
    fn within(&self, time: f64) -> (f64, f64) {
        if !self.again {
            return (time, 0.0);
        }
        let round = self.round();
        let before = (time / round * (1.0 + 1e-14)).floor() * round;
        ((time - before).max(0.0), before)
    }

    /// The next time behind `time` it has a point at.
    pub(crate) fn corner(&self, time: f64) -> f64 {
        let (own, before) = self.within(time);
        let slip = 1e-9 * (1.0 + time);
        let next = self.points.iter().find(|p| p[0] > own + slip);
        next.map_or(self.longest, |p| (before + p[0]).min(self.longest))
    }

    /// The mean from `time` to `end`, between which there is no point.
    pub(crate) fn mean(&self, time: f64, end: f64) -> f64 {
        let (middle, _) = self.within(0.5 * (time + end));
        let next = self.points.partition_point(|p| p[0] <= middle);
        match next {
            0 => self.points[0][1],
            n if n == self.points.len() => self.points[n - 1][1],
            n => {
                let ([t0, a], [t1, b]) = (self.points[n - 1], self.points[n]);
                a + (b - a) * (middle - t0) / (t1 - t0)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_profile_that_begins_again() {
        let l = Load {
            draw: Draw::Power,
            points: vec![[0.0, 10.0], [5.0, 10.0], [5.0, 0.0], [8.0, 6.0]],
            again: true,
            longest: 20.0,
        };
        l.check().unwrap();
        assert_eq!(
            [0.0, 5.0, 8.0, 13.0, 16.0].map(|t| l.corner(t)),
            [5.0, 8.0, 13.0, 16.0, 20.0]
        );
        assert_eq!(l.mean(5.0, 8.0), 3.0);
        assert!((l.mean(13.0, 16.0) - 3.0).abs() < 1e-9);
        assert_eq!(l.mean(8.0, 13.0), 10.0);
        let once = Load { again: false, ..l };
        assert_eq!((once.corner(8.0), once.mean(8.0, 20.0)), (20.0, 6.0));
    }
}
