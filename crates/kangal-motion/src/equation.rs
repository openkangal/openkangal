// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the joints measure between two bodies, how it changes with their
//! motion, and the equations made of it (docs/design/motion.md, "Equations").

use crate::cam::Rim;
use crate::state::{Place, Speed, State};
use glam::DVec3;
use std::f64::consts::TAU;
use std::sync::Arc;

/// A point of a body, seen from its centre of mass.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct On {
    pub body: usize,
    pub point: DVec3,
}

/// A number that says how two bodies stand to each other. Directions are
/// those of the body they belong to.
#[derive(Clone, Debug)]
pub(crate) enum Measure {
    /// How far the second point is from the first along a direction of the
    /// first body.
    Along { from: On, to: On, axis: DVec3 },
    /// The cosine between a direction of each body.
    Square {
        bodies: [usize; 2],
        directions: [DVec3; 2],
    },
    /// The angle of the second body about an axis of the first, 0 where the
    /// two directions `zero` agree, all turns counted.
    Turn {
        bodies: [usize; 2],
        axis: DVec3,
        zero: [DVec3; 2],
        counter: usize,
    },
    /// How far the middle of a roller is outside its line on a cam.
    Rim(Arc<Rim>),
}

/// The change of a number with the motion of one body: with its centre, and
/// with its turning.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Slope {
    pub body: usize,
    pub along: DVec3,
    pub turning: DVec3,
}

impl Slope {
    pub fn times(&self, speed: &Speed) -> f64 {
        self.along.dot(speed.along) + self.turning.dot(speed.turning)
    }
}

impl Measure {
    pub fn value(&self, s: &State) -> f64 {
        match *self {
            Measure::Along { from, to, axis } => {
                let (a, b) = (&s.places[from.body], &s.places[to.body]);
                a.direction(axis)
                    .dot(b.point(to.point) - a.point(from.point))
            }
            Measure::Square { bodies, directions } => {
                let [a, b] = bodies.map(|i| &s.places[i]);
                a.direction(directions[0]).dot(b.direction(directions[1]))
            }
            Measure::Turn { counter, .. } => {
                let angle = self.angle(&s.places);
                angle + TAU * ((s.turned[counter] - angle) / TAU).round()
            }
            Measure::Rim(ref rim) => rim.value(&s.places),
        }
    }

    /// Of a turn: its angle up to whole turns.
    fn angle(&self, places: &[Place]) -> f64 {
        let Measure::Turn {
            bodies, axis, zero, ..
        } = *self
        else {
            return 0.0;
        };
        let [a, b] = bodies.map(|i| &places[i]);
        let (u, v) = (a.direction(zero[0]), b.direction(zero[1]));
        a.direction(axis).dot(u.cross(v)).atan2(u.dot(v))
    }

    pub fn slopes(&self, places: &[Place]) -> [Slope; 2] {
        let slope = |body, along, turning| Slope {
            body,
            along,
            turning,
        };
        match *self {
            Measure::Along { from, to, axis } => {
                let (a, b) = (&places[from.body], &places[to.body]);
                let e = a.direction(axis);
                let arm = b.direction(to.point);
                // From the centre of the first body to the second point.
                let reach = b.at + arm - a.at;
                [
                    slope(from.body, -e, e.cross(reach)),
                    slope(to.body, e, arm.cross(e)),
                ]
            }
            Measure::Square { bodies, directions } => {
                let u = places[bodies[0]].direction(directions[0]);
                let v = places[bodies[1]].direction(directions[1]);
                let c = v.cross(u);
                [
                    slope(bodies[0], DVec3::ZERO, -c),
                    slope(bodies[1], DVec3::ZERO, c),
                ]
            }
            Measure::Turn { bodies, axis, .. } => {
                let k = places[bodies[0]].direction(axis);
                [
                    slope(bodies[0], DVec3::ZERO, -k),
                    slope(bodies[1], DVec3::ZERO, k),
                ]
            }
            Measure::Rim(ref rim) => rim.slopes(places),
        }
    }

    /// Its speed.
    pub fn rate(&self, s: &State) -> f64 {
        let slopes = self.slopes(&s.places);
        slopes.iter().map(|g| g.times(&s.speeds[g.body])).sum()
    }

    /// Its acceleration when neither body has one: what the speeds alone do.
    pub fn drift(&self, s: &State) -> f64 {
        match *self {
            Measure::Along { from, to, axis } => {
                let (a, b) = (&s.places[from.body], &s.places[to.body]);
                let (sa, sb) = (&s.speeds[from.body], &s.speeds[to.body]);
                let e = a.direction(axis);
                let (ra, rb) = (a.direction(from.point), b.direction(to.point));
                let apart = b.at + rb - a.at - ra;
                let parting = sb.at(rb) - sa.at(ra);
                let w = sa.turning;
                let pull = |w: DVec3, r: DVec3| w.cross(w.cross(r));
                e.dot(pull(sb.turning, rb) - pull(w, ra))
                    + 2.0 * w.cross(e).dot(parting)
                    + pull(w, e).dot(apart)
            }
            Measure::Square { bodies, directions } => {
                let u = s.places[bodies[0]].direction(directions[0]);
                let v = s.places[bodies[1]].direction(directions[1]);
                let [wa, wb] = bodies.map(|i| s.speeds[i].turning);
                wa.cross(wa.cross(u)).dot(v)
                    + u.dot(wb.cross(wb.cross(v)))
                    + 2.0 * wa.cross(u).dot(wb.cross(v))
            }
            Measure::Turn { bodies, axis, .. } => {
                let k = s.places[bodies[0]].direction(axis);
                let [wa, wb] = bodies.map(|i| s.speeds[i].turning);
                wa.cross(k).dot(wb - wa)
            }
            Measure::Rim(ref rim) => rim.drift(s),
        }
    }
}

/// Whose equation it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Owner {
    Joint(usize),
    Coupling(usize),
    Cam(usize),
    Drive(usize),
    /// Of a value asked for at the start only.
    Start,
}

/// A sum of measures that is 0, or follows a value over time.
#[derive(Clone, Debug)]
pub(crate) struct Equation {
    pub owner: Owner,
    pub terms: Vec<(f64, Measure)>,
}

impl Equation {
    pub fn value(&self, s: &State) -> f64 {
        self.terms.iter().map(|(k, m)| k * m.value(s)).sum()
    }

    pub fn drift(&self, s: &State) -> f64 {
        self.terms.iter().map(|(k, m)| k * m.drift(s)).sum()
    }

    /// Is it a length, and not an angle or a cosine?
    pub fn is_length(&self) -> bool {
        matches!(
            self.terms.first(),
            Some((_, Measure::Along { .. } | Measure::Rim(_)))
        )
    }

    /// One slope for each body.
    pub fn slopes(&self, places: &[Place]) -> Vec<Slope> {
        let mut out: Vec<Slope> = Vec::with_capacity(4);
        for (k, m) in &self.terms {
            for g in m.slopes(places) {
                match out.iter_mut().find(|o| o.body == g.body) {
                    Some(o) => {
                        o.along += *k * g.along;
                        o.turning += *k * g.turning;
                    }
                    None => out.push(Slope {
                        body: g.body,
                        along: *k * g.along,
                        turning: *k * g.turning,
                    }),
                }
            }
        }
        out
    }
}
