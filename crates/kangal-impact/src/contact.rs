// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies that meet: a node of one that has got below the skin of another is
//! pushed out by a stiff spring to the nearest point of that skin, both ways
//! round. The spring is as stiff as the step allows, so the depth stays a
//! small part of an element. Design: `docs/design/impact.md`, "Contact".

use crate::bodies::{Bodies, State};
use crate::edges::{under, Sides, Under};
use crate::friction::Friction;
use crate::giving_back::{others, parts, Slowing};
use crate::search::{nearest, Bounds, Grid, OwnSkin};
use crate::skin::{Facet, Skin};
use crate::vec3::{add_to, dot, doubled, length, scale, sub, unit, V3};
use std::collections::BTreeMap;

/// The stiffness of a contact, as a part of the mass over the square of the
/// step. Softer springs keep bodies together too long and hold much of the
/// energy, stiffer ones ring.
pub(crate) const STIFF: f64 = 0.3;
/// What all springs of a node may have together. The step leaves
/// `4 (1 - 0.9²) = 0.76` of the limit 4 above the elements.
pub(crate) const ROOM: f64 = 0.7;
/// Deeper than this part of a facet a node is not below the face it is next
/// to, but inside from another side.
pub(crate) const DEEP: f64 = 0.5;
/// The skins must look at each other: the cosine between their directions.
const FACING: f64 = -0.1;
/// So many steps a node is known to be below a skin after it was last found
/// there: the look of its own skin wavers.
const REMEMBERED: usize = 200;
/// A node not known yet has come so many times as far as in the last step, and
/// this part of a facet, at the most.
const COMES: f64 = 3.0;
const SKIMS: f64 = 0.02;

/// A pair of bodies, nodes of the first against facets of the second; twice the
/// same for a body that can touch itself.
struct Pair {
    bodies: [usize; 2],
    /// `(node, facets it may touch)`.
    near: Vec<(u32, Vec<u32>)>,
}

/// A node that touches, and its spring of friction along the face.
#[derive(Clone, Copy, Debug)]
struct Stuck {
    force: V3,
    stiffness: f64,
    /// The step in which it touched last.
    seen: usize,
}

pub(crate) struct Contact {
    pairs: Vec<Pair>,
    friction: Friction,
    /// The skins of the bodies that can touch themselves, by body.
    own: BTreeMap<usize, OwnSkin>,
    /// The mean side of the facets of each body.
    sizes: Vec<f64>,
    /// What may still move before the lists are made again.
    left: f64,
    reach: f64,
    /// By pair and node.
    stuck: BTreeMap<(u32, u32), Stuck>,
    outwards: Vec<V3>,
    /// For each node a bound of what the springs on it add to the square of
    /// the frequency, times the square of the step.
    pub crowd: Vec<f64>,
    /// The step the study began with: what lies in each other then is pushed out.
    begun: Option<usize>,
    slowing: Slowing,
    /// What the links and the glue of a node have of it, which stays as it is.
    taken: Vec<f64>,
}

/// The forces of contacts and what they keep and take.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Touched {
    /// Kept in the springs.
    pub kept: f64,
    /// Taken by friction in this step.
    pub rubbed: f64,
    /// The largest depth over the size of a facet.
    pub depth: f64,
    pub force: V3,
}

/// Where a node is against a skin.
struct Meeting {
    facet: Facet,
    weights: V3,
    under: Under,
}

impl Contact {
    /// `itself`: a body can touch itself too.
    pub fn new(
        bodies: &Bodies,
        skin: &Skin,
        friction: Friction,
        apart: &[[usize; 2]],
        itself: bool,
    ) -> Contact {
        let count = bodies.solids.len();
        let mut pairs = Vec::new();
        for a in 0..count {
            for b in (0..count).filter(|&b| b != a || itself) {
                let same = |p: &[usize; 2]| *p == [a, b] || *p == [b, a];
                if !apart.iter().any(same) {
                    pairs.push(Pair {
                        bodies: [a, b],
                        near: Vec::new(),
                    });
                }
            }
        }
        let sizes = skin.sizes(&bodies.places);
        let reach = 0.5 * sizes.iter().copied().fold(f64::INFINITY, f64::min);
        let mut out = Contact {
            pairs,
            friction,
            own: BTreeMap::new(),
            sizes,
            left: 0.0,
            reach,
            stuck: BTreeMap::new(),
            outwards: vec![[0.0; 3]; bodies.places.len()],
            crowd: vec![0.0; bodies.places.len()],
            taken: vec![0.0; bodies.places.len()],
            begun: None,
            slowing: Slowing::default(),
        };
        if itself {
            out.look_at_own(bodies, skin);
        }
        out
    }

    /// Which parts of a body can touch each other, from its undeformed shape.
    fn look_at_own(&mut self, bodies: &Bodies, skin: &Skin) {
        let place = |n: u32| bodies.places[n as usize];
        let of = |(b, f): (usize, &Vec<Facet>)| (b, OwnSkin::new(f.clone(), &place));
        self.own = skin.facets.iter().enumerate().map(of).collect();
    }

    /// Leaves `room` of these nodes to their links.
    pub fn leave(&mut self, nodes: impl Iterator<Item = usize>, room: f64) {
        for n in nodes {
            self.taken[n] = room;
            self.crowd[n] = room;
        }
    }

    /// Leaves `room` of these nodes, each named once, to their glue beside
    /// what is taken.
    pub fn leave_more(&mut self, nodes: &[usize], room: f64) {
        for &n in nodes {
            self.taken[n] += room;
            self.crowd[n] += room;
        }
    }

    /// The skins have changed.
    pub fn forget(&mut self, bodies: &Bodies, skin: &Skin) {
        self.left = 0.0;
        if !self.own.is_empty() {
            self.look_at_own(bodies, skin);
        }
    }

    /// Tells that nodes have moved by up to `way`, and makes the lists again
    /// when they are no longer sure.
    pub fn follow(&mut self, bodies: &Bodies, state: &State, skin: &Skin, way: f64) {
        self.left -= 2.0 * way;
        if self.left > 0.0 || self.pairs.is_empty() {
            return;
        }
        self.left = self.reach;
        let x = |n: u32| bodies.at(state, n as usize);
        let boxes: Vec<Bounds> = (skin.nodes.iter())
            .map(|nodes| Bounds::of(nodes.iter().map(|&n| x(n))).grown(self.reach))
            .collect();
        for pair in &mut self.pairs {
            pair.near.clear();
            let [a, b] = pair.bodies;
            if a == b {
                // Only what lies near; the rest is far along the skin.
                let mut near: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
                for [f, g] in self.own[&a].pairs(&x, self.reach) {
                    for (f, g) in [(f, g), (g, f)] {
                        for &n in &skin.facets[a][f as usize] {
                            near.entry(n).or_default().push(g);
                        }
                    }
                }
                for (n, mut facets) in near {
                    facets.sort_unstable();
                    facets.dedup();
                    pair.near.push((n, facets));
                }
                continue;
            }
            let Some(both) = boxes[a].common(&boxes[b]) else {
                continue;
            };
            let size = self.sizes[b] + 2.0 * self.reach;
            // As deep as a node is looked for, and what may still come.
            let reach = self.reach + DEEP * self.sizes[b];
            let grid = Grid::new(&skin.facets[b], &x, size, reach, &both);
            for &n in &skin.nodes[a] {
                let p = x(n);
                if both.has(p) {
                    let near: Vec<u32> = grid.at(p).collect();
                    if !near.is_empty() {
                        pair.near.push((n, near));
                    }
                }
            }
        }
    }

    /// The number of the first step that was asked for.
    fn first(&mut self, number: usize) -> usize {
        *self.begun.get_or_insert(number)
    }

    /// Adds the forces of all contacts to `force`. `hardness`: the stiffness
    /// for a unit of mass; `number` and `step` those of the step that led
    /// here.
    pub fn push(
        &mut self,
        bodies: &Bodies,
        state: &State,
        skin: &Skin,
        hardness: f64,
        (number, step): (usize, f64),
        force: &mut [V3],
    ) -> Touched {
        let mut out = Touched::default();
        let x = |n: u32| bodies.at(state, n as usize);
        let mut looks = vec![false; bodies.solids.len()];
        for pair in self.pairs.iter().filter(|p| !p.near.is_empty()) {
            let own = pair.bodies[0];
            if !std::mem::replace(&mut looks[own], true) {
                skin.outwards(own, &x, &mut self.outwards);
            }
        }
        let mut met: Vec<(u32, u32, Meeting)> = Vec::new();
        for (i, pair) in self.pairs.iter().enumerate() {
            let [_, b] = pair.bodies;
            let deepest = DEEP * self.sizes[b];
            for (n, near) in &pair.near {
                let look = self.outwards[*n as usize];
                let facets = near.iter().map(|&f| skin.facets[b][f as usize]);
                if let Some(meeting) = meet(x(*n), look, facets, &x, deepest) {
                    met.push((i as u32, *n, meeting));
                }
            }
        }
        // What comes through a face is first found just below it. A node found
        // deeper at once came another way, along the side of a crack for
        // example: a spring there would hold energy that nothing gave.
        let first = self.first(number);
        met.retain(|(i, n, m)| {
            let known = self.stuck.get(&(*i, *n));
            let known = known.is_some_and(|s| s.seen + REMEMBERED >= number);
            known || number == first || {
                let size = self.sizes[self.pairs[*i as usize].bodies[1]];
                let way = step * length(against(&state.v, *n, m));
                m.under.depth <= COMES * way + SKIMS * size
            }
        });
        self.gather(&bodies.mass, &met);
        let mass = &bodies.mass;
        self.slowing.clear(mass.len());
        let mut springs = Vec::with_capacity(met.len());
        for (i, n, meeting) in &met {
            let own = together(mass, *n, meeting);
            let old = self.stuck.get(&(*i, *n)).filter(|s| s.seen + 1 == number);
            let old = old.copied();
            let stiffness = hardness * own * self.room(*n, &meeting.facet);
            let stiffness = kept(old.map(|s| s.stiffness), stiffness);
            let pull = scale(meeting.under.normal, stiffness * meeting.under.push);
            self.slowing.add(mass, *n, pull, 1.0);
            for (&m, w) in meeting.facet.iter().zip(meeting.weights) {
                self.slowing.add(mass, m, pull, -w);
            }
            // Before the springs are among the forces.
            let place = (&meeting.facet, meeting.weights);
            let others = others((&*force, &mass[..]), *n, place, meeting.under.normal);
            springs.push((stiffness, old, others));
        }
        for ((i, n, meeting), (stiffness, old, others)) in met.iter().zip(springs) {
            let size = self.sizes[self.pairs[*i as usize].bodies[1]];
            let under = &meeting.under;
            let slowed = dot(against(self.slowing.by(), *n, meeting), under.normal);
            let speed = -dot(against(&state.v, *n, meeting), under.normal);
            let [part, back] = parts([slowed, others], under.depth, speed, step);
            let push = stiffness * under.push * part;
            let mut pull = scale(meeting.under.normal, push);
            add_to(&mut pull, meeting.under.beside, stiffness * part);
            out.kept += stiffness * meeting.under.energy * back;
            out.depth = out.depth.max(meeting.under.depth / size);
            let mut stuck = Stuck {
                force: [0.0; 3],
                stiffness,
                seen: number,
            };
            if self.friction.is_there() {
                let slip = slip(&state.v, *n, meeting);
                let along = rub(
                    old.map_or([0.0; 3], |s| s.force),
                    scale(slip, step),
                    meeting.under.normal,
                    stiffness,
                    self.friction.at(length(slip)) * push,
                );
                out.rubbed -= step * dot(along, slip);
                add_to(&mut pull, along, 1.0);
                stuck.force = along;
            }
            self.stuck.insert((*i, *n), stuck);
            add_to(&mut force[*n as usize], pull, 1.0);
            for (&m, w) in meeting.facet.iter().zip(meeting.weights) {
                add_to(&mut force[m as usize], pull, -w);
            }
        }
        if number % 1024 == 0 {
            self.stuck.retain(|_, s| s.seen + REMEMBERED >= number);
        }
        out
    }

    /// Finds `crowd`. Each row of the matrix of the springs over the mass of
    /// its node bounds the frequencies: a spring counts twice there, once for
    /// each of its ends.
    fn gather(&mut self, mass: &[f64], met: &[(u32, u32, Meeting)]) {
        self.crowd.copy_from_slice(&self.taken);
        for (_, n, meeting) in met {
            let own = 2.0 * STIFF * together(mass, *n, meeting);
            self.crowd[*n as usize] += own / mass[*n as usize];
            for (&m, w) in meeting.facet.iter().zip(meeting.weights) {
                self.crowd[m as usize] += w * own / mass[m as usize];
            }
        }
    }

    /// The part of its stiffness that a spring between node `n` and `facet`
    /// may have, so that no node has more than [`ROOM`].
    fn room(&self, n: u32, facet: &Facet) -> f64 {
        let nodes = facet.iter().chain([&n]);
        let part = |&m: &u32| {
            let taken = self.taken[m as usize];
            (ROOM - taken) / (self.crowd[m as usize] - taken).max(ROOM - taken)
        };
        nodes.map(part).fold(1.0, f64::min)
    }
}

/// The stiffness of a spring that may have `now` and had `before` in the last step.
/// It gives room up when others come and gets none back before it lets go: a pressed
/// spring that became stiffer would hold energy that nothing gave.
pub(crate) fn kept(before: Option<f64>, now: f64) -> f64 {
    before.map_or(now, |b| now.min(b))
}

/// The force of friction: a spring along the face that gives way at `most`.
pub(crate) fn rub(old: V3, way: V3, normal: V3, stiffness: f64, most: f64) -> V3 {
    let mut out = old;
    add_to(&mut out, way, -stiffness);
    let off = dot(out, normal);
    add_to(&mut out, normal, -off);
    let size = length(out);
    if size > most {
        scale(out, most / size)
    } else {
        out
    }
}

/// The mass that moves in a contact between node `n` and the place it meets:
/// that of a spring between them. A corner counts by its weight there, so a
/// node that comes from one facet to the next, or lies where several meet,
/// keeps its spring. A spring that changed while it is pressed would make or
/// lose energy.
fn together(mass: &[f64], n: u32, meeting: &Meeting) -> f64 {
    let corners = meeting.facet.iter().zip(meeting.weights);
    let given = corners.map(|(&m, w)| w * w / mass[m as usize]);
    1.0 / (1.0 / mass[n as usize] + given.sum::<f64>())
}

/// How a node moves against the place it meets.
fn against(v: &[V3], n: u32, m: &Meeting) -> V3 {
    let mut out = v[n as usize];
    for (&k, w) in m.facet.iter().zip(m.weights) {
        add_to(&mut out, v[k as usize], -w);
    }
    out
}

/// How a node moves along the face it touches.
fn slip(v: &[V3], n: u32, m: &Meeting) -> V3 {
    let mut out = against(v, n, m);
    let off = dot(out, m.under.normal);
    add_to(&mut out, m.under.normal, -off);
    out
}

/// Is `p`, whose own skin looks along `look`, below the nearest of `facets`?
fn meet(
    p: V3,
    look: V3,
    facets: impl Iterator<Item = Facet>,
    x: &dyn Fn(u32) -> V3,
    deepest: f64,
) -> Option<Meeting> {
    let look = unit(look)?;
    let mut best: Option<(f64, Facet, V3, V3)> = None;
    let mut sides = Sides::default();
    for facet in facets {
        let t = facet.map(x);
        let Some(normal) = unit(doubled(t)) else {
            continue;
        };
        if dot(normal, look) > FACING {
            continue;
        }
        let weights = nearest(p, t);
        let mut at = [0.0; 3];
        t.iter()
            .zip(weights)
            .for_each(|(c, w)| add_to(&mut at, *c, w));
        let off = sub(at, p);
        let far = length(off);
        let was = best.as_ref().map_or(f64::INFINITY, |b| b.0);
        // At an edge or a corner all facets that meet there say the side.
        if (far - was).abs() <= 1e-9 * deepest {
            sides.add(normal);
        } else if far < was {
            sides = Sides::default();
            sides.add(normal);
            best = Some((far, facet, weights, off));
        }
    }
    let (depth, facet, weights, off) = best?;
    if depth > deepest {
        return None;
    }
    Some(Meeting {
        facet,
        weights,
        under: under(off, &sides, deepest)?,
    })
}

#[cfg(test)]
#[path = "contact_tests.rs"]
mod tests;
