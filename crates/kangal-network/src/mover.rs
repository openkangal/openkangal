// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the pressures of a network push about: the rod of a cylinder and the spool of a
//! valve. Each has a place and a speed of its own.
//!
//! While a network settles a rod is held where it starts: a rod that moves on evenly is not
//! at rest. Over time it is let go.

use crate::curve::Curve;

#[derive(Clone, Debug, PartialEq)]
pub struct Mover {
    pub name: String,
    pub what: Moves,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Moves {
    Rod(Rod),
    Spool(Spool),
}

/// A piston between two rooms, moving out of the first and into the second.
#[derive(Clone, Debug, PartialEq)]
pub struct Rod {
    /// The nodes of its rooms: each full of the fluid, with the volume that stays when the
    /// piston is all the way at its end. None: open to the surroundings.
    pub rooms: [Option<usize>; 2],
    /// m² each pressure acts on.
    pub areas: [f64; 2],
    /// m it can go, and where it starts.
    pub stroke: f64,
    pub start: f64,
    /// kg, with all that goes along with it.
    pub mass: f64,
    /// N that hold it back over time; below zero they pull it out.
    pub load: Curve,
    /// N for a metre: a spring that is loose where the rod is all the way in.
    pub spring: f64,
    /// N s/m.
    pub damping: f64,
    pub rub: Rub,
}

/// Rubbing of the seals, N. Under a load it holds the rod only nearly: it creeps by a part
/// of a millimetre in a second.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rub {
    pub moving: f64,
    /// Just before it slides.
    pub resting: f64,
    /// m/s at which the one has nearly become the other.
    pub fades: f64,
}

/// The spool of a valve, from -1 to 1 of its way, 0 being the middle.
#[derive(Clone, Debug, PartialEq)]
pub struct Spool {
    /// Where it is told to be over time; not looked at with a controller, whose output of a
    /// half is the middle.
    pub order: Curve,
    pub control: Option<usize>,
    /// How quickly it follows: its own frequency, rad/s, and the part of the critical
    /// damping it has.
    pub quick: f64,
    pub damping: f64,
}

/// A mover at one moment.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Moved {
    /// m of a rod, the part of its way of a spool.
    pub place: f64,
    /// The same in a second.
    pub speed: f64,
    /// N by the pressures alone.
    pub pushed: f64,
    /// A rod at one of its ends.
    pub at_end: bool,
}

/// m/s over which rubbing turns round with the speed.
const CREEP: f64 = 1e-3;
/// The end of the stroke gives by so much under the pressure below: our own choice.
const GIVES: f64 = 1e-5;
const PRESSED: f64 = 3e7;

impl Rub {
    fn at(&self, speed: f64) -> f64 {
        let fades = self.fades.max(1e-6);
        let more = (self.resting - self.moving).max(0.0) * (-(speed / fades).powi(2)).exp();
        (self.moving + more) * (speed / CREEP).tanh()
    }
}

impl Rod {
    /// The volume at each room beside the one that stays, m³.
    pub(crate) fn opens(&self, place: f64) -> [f64; 2] {
        [self.areas[0] * place, self.areas[1] * (self.stroke - place)]
    }

    /// N of the pressures `over` that around it, Pa.
    pub(crate) fn pushed(&self, over: [f64; 2]) -> f64 {
        self.areas[0] * over[0] - self.areas[1] * over[1]
    }

    /// N of the ends of the stroke: they push only back into it.
    fn stops(&self, place: f64, speed: f64) -> f64 {
        let stiff = PRESSED * self.areas[0].max(self.areas[1]) / GIVES;
        let damps = 2.0 * (stiff * self.mass).sqrt();
        let past = place - place.clamp(0.0, self.stroke);
        if past > 0.0 {
            -(stiff * past + damps * speed).max(0.0)
        } else if past < 0.0 {
            -(stiff * past + damps * speed).min(0.0)
        } else {
            0.0
        }
    }

    /// N on it in all.
    pub(crate) fn force(&self, time: f64, place: f64, speed: f64, over: [f64; 2]) -> f64 {
        self.pushed(over)
            - self.load.at(time)
            - self.spring * place
            - self.damping * speed
            - self.rub.at(speed)
            + self.stops(place, speed)
    }
}

impl Spool {
    pub(crate) fn wanted(&self, time: f64, signal: f64) -> f64 {
        let told = match self.control {
            Some(_) => 2.0 * signal - 1.0,
            None => self.order.at(time),
        };
        told.clamp(-1.0, 1.0)
    }
}

impl Mover {
    pub(crate) fn course(&self) -> Option<&Curve> {
        match &self.what {
            Moves::Rod(r) => Some(&r.load),
            Moves::Spool(s) => Some(&s.order),
        }
    }

    pub(crate) fn control(&self) -> Option<usize> {
        match &self.what {
            Moves::Rod(_) => None,
            Moves::Spool(s) => s.control,
        }
    }

    pub(crate) fn rod(&self) -> Option<&Rod> {
        match &self.what {
            Moves::Rod(r) => Some(r),
            Moves::Spool(_) => None,
        }
    }

    /// Where it starts.
    pub(crate) fn start(&self) -> f64 {
        match &self.what {
            Moves::Rod(r) => r.start,
            Moves::Spool(s) => s.wanted(0.0, 0.5),
        }
    }

    pub(crate) fn wrong(&self) -> Option<&'static str> {
        use crate::part::{below_zero, not_above_zero};
        match &self.what {
            Moves::Rod(r) => not_above_zero(&[
                ("the stroke", r.stroke),
                ("the mass", r.mass),
                ("the area of the piston", r.areas[0].max(r.areas[1])),
            ])
            .or_else(|| {
                below_zero(&[
                    ("the area of the piston", r.areas[0].min(r.areas[1])),
                    ("the spring", r.spring),
                    ("the damping", r.damping),
                    ("the rubbing", r.rub.moving.min(r.rub.resting)),
                ])
            })
            .or_else(|| {
                let there = (0.0..=r.stroke).contains(&r.start);
                (!there).then_some("where the rod starts")
            })
            .or_else(|| (r.rooms == [None; 2]).then_some("a cylinder without a room")),
            Moves::Spool(s) => not_above_zero(&[
                ("the frequency of the spool", s.quick),
                ("the damping of the spool", s.damping),
            ]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rod() -> Rod {
        Rod {
            rooms: [Some(0), Some(1)],
            areas: [2e-3, 1e-3],
            stroke: 0.3,
            start: 0.1,
            mass: 100.0,
            load: Curve::constant(500.0),
            spring: 0.0,
            damping: 0.0,
            rub: Rub::default(),
        }
    }

    #[test]
    fn forces_on_a_rod() {
        let r = rod();
        assert_eq!(r.force(0.0, 0.1, 0.0, [1e6, 5e5]), 2000.0 - 500.0 - 500.0);
        let [a, b] = r.opens(0.1);
        assert!((a - 2e-4).abs() < 1e-15 && (b - 2e-4).abs() < 1e-15);
        // At its end it is pushed back in, and never pulled.
        assert!(r.force(0.0, 0.300_01, 0.0, [0.0; 2]) < -1000.0);
        assert_eq!(r.force(0.0, 0.300_01, -1.0, [0.0; 2]), -500.0);
        assert!(r.force(0.0, -1e-5, 0.0, [0.0; 2]) > 1000.0);
    }

    #[test]
    fn rubbing_holds_and_slides() {
        let rub = Rub {
            moving: 100.0,
            resting: 150.0,
            fades: 0.05,
        };
        assert_eq!(rub.at(0.0), 0.0);
        assert!((rub.at(0.005) - 150.0).abs() < 1.0);
        assert!((rub.at(1.0) - 100.0).abs() < 1e-9);
        assert_eq!(rub.at(-1.0), -rub.at(1.0));
    }
}
