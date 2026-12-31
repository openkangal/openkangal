// SPDX-License-Identifier: AGPL-3.0-or-later
//! One ball or roller between its races while it is thrown outward
//! (docs/design/bearings.md, "One ball").
//!
//! Its middle settles where the energy of its two contacts less the work of
//! the pull outward is least. That energy has one lowest place, so it is
//! always found, and it changes with the place of the ring as the ring is
//! pushed back.

use crate::contact::Contact;
use glam::{DMat2, DVec2};

/// The two contacts of a rolling element.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Seat {
    pub inner: Contact,
    pub outer: Contact,
    pub form: Form,
}

/// What lies between the races.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Form {
    /// How far the middle of a ball is from the middles of the curves of the
    /// inner and the outer groove when they just touch.
    Ball([f64; 2]),
    Roller,
    /// Angles from the plane across the axis, radians: of the pushes of inner and
    /// outer race, and of the face of the rib of the inner ring.
    Cone {
        races: [f64; 2],
        rib: f64,
    },
}

/// A rolling element that has settled.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Settled {
    pub energy: f64,
    /// What it pushes the inner ring back with, along the axis and outward.
    pub push: DVec2,
    /// How `push` grows when the inner ring moves.
    pub stiffness: DMat2,
    /// The forces on the inner and the outer race.
    pub forces: [f64; 2],
    /// The contact angles there, radians.
    pub angles: [f64; 2],
    /// The force of a rib on the end of a cone roller, N.
    pub rib: f64,
}

/// Steps to the lowest energy, at most: it takes about five.
const STEPS: usize = 100;

impl Seat {
    /// `apart` is, of a ball, the way from the middle of the curve of the outer
    /// groove to that of the inner one, along the axis and outward; of a
    /// roller, how far the races are pressed towards each other (outward); of a
    /// cone roller, how far the inner ring has moved onto it.
    pub fn settle(&self, apart: DVec2, thrown: f64) -> Settled {
        match self.form {
            Form::Ball(reach) => self.ball(reach, apart, thrown),
            Form::Roller => self.roller(apart.y, thrown),
            Form::Cone { races, rib } => self.cone(races, rib, apart, thrown),
        }
    }

    /// The seat with the inner ring tilted against the outer one by `tilt` along
    /// the roller, which leans half of the way.
    pub fn tilted(&self, tilt: f64) -> Seat {
        let mut out = *self;
        for race in [&mut out.inner, &mut out.outer] {
            if let Some(p) = &mut race.profile {
                p.tilt = 0.5 * tilt;
            }
        }
        out
    }

    /// The inner ring has moved by `moved`. The roller leans on the rib, so it
    /// can only slide along it: by `s` away from the ring, which presses it onto
    /// the outer race the less and on the inner one the more.
    fn cone(&self, races: [f64; 2], rib: f64, moved: DVec2, thrown: f64) -> Settled {
        let normal = |a: f64| DVec2::new(a.sin(), a.cos());
        let [ni, no] = races.map(normal);
        let slides = DVec2::new(rib.sin(), rib.cos());
        let (b, a) = (ni.dot(slides), no.dot(slides));
        let out = moved.dot(no);
        let pull = thrown * slides.y;
        let left = |s: f64| b * self.inner.force(s * b) - a * self.outer.force(out - s * a) + pull;
        // There the outer race alone holds what is thrown.
        let most = (out - self.outer.approach(pull / a)) / a;
        // Neither side carries at the ends, tilted slices included.
        let mut low = most.min(self.lowest() / b);
        let mut high = (out - self.lowest()) / a;
        for _ in 0..80 {
            let s = 0.5 * (low + high);
            if left(s) > 0.0 {
                high = s;
            } else {
                low = s;
            }
        }
        let s = 0.5 * (low + high);
        let forces = [self.inner.force(s * b), self.outer.force(out - s * a)];
        let [ki, ko] = [self.inner.slope(s * b), self.outer.slope(out - s * a)];
        let soft = b * b * ki + a * a * ko;
        let stiff = if soft > 0.0 {
            ko * b * b * ki / soft
        } else {
            0.0
        };
        Settled {
            energy: self.inner.energy(s * b) + self.outer.energy(out - s * a)
                - thrown * (moved.y - s * slides.y),
            push: forces[1] * no - DVec2::new(0.0, thrown),
            stiffness: DMat2::from_cols(no * no.x, no * no.y) * stiff,
            forces,
            angles: races,
            rib: (forces[1] * no.x - forces[0] * ni.x) / rib.cos(),
        }
    }

    /// An approach at which no slice of the inner race carries, mm.
    fn lowest(&self) -> f64 {
        match self.inner.profile {
            Some(p) => -p.tilt.abs() * p.length,
            None => 0.0,
        }
    }

    fn ball(&self, reach: [f64; 2], apart: DVec2, thrown: f64) -> Settled {
        let at = |middle: DVec2| Pressed::of(self, reach, apart, middle, thrown);
        // Also there when the ball lies free.
        let loose = 1e-9 * self.outer.stiffness;
        let mut middle = apart * (reach[1] / (reach[0] + reach[1]));
        let mut now = at(middle);
        for _ in 0..STEPS {
            let scale = 1.0 + thrown + now.forces[0] + now.forces[1];
            if now.gradient.length() < 1e-10 * scale {
                break;
            }
            let bend = now.bend[0] + now.bend[1] + DMat2::from_diagonal(DVec2::splat(loose));
            let mut step = -(bend.inverse() * now.gradient);
            let most = 0.2 * (reach[0] + reach[1]);
            if step.length() > most {
                step *= most / step.length();
            }
            let falls = now.gradient.dot(step);
            let mut next = at(middle + step);
            for _ in 0..60 {
                let room = 1e-14 * now.energy.abs();
                if next.energy <= now.energy + 1e-4 * falls + room {
                    break;
                }
                step *= 0.5;
                next = at(middle + step);
            }
            (middle, now) = (middle + step, next);
        }
        let bend = now.bend[0] + now.bend[1] + DMat2::from_diagonal(DVec2::splat(loose));
        let angle = |n: DVec2| n.x.atan2(n.y);
        Settled {
            energy: now.energy,
            push: now.forces[0] * now.ways[0],
            // The ball moves along and takes a part of the way.
            stiffness: now.bend[0] - now.bend[0] * bend.inverse() * now.bend[0],
            forces: now.forces,
            angles: now.ways.map(angle),
            rib: 0.0,
        }
    }

    fn roller(&self, pressed: f64, thrown: f64) -> Settled {
        // With crowned or tilted rollers a slice touches before the middle does.
        let room = -self.lowest() + self.outer.crown() + self.inner.crown();
        let high = pressed.max(0.0) + self.outer.approach(thrown).max(0.0) + room;
        let (mut low, mut high) = (-room, high);
        for _ in 0..100 {
            let x = 0.5 * (low + high);
            if self.outer.force(x) - self.inner.force(pressed - x) > thrown {
                high = x;
            } else {
                low = x;
            }
        }
        let x = 0.5 * (low + high);
        let (inner, outer) = (pressed - x, x);
        let [ki, ko] = [self.inner.slope(inner), self.outer.slope(outer)];
        let along = if ki > 0.0 && ki + ko > 0.0 {
            ki * ko / (ki + ko)
        } else {
            0.0
        };
        let force = self.inner.force(inner);
        Settled {
            energy: self.inner.energy(inner) + self.outer.energy(outer) - thrown * x,
            push: DVec2::new(0.0, force),
            stiffness: DMat2::from_diagonal(DVec2::new(0.0, along)),
            forces: [force, self.outer.force(outer)],
            angles: [0.0; 2],
            rib: 0.0,
        }
    }
}

/// A ball at a place: inner race first.
struct Pressed {
    energy: f64,
    /// What it is pushed with, turned round: none where it stays.
    gradient: DVec2,
    forces: [f64; 2],
    /// Along the contacts, from the outer race to the inner one.
    ways: [DVec2; 2],
    /// How each contact answers a small motion.
    bend: [DMat2; 2],
}

impl Pressed {
    fn of(seat: &Seat, reach: [f64; 2], apart: DVec2, middle: DVec2, thrown: f64) -> Pressed {
        let arms = [apart - middle, middle];
        let contacts = [&seat.inner, &seat.outer];
        let long = arms.map(|a| a.length().max(f64::MIN_POSITIVE));
        let one = |i: usize| {
            let approach = long[i] - reach[i];
            let (force, way) = (contacts[i].force(approach), arms[i] / long[i]);
            let along = DMat2::from_cols(way * way.x, way * way.y);
            let bend =
                along * contacts[i].slope(approach) + (DMat2::IDENTITY - along) * (force / long[i]);
            (contacts[i].energy(approach), force, way, bend)
        };
        let (inner, outer) = (one(0), one(1));
        Pressed {
            energy: inner.0 + outer.0 - thrown * middle.y,
            gradient: outer.2 * outer.1 - inner.2 * inner.1 - DVec2::new(0.0, thrown),
            forces: [inner.1, outer.1],
            ways: [inner.2, outer.2],
            bend: [inner.3, outer.3],
        }
    }
}
