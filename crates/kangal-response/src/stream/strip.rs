// SPDX-License-Identifier: AGPL-3.0-or-later
//! A strip of a blade, a piece of its span, and what the stream does on it to
//! the motions of a wheel.

use super::{Push, Pushes, Row, FASTEST};
use crate::{Complex, ResponseError};

/// A piece of the span of a blade as a thin plate; any consistent units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strip {
    /// Its part of the span.
    pub width: f64,
    pub half_chord: f64,
    /// From blade to blade around the wheel.
    pub distance: f64,
    /// From the axis to the chord, rad, above 0 when the back edge lies
    /// further against the turning.
    pub stagger: f64,
    /// Of the stream as the blade has it.
    pub speed: f64,
    pub density: f64,
}

/// How a motion of the wheel moves a strip.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Moves {
    /// Its middle, square to the chord, down (the lift of a gust is up), in
    /// half chords.
    pub down: Complex,
    /// Its nose up, rad.
    pub turned: Complex,
}

impl Strip {
    /// `w b / W`.
    pub fn quickness(&self, omega: f64) -> f64 {
        omega * self.half_chord / self.speed
    }

    /// Can the forces be worked out at `omega`?
    pub fn holds_at(&self, omega: f64) -> bool {
        self.quickness(omega) <= FASTEST
    }

    /// The forces on it at `omega`, rad/s, when the next blade against the
    /// turning is ahead by `step`, rad.
    pub fn pushes(&self, omega: f64, step: f64) -> Result<Pushes, ResponseError> {
        let row = Row {
            distance: self.distance / self.half_chord,
            stagger: self.stagger,
            step,
        };
        row.pushes(self.quickness(omega))
    }

    /// What a push does to the motion `own` of the wheel.
    fn work(&self, own: &Moves, push: Push) -> Complex {
        let force = self.density * (self.speed * self.half_chord).powi(2) * self.width;
        (own.turned.conjugate() * push.moment - own.down.conjugate() * push.lift) * force
    }

    /// The part of `uᴴ f` that the motion `by` causes on the motion `own`,
    /// for shapes of the modal mass 1.
    pub fn between(&self, pushes: &Pushes, own: &Moves, by: &Moves) -> Complex {
        self.work(own, pushes.down) * by.down + self.work(own, pushes.turned) * by.turned
    }

    /// The force on the motion `own` of a gust with this speed at the middle
    /// of the chord, square to it and up.
    pub fn driven_by(&self, pushes: &Pushes, own: &Moves, gust: Complex) -> Complex {
        self.work(own, pushes.gust) * gust * (1.0 / self.speed)
    }
}
