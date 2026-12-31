// SPDX-License-Identifier: AGPL-3.0-or-later
//! The line of a round pipe: one straight stretch, or several with bends between them
//! (docs/design/frame-case.md, "Pipes and bends"), and the straight pieces it is computed
//! with.

use super::shape::up_of;
use super::way::Way;
use glam::{DQuat, DVec3};
use kangal_shell::Section;

/// Pieces of a line without bends would be so many; each straight stretch between bends
/// has as many of them as its share, and these at least.
const PIECES: f64 = 16.0;
const OF_STRETCH: usize = 4;
/// Degrees a piece of a bend goes around at most.
const AROUND: f64 = 4.0;

/// What a stretch turns about when it is a bend.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turn {
    pub centre: DVec3,
    /// Of length 1; the way goes about it anticlockwise.
    pub axis: DVec3,
    /// Radians, above 0.
    pub angle: f64,
}

/// A piece of the line, straight or part of a circle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stretch {
    pub from: DVec3,
    pub to: DVec3,
    pub turn: Option<Turn>,
}

impl Turn {
    fn arm(&self, from: DVec3, t: f64) -> DVec3 {
        DQuat::from_axis_angle(self.axis, t * self.angle) * (from - self.centre)
    }
}

impl Stretch {
    pub fn straight(from: DVec3, to: DVec3) -> Stretch {
        Stretch {
            from,
            to,
            turn: None,
        }
    }

    pub fn radius(&self) -> Option<f64> {
        Some(self.from.distance(self.turn?.centre))
    }

    pub fn length(&self) -> f64 {
        match self.turn {
            Some(t) => t.angle * self.from.distance(t.centre),
            None => self.from.distance(self.to),
        }
    }

    pub fn at(&self, t: f64) -> DVec3 {
        match self.turn {
            Some(own) => own.centre + own.arm(self.from, t),
            None => self.from.lerp(self.to, t),
        }
    }

    /// The way it goes on at `t`, of length 1.
    pub fn along(&self, t: f64) -> DVec3 {
        match self.turn {
            Some(own) => own.axis.cross(own.arm(self.from, t)).normalize(),
            None => (self.to - self.from).normalize(),
        }
    }

    /// The same the other way round.
    pub fn back(&self) -> Stretch {
        Stretch {
            from: self.to,
            to: self.from,
            turn: self.turn.map(|t| Turn { axis: -t.axis, ..t }),
        }
    }
}

/// The whole line of a pipe from its first end to the second.
#[derive(Clone, Debug, PartialEq)]
pub struct Run(pub Vec<Stretch>);

impl Run {
    pub fn length(&self) -> f64 {
        self.0.iter().map(Stretch::length).sum()
    }

    /// Out of the pipe at its first or its second end, of length 1.
    pub fn out_of(&self, end: usize) -> DVec3 {
        match end {
            0 => -self.0[0].along(0.0),
            _ => self.0[self.0.len() - 1].along(1.0),
        }
    }

    /// How many straight pieces each stretch is computed with.
    fn counts(&self) -> impl Iterator<Item = usize> + '_ {
        let whole = self.length();
        self.0.iter().map(move |s| match s.turn {
            Some(turn) => ((turn.angle.to_degrees() / AROUND).ceil() as usize).max(2),
            None if self.0.len() == 1 => 1,
            None => ((PIECES * s.length() / whole).ceil() as usize).max(OF_STRETCH),
        })
    }

    /// The stretch each piece of [`Run::way`] is on.
    pub(super) fn stretches(&self) -> Vec<usize> {
        let counts = self.counts().enumerate();
        counts.flat_map(|(k, n)| vec![k; n]).collect()
    }

    /// The line in straight pieces, all with one section. Along a bend `z` of the section
    /// is the axis of that.
    pub(super) fn way(&self, section: &Section) -> Way {
        let mut out = Way {
            points: vec![self.0[0].from],
            ups: Vec::new(),
            sections: vec![section.clone()],
            bends: Vec::new(),
        };
        for (s, count) in self.0.iter().zip(self.counts()) {
            for k in 0..count {
                out.points.push(s.at((k + 1) as f64 / count as f64));
                match (s.turn, s.radius()) {
                    (Some(turn), Some(radius)) => {
                        let middle = s.at((k as f64 + 0.5) / count as f64);
                        out.ups.push(turn.axis);
                        (out.bends).push(((turn.centre - middle).normalize(), radius));
                    }
                    _ => {
                        out.ups.push(up_of(s.along(0.0)));
                        out.bends.push((DVec3::ZERO, f64::INFINITY));
                    }
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_shell::Profile;
    use std::f64::consts::FRAC_PI_2;

    #[test]
    fn a_way_goes_around_its_bend() {
        let bend = Stretch {
            from: DVec3::X * 100.0,
            to: DVec3::new(150.0, 50.0, 0.0),
            turn: Some(Turn {
                centre: DVec3::new(100.0, 50.0, 0.0),
                axis: DVec3::Z,
                angle: FRAC_PI_2,
            }),
        };
        let run = Run(vec![
            Stretch::straight(DVec3::ZERO, bend.from),
            bend,
            Stretch::straight(bend.to, DVec3::new(150.0, 150.0, 0.0)),
        ]);
        let whole = 200.0 + 50.0 * FRAC_PI_2;
        assert!((run.length() - whole).abs() < 1e-9);
        assert!(bend.at(1.0).distance(bend.to) < 1e-9);
        assert!((bend.along(0.0) - DVec3::X).length() < 1e-9);
        assert!((run.out_of(1) - DVec3::Y).length() < 1e-9);
        let back = bend.back();
        assert!(back.at(0.3).distance(bend.at(0.7)) < 1e-9);

        let section = Profile::Tube {
            diameter: 20.0,
            wall: 2.0,
        };
        let way = run.way(&section.section().unwrap());
        let on = run.stretches();
        // 90 degrees by at most 4.
        assert_eq!(on.iter().filter(|s| **s == 1).count(), 23);
        assert_eq!((way.points.len(), way.ups.len()), (on.len() + 1, on.len()));
        assert_eq!(way.bends.len(), on.len());
        let chords: f64 = way.points.windows(2).map(|w| w[0].distance(w[1])).sum();
        assert!(chords < whole && chords > whole * (1.0 - 2e-4));
    }
}
