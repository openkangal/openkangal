// SPDX-License-Identifier: AGPL-3.0-or-later
//! A row of balls or rollers under load at a speed
//! (docs/design/bearings.md).

use crate::contact::{Contact, Profile, Solid};
use crate::element::{Form, Seat};
use crate::error::{check, not_negative, positive};
use crate::ring::{Balance, Row};
use crate::{Answer, BearingError};
use glam::{DVec2, DVec3};
use std::f64::consts::PI;

/// The most rolling elements in a row.
const MOST: usize = 500;

/// What runs between the rings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Balls {
        /// The radii of the inner and the outer groove over the diameter of a
        /// ball.
        grooves: [f64; 2],
        /// The contact angle without load, radians; 0: a deep groove.
        angle: f64,
    },
    /// Cylindrical rollers; they carry nothing along the axis.
    Rollers {
        /// Of the line they carry on.
        length: f64,
    },
    /// Cone rollers, which carry along the axis one way.
    Cones {
        length: f64,
        /// Of the pushes of the inner and the outer race from the plane across
        /// the axis, radians.
        angles: [f64; 2],
        /// Of the face of the rib that holds them at their thick end, from the
        /// same plane, radians.
        rib: f64,
    },
}

/// A rolling bearing of one row whose inner ring turns.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rolling {
    pub kind: Kind,
    /// Of a ball or a roller, in the middle of its length, mm.
    pub diameter: f64,
    /// Of the circle their middles are on, mm.
    pub circle: f64,
    pub count: usize,
    /// How far the inner ring can be moved from side to side; below zero: it
    /// is pressed in. Not for balls with a contact angle.
    pub clearance: f64,
    /// How much thinner rollers are at their ends, mm on each side.
    pub crown: f64,
    pub element: Solid,
    pub rings: Solid,
}

/// What the bearing carries.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Working {
    /// N, across the axis and along it. The one along the axis presses the
    /// balls onto their races.
    pub radial: f64,
    pub axial: f64,
    /// N, along the axis beside the load.
    pub preload: f64,
    /// The rings are held where preload and load put them at rest, as by a
    /// nut; else springs keep up the force at every speed.
    pub fixed: bool,
    /// The inner ring is tilted against the outer one, in the plane of the
    /// load across the axis, radians.
    pub tilt: f64,
}

/// One ball or roller, the inner race first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Element {
    /// The angle around the axis from the load on, radians.
    pub around: f64,
    pub forces: [f64; 2],
    /// Contact angles, radians.
    pub angles: [f64; 2],
    /// The largest pressures, MPa.
    pub pressures: [f64; 2],
    /// The even force that tires the races as much, N; the force itself unless
    /// a roller carries unevenly along its length.
    pub tiring: [f64; 2],
    /// Of the rib on the end of a cone roller, N.
    pub rib: f64,
}

/// The bearing at a speed.
#[derive(Clone, Debug, PartialEq)]
pub struct State {
    /// rad/s.
    pub speed: f64,
    /// How far the inner ring has moved along the axis and along the load, mm.
    pub moved: [f64; 2],
    /// What it carries along the axis; other than the load when the rings
    /// are held.
    pub axial: f64,
    pub elements: Vec<Element>,
    /// The pull outward of each, N.
    pub thrown: f64,
    /// Across the axis, `x` along the load: the ring does not move along the
    /// axis meanwhile. A rolling bearing damps next to nothing.
    pub answer: Answer,
    /// Along the axis, N/mm.
    pub axial_stiffness: f64,
    /// The moment that keeps the ring tilted, N·mm.
    pub moment: f64,
}

impl State {
    /// The largest force on the inner and the outer race.
    pub fn most_loaded(&self) -> [f64; 2] {
        self.most(|e| e.forces)
    }

    /// The largest pressure there, MPa.
    pub fn most_pressed(&self) -> [f64; 2] {
        self.most(|e| e.pressures)
    }

    fn most(&self, of: impl Fn(&Element) -> [f64; 2]) -> [f64; 2] {
        let all = self.elements.iter().map(of);
        all.fold([0.0_f64; 2], |m, v| [m[0].max(v[0]), m[1].max(v[1])])
    }
}

impl Rolling {
    /// Can it be computed with?
    pub fn check(&self) -> Result<(), BearingError> {
        positive(self.diameter, "the diameter of a ball or roller")?;
        positive(self.circle, "the diameter of the circle of the balls")?;
        check((3..=MOST).contains(&self.count), "the number of balls")?;
        let round = (PI / self.count as f64).sin() * self.circle;
        check(
            self.diameter < round,
            "the balls: so many of this size do not fit on their circle",
        )?;
        check(self.clearance.is_finite(), "the clearance")?;
        not_negative(self.crown, "the crown of the rollers")?;
        for m in [&self.element, &self.rings] {
            positive(m.young, "the elastic modulus")?;
            positive(m.density, "the density")?;
            check((0.0..0.5).contains(&m.poisson), "the Poisson ratio")?;
        }
        match self.kind {
            Kind::Balls { grooves, angle } => {
                let around = |f: &f64| (0.501..=1.0).contains(f);
                check(
                    grooves.iter().all(around),
                    "the radius of a groove: above half the ball and up to the whole",
                )?;
                check((0.0..1.5).contains(&angle), "the contact angle")
            }
            Kind::Rollers { length } => positive(length, "the length of a roller"),
            Kind::Cones {
                length,
                angles: [inner, outer],
                rib,
            } => {
                positive(length, "the length of a roller")?;
                check(
                    inner > 0.0 && outer >= inner && outer < 1.2,
                    "the angles of cone rollers: that of the inner race is above 0 and not above \
                     that of the outer one",
                )?;
                check(
                    (0.0..=outer).contains(&rib),
                    "the angle of the rib: from 0 to that of the outer race",
                )
            }
        }
    }

    /// The contact angle without load, radians.
    pub fn angle(&self) -> f64 {
        match self.kind {
            Kind::Balls { angle, .. } => angle,
            Kind::Rollers { .. } => 0.0,
            Kind::Cones { angles, .. } => 0.5 * (angles[0] + angles[1]),
        }
    }

    /// The part of the circle a ball takes, seen across its contact.
    pub(crate) fn share(&self) -> f64 {
        self.diameter * self.angle().cos() / self.circle
    }

    /// The curvature of ball and race added up along the way it rolls: inner
    /// race, outer race.
    fn rolling_curvatures(&self) -> [f64; 2] {
        let own = 2.0 / self.diameter;
        let g = self.share();
        [own / (1.0 - g), own / (1.0 + g)]
    }

    /// The contacts at the inner and the outer race.
    pub(crate) fn contacts(&self) -> [Contact; 2] {
        let along = self.rolling_curvatures();
        std::array::from_fn(|i| match self.kind {
            Kind::Balls { grooves, .. } => {
                let across = (2.0 - 1.0 / grooves[i]) / self.diameter;
                Contact::point(&self.element, &self.rings, across, along[i])
            }
            Kind::Rollers { length } | Kind::Cones { length, .. } => {
                Contact::line(&self.element, &self.rings, along[i], length)
            }
        })
    }

    /// The pull outward of a ball or roller at `speed`, N: it goes around
    /// with a little less than half the speed of the shaft.
    pub fn thrown(&self, speed: f64) -> f64 {
        let volume = match self.kind {
            Kind::Balls { .. } => PI / 6.0 * self.diameter.powi(3),
            Kind::Rollers { length } | Kind::Cones { length, .. } => {
                PI / 4.0 * self.diameter.powi(2) * length
            }
        };
        let around = 0.5 * speed * (1.0 - self.share());
        self.element.density * volume * 0.5 * self.circle * around * around
    }

    fn row(&self, speed: f64, tilt: f64) -> Row {
        let [mut inner, mut outer] = self.contacts();
        if let Kind::Rollers { length } | Kind::Cones { length, .. } = self.kind {
            let own = Profile {
                length,
                tilt: 0.0,
                crown: self.crown,
            };
            let uneven = tilt != 0.0 || self.crown > 0.0;
            inner.profile = uneven.then_some(own);
            outer.profile = uneven.then_some(own);
        }
        let (form, apart, step) = match self.kind {
            Kind::Balls { grooves, angle } => {
                let reach = grooves.map(|f| (f - 0.5) * self.diameter);
                let whole = reach[0] + reach[1];
                let given = if angle > 0.0 {
                    0.0
                } else {
                    0.5 * self.clearance
                };
                let apart = DVec2::new(whole * angle.sin(), whole * angle.cos() - given);
                (Form::Ball(reach), apart, 0.2 * whole)
            }
            Kind::Rollers { .. } => {
                let apart = DVec2::new(0.0, -0.5 * self.clearance);
                (Form::Roller, apart, 0.01 * self.diameter)
            }
            Kind::Cones { angles, rib, .. } => {
                let races = angles;
                (Form::Cone { races, rib }, DVec2::ZERO, 0.01 * self.diameter)
            }
        };
        Row {
            seat: Seat { inner, outer, form },
            count: self.count,
            apart,
            thrown: self.thrown(speed),
            step,
            tilt,
            // Cylindrical rollers slide along their races.
            arm: match self.kind {
                Kind::Rollers { .. } => 0.0,
                _ => 0.5 * self.circle,
            },
        }
    }

    /// The bearing carrying `work` at `speed`.
    pub fn at(&self, work: &Working, speed: f64) -> Result<State, BearingError> {
        self.check()?;
        not_negative(speed, "the speed")?;
        not_negative(work.radial, "the load across the axis")?;
        not_negative(work.axial, "the load along the axis")?;
        not_negative(work.preload, "the preload")?;
        check(work.tilt.abs() < 0.1, "the tilt of the ring: below 0.1 rad")?;
        let along = work.axial + work.preload;
        let rollers = matches!(self.kind, Kind::Rollers { .. });
        check(!rollers || along == 0.0, "a load along the axis of rollers")?;
        check(
            self.angle() == 0.0 || along > 0.0,
            "no load and no preload along the axis: a bearing with a contact angle needs one",
        )?;
        let load = DVec3::new(along, work.radial, 0.0);
        let row = self.row(speed, work.tilt);
        let held = if rollers {
            Some(0.0)
        } else if work.fixed {
            Some(self.row(0.0, work.tilt).settle(load, None)?.place.x)
        } else {
            None
        };
        Ok(self.state(speed, &row, &row.settle(load, held)?))
    }

    fn state(&self, speed: f64, row: &Row, now: &Balance) -> State {
        let of = |(i, s): (usize, &crate::element::Settled)| {
            let seat = row.seat_of(i);
            let races = [&seat.inner, &seat.outer];
            Element {
                around: row.around(i),
                forces: s.forces,
                angles: s.angles,
                pressures: std::array::from_fn(|k| races[k].pressure(s.forces[k])),
                tiring: std::array::from_fn(|k| races[k].tires_as(s.forces[k])),
                rib: s.rib,
            }
        };
        let k = |i: usize, j: usize| now.stiffness.col(j)[i];
        State {
            speed,
            moved: [now.place.x, now.place.y],
            axial: now.push.x,
            elements: now.each.iter().enumerate().map(of).collect(),
            thrown: row.thrown,
            answer: Answer {
                stiffness: [[k(1, 1), k(1, 2)], [k(2, 1), k(2, 2)]],
                damping: [[0.0; 2]; 2],
            },
            axial_stiffness: k(0, 0),
            moment: row.moment(now),
        }
    }
}
