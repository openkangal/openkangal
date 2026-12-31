// SPDX-License-Identifier: AGPL-3.0-or-later
//! A model made ready to be bent far, and the forces in a state of it.

use super::bow::{bows, Bow};
use super::carried::{add, Carried, Pushed};
use super::rope::{Hung, Rope};
use super::turn::skew;
use super::wall::{whole, Ready, Walls};
use super::Far;
use crate::beam::Bar;
use crate::element::Element;
use crate::matrices::of_shell;
use crate::model::{Link, Load, Model, Place, ShellError};
use crate::parts::Parts;
use crate::pressed::{halves, pressed};
use crate::rest::forces;
use crate::springs::Spring;
use crate::straight::{Straight, RATE, UNKNOWNS};
use crate::system::Unknowns;
use glam::{DMat3, DQuat, DVec3};
use std::ops::Range;

/// Elements worked out at a time.
const PIECE: usize = 64;
/// A place or a turn is right to this part, after a few sums.
const DIGITS: f64 = 1e-15;

/// Where a model is.
#[derive(Clone, Debug)]
pub(super) struct State {
    pub x: Vec<DVec3>,
    pub turns: Vec<DQuat>,
    /// The rates of twist at both ends of each beam.
    pub rates: Vec<f64>,
    /// The part of the loads that acts.
    pub part: f64,
}

pub(super) struct Made<'a> {
    pub model: &'a Model,
    pub shells: Vec<Element>,
    /// Of each shell the sides that bow.
    pub bows: Vec<Vec<Bow>>,
    pub readies: Vec<Ready>,
    /// Which numbers of what the walls remember belong to each shell.
    pub memory: Vec<Range<usize>>,
    pub straights: Vec<(Straight, &'a Bar)>,
    pub ropes: Vec<Option<Hanging>>,
    /// Loads that keep their direction, on all unknowns.
    pub dead: Vec<f64>,
    pressures: Vec<(usize, f64)>,
    pub free: f64,
    /// Even loads per length on each beam, for the forces inside.
    pub even: Vec<DVec3>,
    /// In which order places that follow others are set.
    follows: Vec<usize>,
}

/// A rope with its load.
#[derive(Clone, Copy, Debug)]
pub(super) struct Hanging {
    pub rope: Rope,
    /// Per length without a pull, at the whole load.
    pub load: DVec3,
    /// The strain it has from heat then.
    pub free: f64,
}

impl Hanging {
    pub fn at(&self, way: DVec3, part: f64) -> Result<Hung, ShellError> {
        let rope = Rope {
            length: self.rope.length * (1.0 + part * self.free),
            ..self.rope
        };
        rope.hang(way, self.load * part)
    }
}

/// Why a state has no answer.
#[derive(Clone, Debug)]
pub(super) enum Fault {
    Folded(usize),
    Material(String),
    Model(ShellError),
}

/// What acts on all unknowns in a state.
pub(super) struct Look {
    /// What the elements hold against.
    pub inner: Vec<f64>,
    /// The loads.
    pub outer: Vec<f64>,
    /// How `outer - inner` grows with the part of the loads.
    pub lead: Vec<f64>,
    /// What the walls remember.
    pub keeps: Vec<f64>,
    pub energy: f64,
    /// Unknowns and matrix of each element.
    pub matrices: Vec<(Vec<usize>, Vec<f64>)>,
    /// The size of what the elements push with, one by one.
    pub size: f64,
    /// What rounding of the places and turns alone makes of them.
    pub rough: f64,
}

type Own = Result<(Vec<usize>, Pushed, Vec<f64>, f64), Fault>;

/// In which order links have to be met, each after those it hangs on.
fn order(model: &Model) -> Result<Vec<usize>, ShellError> {
    let mut link_of = vec![None; model.points.len()];
    for (n, link) in model.links.iter().enumerate() {
        match link {
            Link::Follow {
                place: Place::Point(p),
                ..
            } => {
                let own = link_of.get_mut(*p as usize);
                *own.ok_or(ShellError::Reference("point"))? = Some(n);
            }
            _ => return Err(ShellError::Reference("link of a model bent far")),
        }
    }
    let mut out = Vec::with_capacity(model.links.len());
    let mut done = vec![false; model.links.len()];
    for n in 0..model.links.len() {
        // Down to one whose points are set; circles were refused before.
        let mut open = vec![n];
        while let Some(&n) = open.last() {
            let Link::Follow { of, .. } = &model.links[n] else {
                return Err(ShellError::Reference("link of a model bent far"));
            };
            let own = of.iter().filter_map(|(p, _)| link_of[*p as usize]);
            let before: Vec<usize> = own.filter(|m| !done[*m]).collect();
            if before.is_empty() || open.len() > model.links.len() {
                if !std::mem::replace(&mut done[n], true) {
                    out.push(n);
                }
                open.pop();
            } else {
                open.extend(before);
            }
        }
    }
    Ok(out)
}

impl<'a> Made<'a> {
    pub fn new(model: &'a Model, loads: &[Load], far: &Far) -> Result<Made<'a>, ShellError> {
        if !model.hinges.is_empty() {
            return Err(ShellError::Reference("hinge of a model bent far"));
        }
        if !model.solids.is_empty() {
            return Err(ShellError::Reference("solid of a model bent far"));
        }
        let mut parts = Parts::new(model)?;
        // The sides of a cloth of triangles stay straight: it does not bend in its
        // plane, which is what sides that bow are for.
        for (leads, shell) in parts.leads.iter_mut().zip(&model.shells) {
            if far.walls.get(shell.layers) == Some(&Walls::Cloth) {
                *leads = [0.0; 3];
            }
        }
        let unknowns = Unknowns::new(model)?;
        let all = 0..model.shells.len();
        let shells: Result<Vec<Element>, ShellError> =
            all.map(|n| model.element(n, &parts)).collect();
        let shells = shells?;
        let bows = (shells.iter().zip(&model.shells).zip(&parts.leads))
            .map(|((element, shell), leads)| {
                let corners = shell.corners().iter();
                let x: Vec<DVec3> = corners.map(|c| model.points[*c as usize]).collect();
                bows(&x, element, *leads)
            })
            .collect();
        let elastic = Walls::Elastic;
        let readies: Vec<Ready> = (model.layers.iter().zip(&parts.stiffness).enumerate())
            .map(|(n, (own, c))| Ready::new(own, c, far.walls.get(n).unwrap_or(&elastic)))
            .collect();
        for (own, layers) in readies.iter().zip(&model.layers) {
            if !own.walls.is_sound() || (own.walls.yields() && layers.layers.len() != 1) {
                return Err(ShellError::Material);
            }
        }
        let mut memory = Vec::with_capacity(shells.len());
        let mut last = 0;
        for (own, shell) in shells.iter().zip(&model.shells) {
            let count = own.stations.len() * readies[shell.layers].keeps();
            memory.push(last..last + count);
            last += count;
        }
        let mut even = vec![DVec3::ZERO; model.beams.len()];
        let (mut free, mut pressures, mut still) = (0.0, Vec::new(), Vec::new());
        let is_rope = |n: usize| far.ropes.get(n).is_some_and(Option::is_some);
        for load in loads {
            match load {
                Load::Pressure { shell, pressure } => {
                    if *shell >= shells.len() {
                        return Err(ShellError::Reference("shell element"));
                    }
                    pressures.push((*shell, *pressure));
                }
                Load::Free(by) => free += by,
                Load::OnBeam { beam, force } => {
                    *even.get_mut(*beam).ok_or(ShellError::Reference("beam"))? += *force;
                    if !is_rope(*beam) {
                        still.push(load.clone());
                    }
                }
                Load::Gravity(g) => {
                    for (even, beam) in even.iter_mut().zip(&model.beams) {
                        let bar = model.bars.get(beam.bar);
                        let bar = bar.ok_or(ShellError::Reference("bar"))?;
                        *even += *g * (bar.density * bar.section.area);
                    }
                    still.push(load.clone());
                }
                load => still.push(load.clone()),
            }
        }
        let mut dead = forces(model, &unknowns, &parts, &still)?;
        let straights: Result<Vec<_>, ShellError> =
            (0..model.beams.len()).map(|n| model.straight(n)).collect();
        let straights = straights?;
        // A rope brings its weight itself.
        for load in &still {
            let Load::Gravity(g) = load else { continue };
            for n in (0..model.beams.len()).filter(|n| is_rope(*n)) {
                let (straight, bar) = &straights[n];
                let own = straight.even_load(bar, *g * (bar.density * bar.section.area));
                for (k, unknown) in unknowns.of_beam(n)?.into_iter().enumerate() {
                    dead[unknown] -= own[k];
                }
            }
        }
        let ropes = (0..model.beams.len()).map(|n| {
            let rope = far.ropes.get(n).copied().flatten()?;
            Some(Hanging {
                rope,
                load: even[n],
                free: free * straights[n].1.free,
            })
        });
        let ropes: Vec<Option<Hanging>> = ropes.collect();
        if !ropes.iter().flatten().all(|h| h.rope.is_usable()) {
            return Err(ShellError::Material);
        }
        Ok(Made {
            follows: order(model)?,
            model,
            shells,
            bows,
            readies,
            memory,
            straights,
            ropes,
            dead,
            pressures,
            free,
            even,
        })
    }

    pub fn start(&self) -> State {
        State {
            x: self.model.points.clone(),
            turns: vec![DQuat::IDENTITY; self.model.points.len()],
            rates: vec![0.0; 2 * self.model.beams.len()],
            part: 0.0,
        }
    }

    /// How many numbers the walls remember.
    pub fn numbers(&self) -> usize {
        self.memory.last().map_or(0, |m| m.end)
    }

    /// Puts the points that follow others where they belong.
    pub fn follow(&self, s: &mut State) {
        for n in &self.follows {
            let Link::Follow {
                place: Place::Point(p),
                of,
            } = &self.model.links[*n]
            else {
                continue;
            };
            let p = *p as usize;
            let mut drawn = DVec3::ZERO;
            let mut now = DVec3::ZERO;
            let mut turn = [0.0; 4];
            let first = of
                .first()
                .map_or(DQuat::IDENTITY, |o| s.turns[o.0 as usize]);
            for (q, share) in of {
                let q = *q as usize;
                drawn += self.model.points[q] * *share;
                now += s.x[q] * *share;
                let own = s.turns[q];
                let sign = if own.dot(first) < 0.0 { -1.0 } else { 1.0 };
                for (t, v) in turn.iter_mut().zip(own.to_array()) {
                    *t += sign * share * v;
                }
            }
            let turn = DQuat::from_array(turn).normalize();
            s.turns[p] = turn;
            s.x[p] = now + turn * (self.model.points[p] - drawn);
        }
    }

    pub fn carried_shell(&self, n: usize, s: &State) -> Option<Carried> {
        let corners = self.model.shells[n].corners();
        let of = |c: &u32| *c as usize;
        let drawn: Vec<DVec3> = corners.iter().map(|c| self.model.points[of(c)]).collect();
        let x: Vec<DVec3> = corners.iter().map(|c| s.x[of(c)]).collect();
        let turns: Vec<DQuat> = corners.iter().map(|c| s.turns[of(c)]).collect();
        Carried::shell(&drawn, &x, &turns)
    }

    pub fn carried_beam(&self, n: usize, s: &State) -> Option<Carried> {
        let ends = self.model.beams[n].ends.map(|p| p as usize);
        let up = self.straights[n].0.axes[2];
        Carried::bar(
            ends.map(|p| self.model.points[p]),
            ends.map(|p| s.x[p]),
            ends.map(|p| s.turns[p]),
            up,
        )
    }

    /// The motion of a beam seen from its frame, with its rates of twist.
    pub fn of_beam(&self, n: usize, own: &Carried, s: &State) -> [f64; UNKNOWNS] {
        let mut out = [0.0; UNKNOWNS];
        out[..RATE].copy_from_slice(&own.own);
        out[RATE..].copy_from_slice(&s.rates[2 * n..2 * n + 2]);
        out
    }

    fn shell(&self, u: &Unknowns, n: usize, s: &State, kept: &[f64], keeps: &mut [f64]) -> Own {
        let shell = &self.model.shells[n];
        let own = self.carried_shell(n, s).ok_or(Fault::Folded(n))?;
        let ready = &self.readies[shell.layers];
        let free = s.part * self.free;
        let all = whole(
            (&self.shells[n], &self.bows[n]),
            ready,
            &own.own,
            free,
            kept,
            keeps,
        )
        .map_err(|e| Fault::Material(e.to_string()))?;
        let warm = match self.free != 0.0 {
            true => {
                let free: Vec<f64> = all.free.iter().map(|f| f * self.free).collect();
                own.out(&free)
            }
            false => Vec::new(),
        };
        let places = of_shell(u, shell.corners()).map_err(Fault::Model)?;
        Ok((
            places,
            own.push(&all.force, all.stiffness),
            warm,
            all.energy,
        ))
    }

    fn beam(&self, u: &Unknowns, n: usize, s: &State) -> Own {
        let places = u.of_beam(n).map_err(Fault::Model)?;
        if let Some(rope) = &self.ropes[n] {
            return rope_between(self, rope, n, s, places);
        }
        let (straight, bar) = &self.straights[n];
        let folded = Fault::Folded(self.model.shells.len() + n);
        let own = self.carried_beam(n, s).ok_or(folded)?;
        let d = self.of_beam(n, &own, s);
        let k = straight.stiffness(bar);
        let mut p: Vec<f64> = (k.chunks_exact(UNKNOWNS))
            .map(|row| row.iter().zip(&d).map(|(k, d)| k * d).sum())
            .collect();
        let energy = 0.5 * p.iter().zip(&d).map(|(p, d)| p * d).sum::<f64>();
        let by = self.free * bar.free * bar.young * bar.section.area;
        let mut warm = Vec::new();
        if by != 0.0 {
            let free: Vec<f64> = straight.stretch.iter().map(|v| v * by).collect();
            p.iter_mut().zip(&free).for_each(|(p, f)| *p -= s.part * f);
            warm = own.out(&free);
        }
        Ok((places, own.push(&p, k), warm, energy))
    }

    /// Everything in the state `s`; `kept` is what the walls remembered at the
    /// start of the step.
    pub fn look(&self, u: &Unknowns, s: &State, kept: &[f64]) -> Result<Look, Fault> {
        let shells = self.model.shells.len();
        let count = shells + self.model.beams.len();
        let mut keeps = kept.to_vec();
        let mut found: Vec<Option<Own>> = (0..count).map(|_| None).collect();
        {
            // Each element with its own part of what is remembered.
            let mut rest = &mut keeps[..];
            let mut jobs = Vec::with_capacity(count);
            for (n, out) in found.iter_mut().enumerate() {
                let own = if n < shells { self.memory[n].len() } else { 0 };
                let (mine, others) = std::mem::take(&mut rest).split_at_mut(own);
                rest = others;
                jobs.push((n, out, mine));
            }
            let mut pieces = Vec::with_capacity(count / PIECE + 1);
            while !jobs.is_empty() {
                let left = jobs.split_off(jobs.len().min(PIECE));
                pieces.push(std::mem::replace(&mut jobs, left));
            }
            kangal_linsolve::in_parallel(pieces, |piece| {
                for (n, out, keeps) in piece {
                    *out = Some(match n < shells {
                        true => self.shell(u, n, s, &kept[self.memory[n].clone()], keeps),
                        false => self.beam(u, n - shells, s),
                    });
                }
            });
        }
        let mut out = Look {
            inner: vec![0.0; u.count()],
            outer: self.dead.iter().map(|f| f * s.part).collect(),
            lead: self.dead.clone(),
            keeps,
            energy: 0.0,
            matrices: Vec::with_capacity(count),
            size: 0.0,
            rough: 0.0,
        };
        let mut square = 0.0;
        for own in found.into_iter().flatten() {
            let (places, pushed, warm, energy) = own?;
            for (p, f) in places.iter().zip(&pushed.force) {
                out.inner[*p] += f;
                square += f * f;
            }
            for (p, f) in places.iter().zip(&warm) {
                out.lead[*p] += f;
            }
            out.energy += energy;
            out.matrices.push((places, pushed.stiffness));
        }
        for spring in &self.model.springs {
            self.spring(spring, u, s, &mut out)?;
        }
        for (shell, pressure) in &self.pressures {
            self.pressure(*shell, *pressure, u, s, &mut out)?;
        }
        out.size = square.sqrt();
        out.rough = self.rough(s, &out.matrices);
        Ok(out)
    }

    /// The forces that come from places and turns told to so many digits. Where
    /// nothing acts yet they are all there is.
    fn rough(&self, s: &State, matrices: &[(Vec<usize>, Vec<f64>)]) -> f64 {
        let way = s.x.iter().map(|x| x.abs().max_element());
        let way = DIGITS * way.fold(1.0, kangal_field::larger);
        let turning = 6 * s.x.len();
        let off = |unknown: usize| match unknown < turning && unknown % 6 < 3 {
            true => way,
            false => DIGITS,
        };
        let mut square = 0.0;
        for (places, matrix) in matrices {
            for row in matrix.chunks_exact(places.len()) {
                let own = row.iter().zip(places).map(|(k, p)| k.abs() * off(*p));
                square += own.sum::<f64>().powi(2);
            }
        }
        square.sqrt()
    }

    fn spring(&self, own: &Spring, u: &Unknowns, s: &State, out: &mut Look) -> Result<(), Fault> {
        let mut moved = DVec3::ZERO;
        let mut arms = Vec::with_capacity(own.of.len());
        for (p, by) in &own.of {
            let p = *p as usize;
            let turned = s.turns[p] * own.arm;
            moved += (s.x[p] - self.model.points[p] + turned - own.arm) * *by;
            arms.push(turned);
        }
        let force = own.stiffness * moved;
        let n = 6 * own.of.len();
        let mut matrix = vec![0.0; n * n];
        let mut places = Vec::with_capacity(n);
        for (i, ((p, by), arm)) in own.of.iter().zip(&arms).enumerate() {
            let first = u.first(Place::Point(*p)).map_err(Fault::Model)?;
            places.extend(first..first + 6);
            let both = [force * *by, arm.cross(force) * *by];
            for (k, f) in both.into_iter().flat_map(|v| v.to_array()).enumerate() {
                out.inner[first + k] += f;
            }
            // How the motion of the place follows that of the point.
            let follows = |arm: DVec3, by: f64| [DMat3::IDENTITY * by, skew(arm) * -by];
            let rows = follows(*arm, *by);
            for (j, ((_, by), arm)) in own.of.iter().zip(&arms).enumerate() {
                for (a, row) in rows.iter().enumerate() {
                    for (b, col) in follows(*arm, *by).iter().enumerate() {
                        let k = row.transpose() * own.stiffness * *col;
                        add(&mut matrix, n, [6 * i + 3 * a, 6 * j + 3 * b], &k);
                    }
                }
            }
            // The arm turns under the force.
            let turns = skew(force) * skew(*arm) * *by;
            let turns = (turns + turns.transpose()) * 0.5;
            add(&mut matrix, n, [6 * i + 3; 2], &turns);
        }
        out.energy += 0.5 * force.dot(moved);
        out.matrices.push((places, matrix));
        Ok(())
    }

    /// A pressure along the normal of the element as it is now.
    fn pressure(
        &self,
        shell: usize,
        pressure: f64,
        u: &Unknowns,
        s: &State,
        out: &mut Look,
    ) -> Result<(), Fault> {
        let corners = self.model.shells[shell].corners();
        let x: Vec<DVec3> = corners.iter().map(|c| s.x[*c as usize]).collect();
        let n = 3 * corners.len();
        let (force, turned) = pressed(&x, pressure);
        let [mut matrix, _] = halves(&turned, n);
        matrix.iter_mut().for_each(|v| *v *= s.part);
        let mut places = Vec::with_capacity(n);
        for (c, f) in corners.iter().zip(force) {
            let first = u.first(Place::Point(*c)).map_err(Fault::Model)?;
            places.extend(first..first + 3);
            for (k, f) in f.to_array().into_iter().enumerate() {
                out.outer[first + k] += s.part * f;
                out.lead[first + k] += f;
            }
        }
        out.matrices.push((places, matrix));
        Ok(())
    }
}

/// A rope moves only with the displacements of its ends.
fn rope_between(made: &Made, own: &Hanging, n: usize, s: &State, places: Vec<usize>) -> Own {
    let ends = made.model.beams[n].ends.map(|p| s.x[p as usize]);
    let hung = own.at(ends[1] - ends[0], s.part).map_err(Fault::Model)?;
    let mut force = Vec::with_capacity(6);
    let mut stiffness = vec![0.0; 36];
    for (i, f) in hung.forces.into_iter().enumerate() {
        // The rope brings its load with it, so that it is no load of the model.
        force.extend(f.to_array());
        for j in 0..2 {
            let sign = if i == j { 1.0 } else { -1.0 };
            for r in 0..3 {
                for c in 0..3 {
                    stiffness[(3 * i + r) * 6 + 3 * j + c] = sign * hung.growth.col(c)[r];
                }
            }
        }
    }
    let warm = match hung.with_load() {
        Some(grown) if s.part > 0.0 => grown.map(|f| f / -s.part),
        // Half of what the load grows by goes to each end.
        _ => [own.load * (0.5 * own.rope.length); 2],
    };
    let warm = warm.iter().flat_map(|v| v.to_array()).collect();
    let places = places[..3].iter().chain(&places[6..9]).copied().collect();
    let pushed = Pushed { force, stiffness };
    Ok((places, pushed, warm, 0.0))
}
