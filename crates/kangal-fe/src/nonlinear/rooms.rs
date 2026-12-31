// SPDX-License-Identifier: AGPL-3.0-or-later
//! Closed rooms full of a gas or a liquid: every face of a room feels one
//! pressure, which follows from the volume all of them enclose. So each node
//! of the skin is tied to every other one; that part of the stiffness is
//! `firm a aT` with `a` the change of the volume with the places, and it is
//! solved beside the equations and never written into them. Design:
//! `docs/design/closed-rooms.md`.

use super::element::Ask;
use super::follower;
use super::forces::{Distorted, Factors, Sum};
use super::matrix::Equations;
use super::motion::Table;
use super::newton::dot;
use super::reuse::Half;
use super::setup::{freedoms, Follower, Ready};
use super::solid::Solid;
use super::{NonlinearError, Study};
use crate::rooms::{Answer, Closed, Filling, Origin, Sides};
use kangal_field::Mesh;
use kangal_linsolve::{Cholesky, Csr, Operator, SolveError};

/// A room that faces of the bodies go round.
#[derive(Clone, Debug, PartialEq)]
pub struct Room {
    pub name: String,
    pub sides: Vec<Sides>,
    /// The load set whose factor fills it. At 0 it stands under the pressure
    /// outside, and what is in it is closed in all the same.
    pub set: usize,
    pub filling: Filling,
    /// What the pressure is above that outside when the room is full.
    pub over: f64,
    /// The absolute pressure outside.
    pub outside: f64,
    /// It is full at the volume it has when the filling ends, and stands under
    /// the pressure asked for until then; else at the volume as drawn.
    pub in_place: bool,
    /// Planes of symmetry square to the axes cut it.
    pub cut: bool,
}

/// A room at the end of a step.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RoomState {
    /// Absolute.
    pub pressure: f64,
    /// Of the part that is there.
    pub volume: f64,
}

/// What a room remembers from step to step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Kept {
    /// The volume it is closed at.
    pub full: f64,
    /// Its pressure is asked for in this step.
    pub filling: bool,
}

/// A room made ready.
pub(super) struct Skin {
    followers: Vec<Follower>,
    origin: Origin,
    /// Its volume as drawn, round faces round.
    drawn: f64,
}

impl Skin {
    /// The change of the volume with every freedom at the displacements `u`,
    /// and the volume.
    fn measure(&self, solids: &[Solid], u: &[f64]) -> (Vec<f64>, f64) {
        let mut grows = vec![0.0; u.len()];
        let mut volume = 0.0;
        for f in &self.followers {
            let solid = &solids[f.solid];
            let nodes = solid.element(f.element);
            let push = follower::push(solid, f, 1.0, u, false).force;
            // It is of the third order in the places, so they lead back to it.
            for (i, (at, v)) in freedoms(solid.first, nodes).iter().zip(&push).enumerate() {
                let (at, k) = (*at as usize, i % 3);
                let place = solid.mesh.nodes[nodes[i / 3] as usize][k] + u[at];
                volume += v * (place - self.origin.at[k]) / 3.0;
                grows[at] += v;
            }
        }
        (grows, volume)
    }
}

/// A room at the places being tried.
#[derive(Clone, Debug)]
pub(super) struct Now {
    /// The change of its volume with every freedom.
    pub grows: Vec<f64>,
    pub state: RoomState,
    /// See [`Answer::firm`]; 0 while it is filled.
    pub firm: f64,
}

impl Room {
    fn check(&self, study: &Study) -> Result<(), &'static str> {
        self.filling.check()?;
        if self.set >= study.loads.len() {
            return Err("a room is filled by a load set that is not there");
        }
        if !(self.outside >= 0.0 && self.outside.is_finite() && self.over.is_finite()) {
            return Err("the pressure in a room or outside it is not usable");
        }
        let factors = study.stages.iter().map(|s| s.loads[self.set]);
        let lowest = factors.fold(self.outside, |m, f| m.min(self.outside + f * self.over));
        if self.filling.is_gaseous() && lowest < 0.0 {
            return Err("the pressure in a room falls below that of nothing at all");
        }
        if matches!(self.filling, Filling::Both { .. }) && lowest <= 0.0 {
            return Err("gas above a liquid needs a pressure above zero, before it is filled too");
        }
        Ok(())
    }
}

/// Refuses rooms where they have no part yet.
pub(super) fn check(study: &Study) -> Result<(), NonlinearError> {
    if study.rooms.is_empty() {
        return Ok(());
    }
    if !study.large {
        return Err(NonlinearError::NotYet(
            "a closed room with small displacements: its pressure follows the faces, so switch \
             large displacements on",
        ));
    }
    if !study.there.is_empty() {
        return Err(NonlinearError::NotYet(
            "a closed room in a study in which things come and go",
        ));
    }
    if study.stages.iter().any(|s| s.follow.is_some()) {
        return Err(NonlinearError::NotYet(
            "a closed room on a way beyond the largest load",
        ));
    }
    Ok(())
}

/// The same for a motion over time, in which the load sets go by `tables`.
pub(super) fn check_over_time(study: &Study, tables: &[Table]) -> Result<(), NonlinearError> {
    check(study)?;
    for room in &study.rooms {
        let factors = tables.get(room.set).into_iter().flatten().map(|p| p[1]);
        let lowest = factors.fold(room.outside, |m, f| m.min(room.outside + f * room.over));
        let none = match room.filling {
            Filling::Gas { .. } => lowest < 0.0,
            Filling::Both { .. } => lowest <= 0.0,
            Filling::Liquid { .. } => false,
        };
        if none {
            return Err(NonlinearError::Room {
                room: room.name.clone(),
                why: "its table over the time takes the pressure below that of nothing at all"
                    .into(),
            });
        }
    }
    Ok(())
}

/// The rooms of `study`; its stages and load sets are checked already.
pub(super) fn ready(
    study: &Study,
    meshes: &[Mesh],
    solids: &[Solid],
    freedoms: usize,
) -> Result<Vec<Skin>, NonlinearError> {
    let meshes: Vec<&Mesh> = meshes.iter().collect();
    let one = |room: &Room| {
        let refuse = |why: String| NonlinearError::Room {
            room: room.name.clone(),
            why,
        };
        room.check(study).map_err(|why| refuse(why.to_string()))?;
        let origin = Origin::of(&meshes, &room.sides, room.cut);
        let origin = origin.map_err(|e| refuse(e.to_string()))?;
        let of = |(solid, sides): &Sides| {
            let solid = *solid;
            let each = sides.iter().map(move |&(element, face)| Follower {
                solid,
                element: element as usize,
                face: face as usize,
                pressure: 1.0,
            });
            each.collect::<Vec<_>>()
        };
        let followers: Vec<Follower> = room.sides.iter().flat_map(of).collect();
        let there = |f: &Follower| f.element < solids[f.solid].elements();
        if !followers.iter().all(there) {
            return Err(refuse("one of its faces is not there".into()));
        }
        let mut out = Skin {
            followers,
            origin,
            drawn: 0.0,
        };
        out.drawn = out.measure(solids, &vec![0.0; freedoms]).1;
        Ok(out)
    };
    study.rooms.iter().map(one).collect()
}

impl Ready<'_> {
    /// Before anything happened.
    pub(super) fn drawn_rooms(&self) -> Vec<Kept> {
        let kept = |s: &Skin| Kept {
            full: s.drawn,
            filling: false,
        };
        self.rooms.iter().map(kept).collect()
    }

    /// What the history says of the rooms before anything happened.
    pub(super) fn rooms_at_rest(&self) -> Vec<RoomState> {
        let rooms = self.study.rooms.iter().zip(&self.rooms);
        rooms
            .map(|(room, skin)| RoomState {
                pressure: room.outside,
                volume: skin.drawn,
            })
            .collect()
    }

    /// A step from one set of factors to another begins: which rooms are
    /// filled in it?
    pub(super) fn begin_filling(&self, from: &Factors, to: &Factors, kept: &mut [Kept]) {
        for (room, kept) in self.study.rooms.iter().zip(kept) {
            kept.filling = room.in_place && from.loads[room.set] != to.loads[room.set];
        }
    }

    /// Adds the push of the rooms on the bodies.
    pub(super) fn add_rooms(
        &self,
        sum: &mut Sum,
        u: &[f64],
        factors: &Factors,
        kept: &[Kept],
        ask: Ask,
    ) -> Result<(), Distorted> {
        let rooms = self.study.rooms.iter().zip(&self.rooms).zip(kept);
        for ((room, skin), kept) in rooms {
            let (grows, volume) = skin.measure(&self.solids, u);
            let wanted = room.outside + factors.loads[room.set] * room.over;
            let answer = match kept.filling && volume > 0.0 {
                true => Some(Answer {
                    pressure: wanted,
                    firm: 0.0,
                }),
                false => {
                    let closed = Closed {
                        pressure: wanted,
                        volume: kept.full,
                    };
                    room.filling.at(closed, volume)
                }
            };
            // Pressed to nothing: a shorter step may do.
            let answer = answer.ok_or(Distorted {
                body: skin.followers[0].solid,
                element: skin.followers[0].element,
                fault: None,
            })?;
            let over = answer.pressure - room.outside;
            for (o, a) in sum.out.outer.iter_mut().zip(&grows) {
                *o += over * a;
            }
            if ask.stiffness && ask.stressed && over != 0.0 {
                for f in &skin.followers {
                    let solid = &self.solids[f.solid];
                    let own = follower::push(solid, f, over, u, true);
                    let at = freedoms(solid.first, solid.element(f.element));
                    sum.add_matrix(&at, &own.stiffness);
                }
            }
            if let Some(along) = sum.along {
                let part = answer.firm * dot(&grows, along);
                for (d, a) in sum.out.drag.iter_mut().zip(&grows) {
                    *d += part * a;
                }
            }
            sum.out.rooms.push(Now {
                grows,
                state: RoomState {
                    pressure: answer.pressure,
                    volume,
                },
                firm: answer.firm,
            });
        }
        Ok(())
    }
}

/// The step is in balance: a room that was filled is closed at this volume.
pub(super) fn shut(rooms: &[Now], kept: &mut [Kept]) {
    for (now, kept) in rooms.iter().zip(kept).filter(|r| r.1.filling) {
        *kept = Kept {
            full: now.state.volume,
            filling: false,
        };
    }
}

/// The equations with the part of the rooms beside them.
pub(super) struct Joined {
    factor: Cholesky,
    rows: Vec<Row>,
    /// `1 + firm aT K^-1 a`, all rooms with all.
    small: Vec<Vec<f64>>,
    /// The factor is not of the equations themselves, only near them: they are
    /// here, and are solved in rounds.
    of: Option<Csr>,
}

/// A room on the unknowns.
struct Row {
    grows: Vec<f64>,
    firm: f64,
    /// The unknowns under the push `grows`.
    moved: Vec<f64>,
}

/// Rounds until a solution is as good as this, of its own size, or no more
/// than so many.
const EXACT: f64 = 1e-10;
const MOST_ROUNDS: usize = 400;

impl Joined {
    /// `k` has all but what the rooms add.
    pub fn new(
        equations: &Equations,
        k: &Csr,
        rooms: &[Now],
        stopped: &dyn Fn() -> bool,
    ) -> Result<Joined, SolveError> {
        let factor = equations.factor(k, stopped)?;
        let mut rows = Vec::with_capacity(rooms.len());
        for room in rooms.iter().filter(|r| r.firm > 0.0) {
            let grows = equations.gather(&room.grows);
            let moved = factor.solve(&grows)?;
            rows.push(Row {
                grows,
                firm: room.firm,
                moved,
            });
        }
        let one = |i: usize, j: usize| {
            let own = rows[i].firm * dot(&rows[i].grows, &rows[j].moved);
            own + f64::from(i == j)
        };
        let count = rows.len();
        let small = (0..count).map(|i| (0..count).map(|j| one(i, j)).collect());
        let small = small.collect();
        Ok(Joined {
            factor,
            rows,
            small,
            of: None,
        })
    }

    /// The factor alone, of a study without rooms.
    pub fn alone(self) -> Cholesky {
        self.factor
    }

    /// Is a room solved beside the equations?
    pub fn has_rooms(&self) -> bool {
        !self.rows.is_empty()
    }

    /// Stands for the equations `k` with the same rooms, which have no factor
    /// of their own because only the rooms keep them firm, as those of a rubber
    /// ball blown up beyond its highest pressure. `false`: the rooms do not do
    /// it either.
    pub fn stand_for(&mut self, k: Csr) -> Result<bool, SolveError> {
        self.of = Some(k);
        // Some push that has a part of every motion.
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        let push: Vec<f64> = (0..self.rows.first().map_or(0, |r| r.grows.len()))
            .map(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                (seed >> 11) as f64 / (1u64 << 53) as f64 - 0.5
            })
            .collect();
        match self.solve(&push) {
            Ok(_) => Ok(true),
            Err(SolveError::NotPositiveDefinite) => {
                self.of = None;
                Ok(false)
            }
            Err(e) => Err(e),
        }
    }

    pub fn solve(&self, push: &[f64]) -> Result<Vec<f64>, SolveError> {
        match &self.of {
            Some(k) => self.in_rounds(k, push),
            None => self.directly(push),
        }
    }

    fn directly(&self, push: &[f64]) -> Result<Vec<f64>, SolveError> {
        let mut out = self.factor.solve(push)?;
        if self.rows.is_empty() {
            return Ok(out);
        }
        let right = self.rows.iter().map(|r| r.firm * dot(&r.grows, &out));
        let parts = eliminate(self.small.clone(), right.collect());
        let parts = parts.ok_or(SolveError::NotPositiveDefinite)?;
        for (row, part) in self.rows.iter().zip(parts) {
            for (o, m) in out.iter_mut().zip(&row.moved) {
                *o -= part * m;
            }
        }
        Ok(out)
    }

    /// What the equations `k` with the rooms make of the motion `x`.
    fn times(&self, k: &Csr, x: &[f64]) -> Vec<f64> {
        let mut out = vec![0.0; x.len()];
        Half(k).apply(x, &mut out);
        for row in &self.rows {
            let part = row.firm * dot(&row.grows, x);
            for (o, a) in out.iter_mut().zip(&row.grows) {
                *o += part * a;
            }
        }
        out
    }

    /// Conjugate gradients, led by the factor that is near. A motion that
    /// needs no force, or a negative one, means that it is not firm.
    fn in_rounds(&self, k: &Csr, push: &[f64]) -> Result<Vec<f64>, SolveError> {
        let mut out = vec![0.0; push.len()];
        let mut left = push.to_vec();
        let mut led = self.directly(&left)?;
        let mut way = led.clone();
        let mut size = dot(&left, &led);
        let aim = EXACT * EXACT * size;
        for _ in 0..MOST_ROUNDS {
            if size <= aim {
                return Ok(out);
            }
            let force = self.times(k, &way);
            let work = dot(&way, &force);
            if work.is_nan() || work <= 0.0 {
                return Err(SolveError::NotPositiveDefinite);
            }
            let part = size / work;
            out.iter_mut().zip(&way).for_each(|(o, w)| *o += part * w);
            left.iter_mut()
                .zip(&force)
                .for_each(|(l, f)| *l -= part * f);
            led = self.directly(&left)?;
            let next = dot(&left, &led);
            for (w, l) in way.iter_mut().zip(&led) {
                *w = l + next / size * *w;
            }
            size = next;
        }
        // Close enough to go on with: the rest is taken in the next correction.
        Ok(out)
    }
}

/// `x` of `m x = right`, with the largest number of each column in turn.
fn eliminate(mut m: Vec<Vec<f64>>, mut right: Vec<f64>) -> Option<Vec<f64>> {
    let count = right.len();
    for c in 0..count {
        let best = (c..count).max_by(|a, b| m[*a][c].abs().total_cmp(&m[*b][c].abs()))?;
        m.swap(c, best);
        right.swap(c, best);
        let lead = m[c].clone();
        if lead[c] == 0.0 || !lead[c].is_finite() {
            return None;
        }
        let first = right[c];
        for (row, own) in m.iter_mut().zip(&mut right).skip(c + 1) {
            let part = row[c] / lead[c];
            row.iter_mut().zip(&lead).for_each(|(v, l)| *v -= part * l);
            *own -= part * first;
        }
    }
    for c in (0..count).rev() {
        let known: f64 = (c + 1..count).map(|j| m[c][j] * right[j]).sum();
        right[c] = (right[c] - known) / m[c][c];
    }
    Some(right)
}

#[cfg(test)]
#[path = "rooms_tests.rs"]
mod tests;
