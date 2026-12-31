// SPDX-License-Identifier: AGPL-3.0-or-later
//! The openings of a case with the planes that close them.

use super::density_of;
use crate::flow::case::{End, FlowCase, FluidPlace, Passes};
use crate::flow::compute::SEGMENTS;
use crate::flow::passage::{area, passage};
use crate::flow::{fluid_body, RoomError};
use glam::DVec3;
use kangal_flow::Opening;
use kangal_geom::brep::FaceId;

/// Temperature without anything that says one, °C.
const ROOM: f64 = 20.0;

/// An opening of an end.
pub(in crate::flow) struct Shut {
    /// Named by its place in the list.
    pub plane: Opening,
    /// The number of its end in the case, and the face it was found at.
    pub end: usize,
    pub face: FaceId,
    /// Of what passes it: 0 for the fluid of the case.
    pub fluid: usize,
    /// m².
    pub area: f64,
    /// Four times the area over the length of the rim, m: the bore of a round one.
    pub across: f64,
}

impl Shut {
    /// The middle of its outer rim, m.
    pub fn middle(&self) -> DVec3 {
        let long = |r: &&Vec<DVec3>| {
            let ends = r.iter().zip(r.iter().cycle().skip(1));
            ends.map(|(a, b)| a.distance(*b)).sum::<f64>()
        };
        let outer = (self.plane.rim.iter()).max_by(|a, b| long(a).total_cmp(&long(b)));
        let Some(rim) = outer else {
            return self.plane.through;
        };
        // By the length of the sides: the corners need not stand evenly.
        let sides = rim.iter().zip(rim.iter().cycle().skip(1));
        let (sum, whole) = sides.fold((DVec3::ZERO, 0.0), |(s, l), (a, b)| {
            let own = a.distance(*b);
            (s + (*a + *b) * (0.5 * own), l + own)
        });
        if whole > 0.0 {
            sum / whole
        } else {
            self.plane.through
        }
    }

    /// Takes the area and the bore from the rim.
    fn measure(&mut self) {
        let rim = (self.plane.rim.iter())
            .flat_map(|r| (0..r.len()).map(|i| r[i].distance(r[(i + 1) % r.len()])));
        let around: f64 = rim.sum();
        self.area = area(&self.plane);
        self.across = 4.0 * self.area / around;
    }
}

/// All openings of a case.
pub(in crate::flow) struct Closed {
    pub openings: Vec<Shut>,
}

impl Closed {
    pub fn of(case: &FlowCase) -> Result<Closed, RoomError> {
        let mut out = Closed {
            openings: Vec::new(),
        };
        if matches!(case.place, FluidPlace::Around(_)) {
            return Ok(out);
        }
        for (end, e) in case.ends.iter().enumerate() {
            for f in &e.faces {
                let solid = *case
                    .bodies
                    .get(f.body)
                    .ok_or(RoomError::NoOpening(f.face))?;
                let id = out.openings.len() as u32;
                let mut plane = match case.place {
                    FluidPlace::Body => {
                        let (_, mut own) = fluid_body(solid, &[f.face], SEGMENTS)?;
                        own.pop().ok_or(RoomError::NoOpening(f.face))?
                    }
                    _ => passage(solid, f.face, id, SEGMENTS)?,
                };
                plane.id = id;
                if out.openings.iter().any(|o| same(&o.plane, &plane)) {
                    // The flange and the wall of one passage both picked.
                    continue;
                }
                let mut own = Shut {
                    end,
                    face: f.face,
                    fluid: 0,
                    area: 0.0,
                    across: 0.0,
                    plane,
                };
                own.measure();
                out.openings.push(own);
            }
        }
        Ok(out)
    }

    /// Takes holes out of their openings: the number of the opening and the place of the hole
    /// in its rim. Gives their middles, m.
    pub fn leave_out(&mut self, holes: &[(u32, usize)]) -> Vec<DVec3> {
        let mut out = Vec::new();
        for o in &mut self.openings {
            let mut number = 0;
            o.plane.rim.retain(|r| {
                let goes = holes.contains(&(o.plane.id, number));
                number += 1;
                if goes {
                    out.push(r.iter().sum::<DVec3>() / r.len() as f64);
                }
                !goes
            });
            if o.plane.rim.len() == number {
                continue;
            }
            // Where the opening is counted from has to lie in it.
            if let Some(first) = o.plane.rim.first() {
                o.plane.through = first.iter().sum::<DVec3>() / first.len() as f64;
            }
            o.measure();
        }
        out
    }

    pub fn faces(&self) -> Vec<FaceId> {
        self.openings.iter().map(|o| o.face).collect()
    }

    /// The smallest bore, m; without openings there is none.
    pub fn narrowest(&self) -> f64 {
        (self.openings.iter().map(|o| o.across)).fold(f64::INFINITY, f64::min)
    }

    /// The openings of end `end` and their area together.
    pub fn of_end(&self, end: usize) -> (Vec<&Shut>, f64) {
        let own: Vec<&Shut> = self.openings.iter().filter(|o| o.end == end).collect();
        let whole = own.iter().map(|o| o.area).sum();
        (own, whole)
    }

    /// The largest speed times bore over the viscosity at an opening. Where only pressures
    /// are known, of the speed their difference could give at most.
    pub fn reynolds(&self, case: &FlowCase) -> f64 {
        // A fluid that thins counts as the plain one with the same loss in a round bore.
        let over = |o: &Shut, flow: f64| {
            let own = case.fluid_of(o.fluid);
            let rate = 8.0 * flow / (o.across * o.across);
            flow * own.fluid.density / own.as_plain(rate)
        };
        let known = |o: &Shut| match case.ends[o.end].passes {
            Passes::Speed(v) => v.abs() * o.across,
            Passes::Volume(q) => q.abs() / self.of_end(o.end).1 * o.across,
            Passes::Mass(m) => {
                let volume = m.abs() / density_of(case, o);
                volume / self.of_end(o.end).1 * o.across
            }
            Passes::Open(_) => 0.0,
        };
        let known = |o: &Shut| over(o, known(o));
        let largest = self.openings.iter().map(known).fold(0.0, f64::max);
        if largest > 0.0 || self.openings.is_empty() {
            return largest;
        }
        let pressures = case.ends.iter().filter_map(|e| match e.passes {
            Passes::Open(p) => Some(p),
            _ => None,
        });
        let (low, high) =
            pressures.fold((f64::MAX, f64::MIN), |(l, h), p: f64| (l.min(p), h.max(p)));
        let speed = (2.0 * (high - low).max(0.0) / case.fluid.density).sqrt();
        let narrowest = |a: &&Shut, b: &&Shut| a.across.total_cmp(&b.across);
        (self.openings.iter().min_by(narrowest)).map_or(0.0, |o| over(o, speed * o.across))
    }

    /// The temperature the fluid begins with, °C: of the stream, or of what enters.
    pub fn temperature(&self, case: &FlowCase) -> f64 {
        if let FluidPlace::Around(s) = case.place {
            return s.temperature;
        }
        let enters = |e: &&End| match e.passes {
            Passes::Speed(v) | Passes::Volume(v) | Passes::Mass(v) => v > 0.0,
            Passes::Open(_) => false,
        };
        let first = case.ends.iter().find(enters).or(case.ends.first());
        first.map_or(ROOM, |e| e.temperature)
    }
}

/// The least extent of an opening in its plane, along one of its sides or square to it.
pub(in crate::flow) fn width(o: &Opening) -> f64 {
    let points = || o.rim.iter().flatten();
    let extent = |way: DVec3| {
        let along = || points().map(|p| p.dot(way));
        along().fold(f64::NEG_INFINITY, f64::max) - along().fold(f64::INFINITY, f64::min)
    };
    let sides = (o.rim.iter()).flat_map(|r| r.iter().zip(r.iter().cycle().skip(1)));
    sides
        .filter_map(|(a, b)| (*b - *a).try_normalize())
        .map(|along| extent(along).min(extent(o.outward.cross(along))))
        .fold(f64::INFINITY, f64::min)
}

/// Do two planes close the same hole?
fn same(a: &Opening, b: &Opening) -> bool {
    let size = |o: &Opening| {
        let far = o.rim.iter().flatten().map(|r| r.distance(o.through));
        far.fold(0.0, f64::max)
    };
    let near = 1e-3 * size(a).max(size(b));
    a.rim.len() == b.rim.len() && a.through.distance(b.through) < near && {
        (size(a) - size(b)).abs() < near
    }
}
