// SPDX-License-Identifier: AGPL-3.0-or-later
//! Nodes that do not move by themselves: those that follow a face of another
//! body, and those that are held.

use crate::bodies::{Bodies, State};
use crate::fixed::{around, Fixed};
use crate::search::{nearest, Bounds, Grid};
use crate::skin::{of_faces, Facet, Skin};
use crate::vec3::{add_to, dot, doubled, length, scale, sub, unit, V3};
use crate::{Hold, ImpactError, Study};
use kangal_response::Curve;

/// A node that goes along with three others.
pub(crate) struct Follower {
    pub node: u32,
    pub facet: Facet,
    /// How much of its mass and of the forces on it each of them takes, as if it
    /// lay in their plane.
    pub weights: V3,
    /// It keeps its place to the surface and turns with it, instead of taking over
    /// the ways of the corners alone.
    pub fixed: Option<Fixed>,
}

/// Up to three directions of a node, square to each other.
struct Held {
    node: u32,
    rows: Vec<Row>,
}

struct Row {
    direction: V3,
    driven: Driven,
    /// The speed it was given last.
    last: f64,
}

/// How fast a held direction goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Driven {
    Rests,
    /// The number of the curve of its speed, or of its way.
    Speed(usize),
    Way(usize),
}

impl Driven {
    pub fn of(study: &Study, h: &Hold) -> Result<Driven, ImpactError> {
        let Some(curve) = h.speed else {
            return Ok(Driven::Rests);
        };
        let Some(own) = study.curves.get(curve) else {
            return Err(ImpactError::Input("a hold names a curve that is not there"));
        };
        if !study.ways.contains(&curve) {
            return Ok(Driven::Speed(curve));
        }
        if own.points().iter().any(|p| own.jumps_at(p[0])) {
            return Err(ImpactError::Input(
                "a support cannot be somewhere else at once: give its way a time",
            ));
        }
        Ok(Driven::Way(curve))
    }
}

/// The speed at `now`. That of a way is the mean over the `step` it belongs to,
/// so the place at its end is the one of the table.
pub(crate) fn speed_of(driven: Driven, curves: &[Curve], now: f64, step: [f64; 2]) -> f64 {
    match driven {
        Driven::Rests => 0.0,
        Driven::Speed(c) => curves[c].at(now),
        Driven::Way(c) => {
            let [from, to] = step;
            let far = curves[c].at(to) - curves[c].at(from);
            far / (to - from).max(f64::MIN_POSITIVE)
        }
    }
}

pub(crate) struct Bound {
    followers: Vec<Follower>,
    held: Vec<Held>,
    /// How many nodes follow, for each bond.
    pub bonded: Vec<usize>,
}

impl Bound {
    /// Finds the followers and gives their mass to what they follow.
    pub fn new(study: &Study, bodies: &mut Bodies) -> Result<Bound, ImpactError> {
        let held = held(study, bodies)?;
        // 1: follows; 2: is followed; 3: held.
        let mut role = vec![0u8; bodies.places.len()];
        held.iter().for_each(|h| role[h.node as usize] = 3);
        // The nodes of a rigid body follow only that.
        for solid in bodies.solids.iter().filter(|s| s.rigid) {
            role[solid.first..solid.first + solid.nodes].fill(2);
        }
        let mut out = Bound {
            followers: Vec::new(),
            held,
            bonded: Vec::new(),
        };
        for follow in &study.follows {
            out.follow_one(follow, bodies, &mut role)?;
        }
        out.fix(bodies, &role);
        // What those lean on cannot follow anything any more.
        for f in out.followers.iter().filter_map(|f| f.fixed.as_ref()) {
            f.leans_on()
                .for_each(|n| role[n as usize] = role[n as usize].max(2));
        }
        for bond in &study.bonds {
            let before = out.followers.len();
            let sides = |faces| of_faces(bodies, faces).ok_or(ImpactError::Input(NO_FACE));
            if !(bond.reach >= 0.0 && bond.reach.is_finite()) || bond.first.0 == bond.second.0 {
                return Err(ImpactError::Input(
                    "a bond needs faces of two bodies and a distance",
                ));
            }
            if study.rigid.contains(&bond.first.0) {
                return Err(ImpactError::Input(
                    "a rigid body leads what is bonded to it: name its faces second",
                ));
            }
            let (first, second) = (sides(&bond.first)?, sides(&bond.second)?);
            let mut nodes: Vec<u32> = first.into_iter().flatten().collect();
            nodes.sort_unstable();
            nodes.dedup();
            let x = |n: u32| bodies.places[n as usize];
            let within = Bounds::of(nodes.iter().map(|&n| x(n))).grown(bond.reach);
            let area: f64 = second.iter().map(|f| length(doubled(f.map(x)))).sum();
            let size = (area / second.len().max(1) as f64).sqrt() + 2.0 * bond.reach;
            let grid = Grid::new(
                &second,
                &x,
                size.max(1e-9),
                bond.reach + 1e-9 * size,
                &within,
            );
            for n in nodes {
                if role[n as usize] != 0 {
                    continue;
                }
                let found = grid.at(x(n)).map(|f| {
                    let facet = second[f as usize];
                    let weights = nearest(x(n), facet.map(x));
                    let mut off = x(n);
                    let corners = facet.iter().zip(weights);
                    corners.for_each(|(&c, w)| add_to(&mut off, x(c), -w));
                    (length(off), facet, weights)
                });
                let free = |f: &(f64, Facet, V3)| f.1.iter().all(|&c| role[c as usize] != 1);
                let best = found.filter(free).min_by(|a, b| a.0.total_cmp(&b.0));
                let Some((far, facet, weights)) = best else {
                    continue;
                };
                if far > bond.reach + 1e-9 * size {
                    continue;
                }
                role[n as usize] = 1;
                for &c in &facet {
                    role[c as usize] = role[c as usize].max(2);
                }
                out.followers.push(Follower {
                    node: n,
                    facet,
                    weights,
                    fixed: None,
                });
            }
            out.bonded.push(out.followers.len() - before);
        }
        for f in &out.followers {
            // With what goes along with it already.
            let own = bodies.inertia[f.node as usize];
            for (&c, w) in f.facet.iter().zip(f.weights) {
                bodies.inertia[c as usize] += w * own;
            }
            bodies.inertia[f.node as usize] = 0.0;
        }
        Ok(out)
    }

    fn follow_one(
        &mut self,
        own: &crate::Follow,
        bodies: &Bodies,
        role: &mut [u8],
    ) -> Result<(), ImpactError> {
        const BAD: ImpactError =
            ImpactError::Input("a node that goes along needs three nodes with their shares");
        let number = |body: usize, node: u32| -> Option<u32> {
            let (first, _) = bodies.span(body).filter(|s| (node as usize) < s.1)?;
            Some(first as u32 + node)
        };
        let node = number(own.node.body, own.node.node).ok_or(BAD)?;
        let mut facet = [0; 3];
        for (f, n) in facet.iter_mut().zip(own.of) {
            *f = number(own.body, n).ok_or(BAD)?;
        }
        // Those of a point beside the triangle can lie a little below zero.
        let shares = own.shares.map(|s| s.max(0.0));
        let whole: f64 = own.shares.iter().sum();
        let sound = own.shares.iter().all(|s| *s >= -1e-9) && (whole - 1.0).abs() < 1e-6;
        if !sound || facet.contains(&node) {
            return Err(BAD);
        }
        // One that others follow cannot follow, nor one that is held.
        if role[node as usize] != 0 || facet.iter().any(|&c| role[c as usize] == 1) {
            return Ok(());
        }
        role[node as usize] = 1;
        for &c in &facet {
            role[c as usize] = role[c as usize].max(2);
        }
        self.followers.push(Follower {
            node,
            facet,
            weights: shares,
            fixed: None,
        });
        Ok(())
    }

    /// Fixes the nodes found so far to the surfaces they are on.
    fn fix(&mut self, bodies: &Bodies, role: &[u8]) {
        if self.followers.is_empty() {
            return;
        }
        let skin = Skin::of(bodies, |_, _| true);
        let around = around(bodies, &skin, self.followers.iter().map(|f| f.facet));
        // What follows itself cannot lead.
        let free = |f: &Facet| f.iter().all(|n| role[*n as usize] != 1);
        for f in &mut self.followers {
            let own = (bodies.places[f.node as usize], f.facet, f.weights);
            f.fixed = Fixed::new(bodies, &around, own, free);
        }
    }

    /// Gives the forces on the followers to what they follow.
    pub fn gather(&self, bodies: &Bodies, state: &State, force: &mut [V3]) {
        for f in &self.followers {
            let own = std::mem::take(&mut force[f.node as usize]);
            if let Some(fixed) = &f.fixed {
                fixed.give((bodies, state), f.facet, own, force);
                continue;
            }
            for (&c, w) in f.facet.iter().zip(f.weights) {
                add_to(&mut force[c as usize], own, w);
            }
        }
    }

    /// Lets the followers move along.
    pub fn follow(&self, bodies: &Bodies, state: &mut State) {
        for f in &self.followers {
            let mut own = [0.0; 3];
            if let Some(fixed) = &f.fixed {
                state.v[f.node as usize] = fixed.speed(bodies, state, f.facet);
                continue;
            }
            let v = &mut state.v;
            for (&c, w) in f.facet.iter().zip(f.weights) {
                add_to(&mut own, v[c as usize], w);
            }
            v[f.node as usize] = own;
        }
    }

    /// Puts those that are fixed to a surface where it went in the last `step`.
    pub fn place(&self, bodies: &Bodies, state: &mut State, step: f64) {
        for f in &self.followers {
            let Some(fixed) = &f.fixed else { continue };
            let now = fixed.place(bodies, state, f.facet);
            let n = f.node as usize;
            let now = sub(now, bodies.places[n]);
            // It has gone as far as its speed took it.
            add_to(&mut state.v[n], sub(now, state.u[n]), 1.0 / step);
            state.u[n] = now;
        }
    }

    pub fn followers(&self) -> &[Follower] {
        &self.followers
    }

    /// Gives held nodes the speeds they must have at `time`, which belongs to
    /// `step`. The sum of the
    /// pushes this takes (mass times change of speed) and the work they do.
    pub fn hold(
        &mut self,
        curves: &[Curve],
        (time, step): (f64, [f64; 2]),
        mass: &[f64],
        v: &mut [V3],
    ) -> (V3, f64) {
        let (mut push, mut work) = ([0.0; 3], 0.0);
        for h in &mut self.held {
            let n = h.node as usize;
            for row in &mut h.rows {
                let wanted = speed_of(row.driven, curves, time, step);
                let more = mass[n] * (wanted - dot(v[n], row.direction));
                add_to(&mut v[n], row.direction, more / mass[n]);
                add_to(&mut push, row.direction, more);
                // The place moves with the mean of both speeds.
                work += more * 0.5 * (wanted + row.last);
                row.last = wanted;
            }
        }
        (push, work)
    }
}

const NO_FACE: &str = "a face that is not in the mesh";

/// The held nodes with their directions made square to each other.
fn held(study: &Study, bodies: &Bodies) -> Result<Vec<Held>, ImpactError> {
    let mut rows: Vec<(u32, V3, Driven)> = Vec::new();
    // Rigid bodies are held as a whole.
    for h in study
        .holds
        .iter()
        .filter(|h| !study.rigid.contains(&h.body))
    {
        let span = bodies.span(h.body);
        let Some((first, _)) = span.filter(|s| (h.node as usize) < s.1) else {
            return Err(ImpactError::Input("a held node is not in the mesh"));
        };
        let direction = unit(h.direction).ok_or(ImpactError::Input(
            "a hold needs a direction that is not zero",
        ))?;
        rows.push((first as u32 + h.node, direction, Driven::of(study, h)?));
    }
    rows.sort_by_key(|r| r.0);
    let mut out: Vec<Held> = Vec::new();
    for (node, direction, speed) in rows {
        if out.last().is_none_or(|h| h.node != node) {
            out.push(Held {
                node,
                rows: Vec::new(),
            });
        }
        let Some(own) = out.last_mut() else { continue };
        let mut left = direction;
        let mut leans = false;
        for row in own.rows.iter().map(|r| r.direction) {
            let part = dot(direction, row);
            leans |= part.abs() > 1e-9;
            add_to(&mut left, row, -part);
        }
        let size = length(left);
        if size < 1e-6 {
            // Said twice.
            continue;
        }
        let goes = |d: Driven| d != Driven::Rests;
        if leans && (goes(speed) || own.rows.iter().any(|r| goes(r.driven))) {
            return Err(ImpactError::Input(
                "a node that is moved in several directions needs them square to each other",
            ));
        }
        own.rows.push(Row {
            direction: scale(left, 1.0 / size),
            driven: speed,
            last: 0.0,
        });
    }
    Ok(out)
}
