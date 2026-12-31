// SPDX-License-Identifier: AGPL-3.0-or-later
//! A flow over time: how long, the values of every step, and what is read from
//! their course (docs/design/flow-over-time.md).

use super::far_noise::{Heard, Listener};
use super::outcome::OnSkin;
use super::spectrum::{even, Spectrum};
use glam::DVec3;
use kangal_field::RoomGrid;
use kangal_flow::{doubt_of_mean, ByError};

/// How a flow is followed over time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlowTime {
    /// s.
    pub runs: f64,
    pub steps: usize,
    /// Moments that are kept for pictures.
    pub kept: usize,
    /// It begins at rest; else from the steady flow.
    pub from_rest: bool,
    /// Each step as long as its error allows, `steps` telling only where they begin to be
    /// looked for. `None`: all alike.
    pub by_error: Option<ByError>,
    /// Means and swings are taken from here on, s; `None`: over the later half.
    pub means_from: Option<f64>,
    /// The swing of the pressure at this frequency, Hz, is shown everywhere.
    pub tone: Option<f64>,
    /// Pressure and speed are followed at this place, mm.
    pub place: Option<DVec3>,
    /// Who hears the force that swings on a body in a stream.
    pub listener: Option<Listener>,
}

impl FlowTime {
    pub const USUAL: FlowTime = FlowTime {
        runs: 1.0,
        steps: 200,
        kept: 20,
        from_rest: false,
        by_error: None,
        means_from: None,
        tone: None,
        place: None,
        listener: None,
    };

    /// When the means begin, s.
    pub fn from(&self) -> f64 {
        self.means_from.unwrap_or(0.5 * self.runs)
    }
}

/// The values of a step.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CoursePoint {
    /// s.
    pub at: f64,
    /// On all walls, N.
    pub force: DVec3,
    /// Of total pressure from the first end that lets fluid in to the first that
    /// lets it out, Pa; zero without.
    pub loss: f64,
    /// At the place that is followed: the pressure, Pa, and the speed, m/s; zero without.
    pub there: [f64; 2],
}

/// What pictures show of a moment.
#[derive(Clone, Debug)]
pub struct Moment {
    /// s.
    pub at: f64,
    pub on_skin: OnSkin,
    pub room: RoomGrid,
}

/// What a picture of the whole course shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Averaged {
    /// All values as they are on the average.
    Mean,
    /// The mean flow with how far the pressure goes up and down (root of the mean square) in
    /// the place of the pressure.
    Swing,
    /// The same with half the way from low to high at one frequency, Hz.
    Tone(f64),
}

#[derive(Clone, Debug)]
pub struct Average {
    pub shows: Averaged,
    pub on_skin: OnSkin,
    pub room: RoomGrid,
}

/// How the steps were found.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Paced {
    pub steps: usize,
    /// Those that were too long and computed again.
    pub thrown: usize,
    /// s.
    pub shortest: f64,
    pub longest: f64,
}

#[derive(Clone, Debug, Default)]
pub struct Course {
    pub points: Vec<CoursePoint>,
    pub moments: Vec<Moment>,
    pub averages: Vec<Average>,
    /// When the means begin, s; `None`: with the later half of the steps.
    pub from: Option<f64>,
    pub paced: Option<Paced>,
    pub heard: Option<Heard>,
}

/// Mean and half the way between the extremes, once the beginning is forgotten.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Swing {
    pub mean: f64,
    pub half: f64,
    /// How often it swings, Hz; `None`: it does not, or for less than three times.
    pub beats: Option<f64>,
}

/// Pieces the course is cut in to find where its start has died.
const PIECES: usize = 20;
/// No more than half of them may go.
const MOST_GONE: usize = PIECES / 2;

impl Course {
    /// The number of the first step that counts for means.
    fn first(&self) -> usize {
        match self.from {
            Some(from) => self.points.partition_point(|p| p.at <= from),
            None => self.points.len() / 2,
        }
    }

    /// How `of` goes up and down once the beginning is forgotten. Each step counts with its
    /// length; one that beats is taken over whole periods.
    pub fn swing(&self, of: impl Fn(&CoursePoint) -> f64) -> Swing {
        let first = self.first();
        let late = &self.points[first..];
        let values: Vec<f64> = late.iter().map(of).collect();
        if values.is_empty() {
            return Swing::default();
        }
        let before = |i: usize| match (first + i).checked_sub(1) {
            Some(k) => self.points[k].at,
            None => 0.0,
        };
        let long = |i: usize| late[i].at - before(i);
        let whole: f64 = (0..late.len()).map(long).sum();
        let mean = match whole > 0.0 {
            true => {
                values
                    .iter()
                    .enumerate()
                    .map(|(i, v)| v * long(i))
                    .sum::<f64>()
                    / whole
            }
            false => values.iter().sum::<f64>() / values.len() as f64,
        };
        let high = values.iter().copied().fold(f64::MIN, f64::max);
        let low = values.iter().copied().fold(f64::MAX, f64::min);
        let half = 0.5 * (high - low);
        // Where it passes the mean upwards.
        let passes: Vec<f64> = (values.windows(2).zip(late.windows(2)))
            .filter(|(v, _)| v[0] < mean && v[1] >= mean)
            .map(|(v, p)| p[0].at + (p[1].at - p[0].at) * (mean - v[0]) / (v[1] - v[0]))
            .collect();
        let moves = half > 1e-3 * mean.abs() && half > 0.0;
        match (passes.first(), passes.last()) {
            (Some(first), Some(last)) if moves && passes.len() > 3 => Swing {
                mean: between(late, &values, [*first, *last]).unwrap_or(mean),
                half,
                beats: Some((passes.len() - 1) as f64 / (last - first)),
            },
            _ => Swing {
                mean,
                half,
                beats: None,
            },
        }
    }

    /// The times and the values of `of` that count for means.
    fn late(&self, of: impl Fn(&CoursePoint) -> f64) -> (Vec<f64>, Vec<f64>) {
        let late = self.points[self.first()..].iter();
        late.map(|p| (p.at, of(p))).unzip()
    }

    /// How far the mean of `of` may be off because the course is no longer than it is; `None`:
    /// it is too short to tell.
    pub fn doubt(&self, of: impl Fn(&CoursePoint) -> f64) -> Option<f64> {
        let (times, values) = self.late(of);
        Some(2.0 * doubt_of_mean(&even(&times, &values)?.1)?)
    }

    pub fn spectrum(&self, of: impl Fn(&CoursePoint) -> f64) -> Option<Spectrum> {
        let (times, values) = self.late(of);
        Spectrum::of(&times, &values)
    }

    /// When the start has died: from there on the mean of `of` moves by less than its own doubt
    /// if still more is left out, s. `None`: not within the first half.
    pub fn settles(&self, of: impl Fn(&CoursePoint) -> f64) -> Option<f64> {
        let (times, values): (Vec<f64>, Vec<f64>) =
            self.points.iter().map(|p| (p.at, of(p))).unzip();
        let (step, v) = even(&times, &values)?;
        let piece = v.len() / PIECES;
        if piece == 0 {
            return None;
        }
        let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
        let died = |k: &usize| {
            let (now, next) = (&v[k * piece..], &v[(k + 1) * piece..]);
            let off = (mean(now) - mean(next)).abs();
            off <= 1e-12 * mean(now).abs()
                || doubt_of_mean(now).is_some_and(|doubt| off < 2.0 * doubt)
        };
        let first = (0..=MOST_GONE).find(died)?;
        Some(times[0] + step * (first * piece) as f64)
    }
}

/// The mean of the straight lines through `values` between two times.
fn between(late: &[CoursePoint], values: &[f64], [from, to]: [f64; 2]) -> Option<f64> {
    let mut sum = 0.0;
    for (p, v) in late.windows(2).zip(values.windows(2)) {
        let (a, b) = (p[0].at.max(from), p[1].at.min(to));
        if b <= a {
            continue;
        }
        let at = |t: f64| v[0] + (v[1] - v[0]) * (t - p[0].at) / (p[1].at - p[0].at);
        sum += 0.5 * (at(a) + at(b)) * (b - a);
    }
    (to > from).then(|| sum / (to - from))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    fn course(of: impl Fn(f64) -> f64) -> Course {
        let point = |i: u32| {
            let at = 0.01 * f64::from(i);
            CoursePoint {
                at,
                force: DVec3::X * of(at),
                ..CoursePoint::default()
            }
        };
        Course {
            points: (0..1000).map(point).collect(),
            ..Course::default()
        }
    }

    #[test]
    fn a_swing_is_read_without_its_beginning() {
        let c = course(|t| 5.0 + 0.5 * (TAU * 2.0 * t).sin() + 9.0 * (-3.0 * t).exp());
        let s = c.swing(|p| p.force.x);
        assert!((s.mean - 5.0).abs() < 0.01, "{s:?}");
        assert!((s.half - 0.5).abs() < 0.01, "{s:?}");
        assert!((s.beats.unwrap() - 2.0).abs() < 0.01, "{s:?}");
    }

    #[test]
    fn what_comes_to_rest_does_not_beat() {
        let s = course(|t| 5.0 - (-3.0 * t).exp()).swing(|p| p.force.x);
        assert_eq!(s.beats, None);
        assert!((s.mean - 5.0).abs() < 1e-3);
        assert_eq!(Course::default().swing(|p| p.loss), Swing::default());
    }

    /// The last period is not whole: the mean of all would be off by 1 %.
    #[test]
    fn a_beat_is_taken_over_whole_periods() {
        let mut c = course(|t| 1.0 + (TAU * 0.6 * t).sin());
        c.from = Some(2.0);
        let s = c.swing(|p| p.force.x);
        assert!((s.mean - 1.0).abs() < 2e-3, "{s:?}");
    }

    /// Steps of unlike length count with it.
    #[test]
    fn a_long_step_counts_more() {
        let point = |at: f64, x: f64| CoursePoint {
            at,
            force: DVec3::X * x,
            ..CoursePoint::default()
        };
        let c = Course {
            points: vec![point(1.0, 7.0), point(2.0, 1.0), point(5.0, 2.0)],
            from: Some(1.0),
            ..Course::default()
        };
        assert_eq!(c.swing(|p| p.force.x).mean, 1.75);
    }

    #[test]
    fn a_start_is_seen_to_die() {
        // A small swing beside which the start is nothing after about a second.
        let c = course(|t| 5.0 + 0.2 * (TAU * 1.7 * t).sin() + 3.0 * (-4.0 * t).exp());
        let at = c.settles(|p| p.force.x).unwrap();
        assert!((0.4..3.0).contains(&at), "{at}");
        assert_eq!(course(|t| t).settles(|p| p.force.x), None);
        assert_eq!(course(|_| 2.0).settles(|p| p.force.x), Some(0.0));
    }
}
