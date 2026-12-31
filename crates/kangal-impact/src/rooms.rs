// SPDX-License-Identifier: AGPL-3.0-or-later
//! Closed rooms full of a gas or a liquid that are pressed together or blown
//! up in a blow: tanks, bags, air springs. One pressure on all faces, from the
//! volume they enclose now. Design: `docs/design/closed-rooms.md`, "In a
//! blow".

use crate::bodies::{Bodies, State};
use crate::skin::of_side;
use crate::vec3::{add_to, dot, doubled, scale, sub, V3};
use crate::{ImpactError, RoomMost, Study};
use kangal_fe::nonlinear::RoomState;
use kangal_fe::rooms::{Closed, Filling, Gas, Hole, Origin, Sides};
use std::collections::BTreeMap;

/// A room that faces of the bodies go round. It is full at the start.
#[derive(Clone, Debug, PartialEq)]
pub struct Room {
    pub name: String,
    pub sides: Vec<Sides>,
    pub filling: Filling,
    /// What the pressure is above that outside, at the volume of the start.
    pub over: f64,
    /// The absolute pressure outside.
    pub outside: f64,
    /// The number of a curve over time `over` is multiplied by, as when more
    /// gas is let in; `None`: all of it from the start.
    pub curve: Option<usize>,
    /// The gas leaves through it. Not with a curve.
    pub hole: Option<Hole>,
    /// Planes of symmetry square to the axes cut it.
    pub cut: bool,
}

struct One {
    /// Body and element of each side, and its facets by the numbers in `nodes`.
    sides: Vec<(usize, usize, Vec<[usize; 3]>)>,
    nodes: Vec<usize>,
    origin: V3,
    /// The volume at the start.
    full: f64,
    gas: Option<Gas>,
    /// The change of the volume with the places of `nodes`, and their force.
    grows: Vec<V3>,
    force: Vec<V3>,
    now: RoomState,
    firm: f64,
    most: RoomMost,
}

pub(crate) struct Rooms(Vec<One>);

/// A room was pressed to nothing, or emptied faster than can be followed.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Gone;

impl Room {
    fn check(&self, study: &Study) -> Result<(), &'static str> {
        self.filling.check()?;
        let sound = |p: f64| p >= 0.0 && p.is_finite();
        if !(sound(self.outside) && self.over.is_finite()) {
            return Err("the pressure in it or outside is not usable");
        }
        let factors: Vec<f64> = match self.curve {
            None => vec![1.0],
            Some(c) => {
                let curve = study.curves.get(c).ok_or("its curve is not there")?;
                curve.points().iter().map(|p| p[1]).collect()
            }
        };
        let least = factors
            .iter()
            .map(|f| self.outside + f * self.over)
            .fold(f64::INFINITY, f64::min);
        if self.filling.is_gaseous() && !sound(least) {
            return Err("the pressure in it falls below that of nothing at all");
        }
        if matches!(self.filling, Filling::Both { .. }) && least <= 0.0 {
            return Err("gas above a liquid needs a pressure above zero");
        }
        let Some(hole) = &self.hole else {
            return Ok(());
        };
        hole.check()?;
        if self.curve.is_some() {
            return Err("a room with a hole is full from the start: take its table away");
        }
        match self.filling {
            Filling::Gas { .. } => Ok(()),
            _ => Err("only a gas is followed through a hole, not a liquid"),
        }
    }
}

impl One {
    fn new(room: &Room, study: &Study, bodies: &Bodies, state: &State) -> Result<One, String> {
        room.check(study).map_err(str::to_string)?;
        let meshes: Vec<_> = study.bodies.iter().map(|b| &b.mesh).collect();
        let origin = Origin::of(&meshes, &room.sides, room.cut).map_err(|e| e.to_string())?;
        let mut known: BTreeMap<u32, usize> = BTreeMap::new();
        let mut nodes = Vec::new();
        let mut sides = Vec::new();
        for (body, own) in &room.sides {
            let solid = &bodies.solids[*body];
            for &(e, side) in own {
                let facets = of_side(solid, e as usize, side as usize).into_iter();
                let facets = facets.map(|f| {
                    f.map(|n| {
                        *known.entry(n).or_insert_with(|| {
                            nodes.push(n as usize);
                            nodes.len() - 1
                        })
                    })
                });
                sides.push((*body, e as usize, facets.collect()));
            }
        }
        let count = nodes.len();
        let mut out = One {
            sides,
            nodes,
            origin: origin.at,
            full: 0.0,
            gas: None,
            grows: vec![[0.0; 3]; count],
            force: vec![[0.0; 3]; count],
            now: RoomState::default(),
            firm: 0.0,
            most: RoomMost::default(),
        };
        out.full = out.measure(bodies, state);
        if out.full.is_nan() || out.full <= 0.0 {
            return Err("nothing is left of it at the start".into());
        }
        let pressure = room.outside + room.over;
        if let (Filling::Gas { ratio }, Some(hole)) = (room.filling, room.hole) {
            if pressure <= 0.0 {
                return Err("nothing is in it that could leave through its hole".into());
            }
            out.gas = Some(Gas::new(ratio, hole, pressure, out.full));
        }
        out.answer(room, study, (0.0, 0.0), out.full)
            .map_err(|_| "its pressure at the start has no value".to_string())?;
        out.most = RoomMost {
            highest: [out.now.pressure, 0.0],
            lowest: [out.now.pressure, 0.0],
            ..RoomMost::default()
        };
        Ok(out)
    }

    /// Its volume now; `grows` is brought up to date.
    fn measure(&mut self, bodies: &Bodies, state: &State) -> f64 {
        let place = |n: usize| sub(bodies.at(state, n), self.origin);
        let places: Vec<V3> = self.nodes.iter().map(|n| place(*n)).collect();
        self.grows.fill([0.0; 3]);
        for f in self.sides.iter().flat_map(|s| &s.2) {
            // Outward of the body is into the room.
            let area = doubled(f.map(|n| places[n]));
            for &n in f {
                add_to(&mut self.grows[n], area, -1.0 / 6.0);
            }
        }
        let each = self.grows.iter().zip(&places);
        each.map(|(a, x)| dot(*a, *x)).sum::<f64>() / 3.0
    }

    /// The pressure at `volume`, after a step.
    fn answer(
        &mut self,
        room: &Room,
        study: &Study,
        (time, step): (f64, f64),
        volume: f64,
    ) -> Result<(), Gone> {
        let (pressure, firm) = match &mut self.gas {
            _ if self.most.torn.is_some() => (room.outside, 0.0),
            Some(gas) => {
                if !gas.go_on(volume, step, room.outside) {
                    return Err(Gone);
                }
                self.most.lost = gas.lost();
                (gas.pressure(), gas.firm())
            }
            None => {
                let part = room.curve.map_or(1.0, |c| study.curves[c].at(time));
                let closed = Closed {
                    pressure: room.outside + part * room.over,
                    volume: self.full,
                };
                let own = room.filling.at(closed, volume).ok_or(Gone)?;
                (own.pressure, own.firm)
            }
        };
        self.now = RoomState { pressure, volume };
        self.firm = firm;
        if pressure > self.most.highest[0] {
            self.most.highest = [pressure, time];
        }
        if pressure < self.most.lowest[0] {
            self.most.lowest = [pressure, time];
        }
        Ok(())
    }
}

impl Rooms {
    pub fn new(study: &Study, bodies: &Bodies, state: &State) -> Result<Rooms, ImpactError> {
        let one = |room: &Room| {
            One::new(room, study, bodies, state).map_err(|why| ImpactError::Room {
                room: room.name.clone(),
                why,
            })
        };
        let all = study.rooms.iter().map(one).collect::<Result<_, _>>()?;
        Ok(Rooms(all))
    }

    /// Adds their push to `force` and gives the work they did over the step
    /// that led here, as [`crate::loads::Loads::push`].
    pub fn push(
        &mut self,
        study: &Study,
        bodies: &Bodies,
        state: &State,
        when: (f64, f64),
        force: &mut [V3],
    ) -> Result<f64, Gone> {
        let mut work = 0.0;
        for (room, own) in study.rooms.iter().zip(&mut self.0) {
            let whole = |s: &(usize, usize, Vec<[usize; 3]>)| state.cells[s.0][s.1].whole;
            if own.most.torn.is_none() && !own.sides.iter().all(whole) {
                own.most.torn = Some(when.0);
            }
            let volume = own.measure(bodies, state);
            own.answer(room, study, when, volume)?;
            let over = own.now.pressure - room.outside;
            for ((n, grows), was) in own.nodes.iter().zip(&own.grows).zip(&mut own.force) {
                let now = scale(*grows, over);
                let v = state.v[*n];
                work += 0.5 * when.1 * (dot(now, v) + dot(*was, v));
                add_to(&mut force[*n], now, 1.0);
                *was = now;
            }
        }
        Ok(work)
    }

    /// The step that is stable with the rooms, which are springs from every
    /// node of their skin to every other, where it is `whole` without them.
    /// `safety` is in it.
    pub fn longest(&self, bodies: &Bodies, whole: f64, safety: f64) -> f64 {
        let firm = |own: &One| {
            let each = own.nodes.iter().zip(&own.grows);
            let each = each.map(|(n, a)| dot(*a, *a) / bodies.mass[*n]);
            own.firm.max(0.0) * each.sum::<f64>()
        };
        let all: f64 = self.0.iter().map(firm).sum();
        if all > 0.0 {
            1.0 / (1.0 / (whole * whole) + all / (4.0 * safety * safety)).sqrt()
        } else {
            whole
        }
    }

    pub fn now(&self) -> Vec<RoomState> {
        self.0.iter().map(|r| r.now).collect()
    }

    pub fn most(&self) -> Vec<RoomMost> {
        self.0.iter().map(|r| r.most).collect()
    }
}

#[cfg(test)]
#[path = "rooms_tests.rs"]
mod tests;
