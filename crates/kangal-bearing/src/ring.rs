// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the inner ring settles on all its balls or rollers
//! (docs/design/bearings.md, "The ring").

use crate::element::{Seat, Settled};
use crate::BearingError;
use glam::{DMat3, DVec2, DVec3};
use std::f64::consts::TAU;

/// A row of rolling elements, the first in the direction of the load.
pub(crate) struct Row {
    pub seat: Seat,
    pub count: usize,
    /// [`Seat::settle`] with the ring where it is made.
    pub apart: DVec2,
    /// The pull outward of each, N.
    pub thrown: f64,
    /// A step of the ring is no longer, mm.
    pub step: f64,
    /// The inner ring is tilted against the outer one, in the plane of the load,
    /// radians; and the radius at which that moves its race along the axis, mm.
    pub tilt: f64,
    pub arm: f64,
}

/// The ring in balance. Along the axis first, then across it: `y` along the
/// load, `z` square to it.
pub(crate) struct Balance {
    pub place: DVec3,
    pub each: Vec<Settled>,
    /// What the row pushes the ring back with.
    pub push: DVec3,
    pub stiffness: DMat3,
    energy: f64,
}

const STEPS: usize = 300;
/// What may be left of the forces, as a part of them.
const LEFT: f64 = 1e-7;

impl Row {
    /// The angle of each around the axis, from the load on.
    pub fn around(&self, i: usize) -> f64 {
        TAU * i as f64 / self.count as f64
    }

    /// How far the inner race is tilted at one of them.
    fn tilt_at(&self, i: usize) -> f64 {
        self.tilt * self.around(i).cos()
    }

    /// The seat of one of them.
    pub fn seat_of(&self, i: usize) -> Seat {
        match self.tilt == 0.0 {
            true => self.seat,
            false => self.seat.tilted(self.tilt_at(i)),
        }
    }

    /// The moment that keeps the ring tilted, N·mm.
    pub fn moment(&self, now: &Balance) -> f64 {
        let of = |(i, s): (usize, &Settled)| {
            let seat = self.seat_of(i);
            let own = seat.inner.moment(s.forces[0]) + seat.outer.moment(s.forces[1]);
            (self.arm * s.push.x + 0.5 * own) * self.around(i).cos()
        };
        now.each.iter().enumerate().map(of).sum()
    }

    fn at(&self, place: DVec3) -> Balance {
        let mut out = Balance {
            place,
            each: Vec::with_capacity(self.count),
            push: DVec3::ZERO,
            stiffness: DMat3::ZERO,
            energy: 0.0,
        };
        for i in 0..self.count {
            let (s, c) = self.around(i).sin_cos();
            let along = place.x + self.arm * self.tilt_at(i);
            let own = DVec2::new(along, place.y * c + place.z * s);
            let one = self.seat_of(i).settle(self.apart + own, self.thrown);
            let k = one.stiffness;
            // Along the axis, outward at this one.
            let (along, out_there) = (DVec3::X, DVec3::new(0.0, c, s));
            out.push += along * one.push.x + out_there * one.push.y;
            let ways = [along, out_there];
            for (a, u) in ways.into_iter().enumerate() {
                for (b, w) in ways.into_iter().enumerate() {
                    out.stiffness += outer(u, w) * k.col(b)[a];
                }
            }
            out.energy += one.energy;
            out.each.push(one);
        }
        out
    }

    /// Under `load`; `held`: the ring cannot move along the axis from this
    /// place, whatever the force.
    pub fn settle(&self, load: DVec3, held: Option<f64>) -> Result<Balance, BearingError> {
        let load = match held {
            Some(_) => DVec3::new(0.0, load.y, load.z),
            None => load,
        };
        let free = match held {
            Some(_) => DVec3::new(0.0, 1.0, 1.0),
            None => DVec3::ONE,
        };
        let mut now = self.at(DVec3::X * held.unwrap_or(0.0));
        let limit = LEFT * (1.0 + load.length() + self.thrown);
        // Something to lean on while nothing touches.
        let loose = 1e-6 * self.seat.outer.slope(1e-3 + self.seat.outer.crown());
        for _ in 0..STEPS {
            let left = (load - now.push) * free;
            if left.length() < limit {
                return Ok(now);
            }
            let mut bend = now.stiffness + DMat3::from_diagonal(DVec3::splat(loose));
            if held.is_some() {
                bend.x_axis = DVec3::X;
                bend.y_axis.x = 0.0;
                bend.z_axis.x = 0.0;
            }
            let mut step = bend.inverse() * left;
            if step.length() > self.step {
                step *= self.step / step.length();
            }
            let gains = left.dot(step);
            let work = |b: &Balance| b.energy - load.dot(b.place);
            let before = work(&now);
            let mut next = self.at(now.place + step);
            for _ in 0..50 {
                let room = 1e-12 * now.energy.abs();
                if work(&next) <= before - 1e-4 * gains + room {
                    break;
                }
                step *= 0.5;
                next = self.at(now.place + step);
            }
            now = next;
        }
        Err(BearingError::NoBalance)
    }
}

/// `u wᵀ`.
fn outer(u: DVec3, w: DVec3) -> DMat3 {
    DMat3::from_cols(u * w.x, u * w.y, u * w.z)
}
