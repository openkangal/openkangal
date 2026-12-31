// SPDX-License-Identifier: AGPL-3.0-or-later
//! Thin walls that meet each other, themselves or solid bodies. Nothing lies
//! inside a wall, so what counts is the way between a node and the middle of a
//! wall: below the sum of both half thicknesses it is pushed off, along that
//! way. Design: `docs/design/walls-in-a-blow.md`, "Contact".

use crate::bodies::{Bodies, State};
use crate::contact::{kept, rub, Touched, ROOM, STIFF};
use crate::friction::Friction;
use crate::giving_back::{others, parts, Slowing};
use crate::search::{nearest, Bounds, Grid};
use crate::skin::{Facet, Skin};
use crate::vec3::{add_to, dot, length, scale, V3};
use std::collections::BTreeMap;

/// A node may lie between several walls. Two of them count both when the ways to
/// them differ by more than 60 degrees.
const APART: f64 = 0.5;
/// Between so many at the most.
const MOST: usize = 3;
/// What the springs of a wall have at least, where others took the room of a
/// node: as at a floor.
const LEAST: f64 = 0.1;

/// The nodes of the first against the facets of the second; one of them at least
/// is a wall. Twice the same: a wall that folds onto itself.
struct Pair {
    bodies: [usize; 2],
    /// `(node, facets it may touch)`.
    near: Vec<(u32, Vec<u32>)>,
}

/// What can be touched of a body.
struct Surface {
    nodes: Vec<u32>,
    facets: Vec<Facet>,
    /// Of each facet: half the thickness of a wall, nothing for a solid.
    half: Vec<f64>,
    /// The mean side of its facets.
    size: f64,
}

#[derive(Clone, Copy)]
struct Stuck {
    /// Of friction, along the face.
    force: V3,
    stiffness: f64,
    seen: usize,
}

pub(crate) struct WallContact {
    pairs: Vec<Pair>,
    surfaces: Vec<Surface>,
    /// Half the thickness at each node over all bodies: the thickest wall there.
    half: Vec<f64>,
    friction: Friction,
    /// What may still move before the lists are made again, and what they are
    /// made with.
    left: f64,
    reach: f64,
    /// The largest half thickness of all.
    thickest: f64,
    /// Drawn closer than their thicknesses: they are kept at that distance, by
    /// pair and node.
    eased: BTreeMap<(u32, u32), f64>,
    begun: bool,
    slowing: Slowing,
    /// By pair, node and the number of the wall it lies between.
    stuck: BTreeMap<(u32, u32, u8), Stuck>,
}

struct Meeting {
    pair: u32,
    node: u32,
    /// Which of the walls it lies between.
    which: u8,
    facet: Facet,
    weights: V3,
    /// From the wall to the node.
    normal: V3,
    depth: f64,
    /// The depth as a part of the whole way between both middles.
    part: f64,
}

impl Meeting {
    /// What `v` of its node is against that of the place it meets.
    fn against(&self, v: &[V3]) -> V3 {
        let mut out = v[self.node as usize];
        for (&c, w) in self.facet.iter().zip(self.weights) {
            add_to(&mut out, v[c as usize], -w);
        }
        out
    }
}

fn size_of(facets: &[Facet], places: &[V3]) -> f64 {
    let area = |f: &Facet| 0.5 * length(crate::vec3::doubled(f.map(|n| places[n as usize])));
    (2.3 * facets.iter().map(area).sum::<f64>() / facets.len().max(1) as f64).sqrt()
}

impl WallContact {
    /// `itself`: a wall can touch itself too.
    pub fn new(
        bodies: &Bodies,
        skin: &Skin,
        friction: Friction,
        apart: &[[usize; 2]],
        itself: bool,
    ) -> WallContact {
        let solids = bodies.solids.len();
        let walls = solids + bodies.sheets.len();
        let count = walls + bodies.lines.len();
        let mut half = vec![0.0; bodies.places.len()];
        let mut surfaces: Vec<Surface> = skin
            .facets
            .iter()
            .zip(&skin.nodes)
            .map(|(facets, nodes)| Surface {
                nodes: nodes.clone(),
                half: vec![0.0; facets.len()],
                size: size_of(facets, &bodies.places),
                facets: facets.clone(),
            })
            .collect();
        for sheet in &bodies.sheets {
            for (t, h) in sheet.triangles.iter().zip(&sheet.half) {
                for n in t {
                    half[*n as usize] = h.max(half[*n as usize]);
                }
            }
            surfaces.push(Surface {
                nodes: (sheet.first as u32..(sheet.first + sheet.nodes) as u32).collect(),
                facets: sheet.triangles.clone(),
                half: sheet.half.clone(),
                size: size_of(&sheet.triangles, &bodies.places),
            });
        }
        // Bars have no surface: their points touch what others have.
        for line in &bodies.lines {
            let own = line.first..line.first + line.nodes;
            half[own.clone()].fill(line.half);
            surfaces.push(Surface {
                nodes: own.map(|n| n as u32).collect(),
                facets: Vec::new(),
                half: Vec::new(),
                size: line.size,
            });
        }
        let mut pairs = Vec::new();
        for a in 0..count {
            for b in 0..walls {
                let same = |p: &[usize; 2]| *p == [a, b] || *p == [b, a];
                let is_one = a == b && !itself;
                if a.max(b) >= solids && !is_one && !apart.iter().any(same) {
                    pairs.push(Pair {
                        bodies: [a, b],
                        near: Vec::new(),
                    });
                }
            }
        }
        let sizes = surfaces.iter().map(|s| s.size);
        WallContact {
            pairs,
            reach: 0.5 * sizes.fold(f64::INFINITY, f64::min),
            thickest: half.iter().copied().fold(0.0, kangal_field::larger),
            surfaces,
            half,
            friction,
            left: 0.0,
            eased: BTreeMap::new(),
            begun: false,
            slowing: Slowing::default(),
            stuck: BTreeMap::new(),
        }
    }

    /// Nodes that can touch something, with half the thickness of their wall.
    pub fn nodes(&self) -> impl Iterator<Item = (u32, f64)> + '_ {
        let all = self.surfaces.iter().flat_map(|s| s.nodes.iter());
        all.map(|n| (*n, self.half[*n as usize]))
    }

    /// The skins of the solids have changed.
    pub fn forget(&mut self, bodies: &Bodies, skin: &Skin) {
        self.left = 0.0;
        for (own, (facets, nodes)) in
            (self.surfaces.iter_mut()).zip(skin.facets.iter().zip(&skin.nodes))
        {
            *own = Surface {
                nodes: nodes.clone(),
                half: vec![0.0; facets.len()],
                size: size_of(facets, &bodies.places),
                facets: facets.clone(),
            };
        }
    }

    /// Tells that nodes have moved by up to `way`, and makes the lists again
    /// when they are no longer sure.
    pub fn follow(&mut self, bodies: &Bodies, state: &State, way: f64) {
        self.left -= 2.0 * way;
        // A way that is no number ends the run elsewhere.
        if self.left > 0.0 || self.pairs.is_empty() {
            return;
        }
        self.left = self.reach;
        let x = |n: u32| bodies.at(state, n as usize);
        let drawn = |n: u32| bodies.places[n as usize];
        // As far as two middles push each other off, and what may still come.
        let far = 2.0 * self.thickest + self.reach;
        let boxes: Vec<Bounds> = (self.surfaces.iter())
            .map(|s| Bounds::of(s.nodes.iter().map(|&n| x(n))).grown(far))
            .collect();
        for (i, pair) in self.pairs.iter_mut().enumerate() {
            pair.near.clear();
            let [a, b] = pair.bodies;
            let Some(both) = boxes[a].common(&boxes[b]) else {
                continue;
            };
            let on = &self.surfaces[b];
            let grid = Grid::new(&on.facets, &x, on.size + 2.0 * far, far, &both);
            for &n in &self.surfaces[a].nodes {
                let p = x(n);
                if !both.has(p) {
                    continue;
                }
                let gap = |f: u32, at: &dyn Fn(u32) -> V3| {
                    let t = on.facets[f as usize].map(at);
                    let mut off = at(n);
                    let weights = nearest(off, t);
                    (t.iter().zip(weights)).for_each(|(c, w)| add_to(&mut off, *c, -w));
                    length(off)
                };
                let whole = |f: u32| self.half[n as usize] + on.half[f as usize];
                let near: Vec<u32> = grid
                    .at(p)
                    .filter(|f| gap(*f, &x) < whole(*f) + self.reach)
                    // Its own surroundings always lie near.
                    .filter(|f| a != b || gap(*f, &drawn) > 2.0 * whole(*f))
                    .collect();
                if near.is_empty() {
                    continue;
                }
                if !self.begun {
                    let least = near.iter().map(|f| gap(*f, &x) - whole(*f));
                    let least = least.fold(0.0, f64::min);
                    if least < 0.0 {
                        self.eased.insert((i as u32, n), -least);
                    }
                }
                pair.near.push((n, near));
            }
        }
        self.begun = true;
    }

    /// Who touches whom now.
    fn meetings(&self, bodies: &Bodies, state: &State) -> Vec<Meeting> {
        let x = |n: u32| bodies.at(state, n as usize);
        let mut out = Vec::new();
        let mut own: Vec<Meeting> = Vec::new();
        for (i, pair) in self.pairs.iter().enumerate() {
            let on = &self.surfaces[pair.bodies[1]];
            for (node, near) in &pair.near {
                own.clear();
                let p = x(*node);
                let ease = self.eased.get(&(i as u32, *node)).copied().unwrap_or(0.0);
                for &f in near {
                    let facet = on.facets[f as usize];
                    let whole = self.half[*node as usize] + on.half[f as usize];
                    let t = facet.map(x);
                    let weights = nearest(p, t);
                    let mut off = p;
                    (t.iter().zip(weights)).for_each(|(c, w)| add_to(&mut off, *c, -w));
                    let away = length(off);
                    let depth = whole - ease - away;
                    if !(depth > 0.0 && away > 0.0) {
                        continue;
                    }
                    own.push(Meeting {
                        pair: i as u32,
                        node: *node,
                        which: 0,
                        facet,
                        weights,
                        normal: scale(off, 1.0 / away),
                        depth,
                        part: depth / whole,
                    });
                }
                // The deepest first; of those on the same side only that one.
                own.sort_by(|a, b| b.depth.total_cmp(&a.depth));
                let from = out.len();
                for mut meeting in own.drain(..) {
                    let known = &out[from..];
                    let same = |m: &Meeting| dot(m.normal, meeting.normal) > APART;
                    if known.len() < MOST && !known.iter().any(same) {
                        meeting.which = known.len() as u8;
                        out.push(meeting);
                    }
                }
            }
        }
        out
    }

    /// Adds the forces of all walls that touch to `force`, as
    /// [`crate::contact::Contact::push`] does those of solids. `crowd`: what
    /// other springs have of the room of each node; what these take is added.
    pub fn push(
        &mut self,
        bodies: &Bodies,
        state: &State,
        (hardness, crowd): (f64, &mut [f64]),
        (number, step): (usize, f64),
        force: &mut [V3],
    ) -> Touched {
        let mut out = Touched::default();
        let met = self.meetings(bodies, state);
        // Each spring counts at each of its nodes with the whole row it has in the
        // matrix, over the mass there.
        let mass = |n: u32| bodies.mass[n as usize];
        let together = |m: &Meeting| {
            let corners = m.facet.iter().zip(m.weights);
            let given: f64 = corners.map(|(&c, w)| w * w / mass(c)).sum();
            1.0 / (1.0 / mass(m.node) + given)
        };
        let shares = |m: &Meeting| {
            let own = 2.0 * STIFF * together(m);
            let [a, b, c] = m.facet;
            let [u, v, w] = m.weights;
            [(m.node, 1.0), (a, u), (b, v), (c, w)].map(|(n, part)| (n, part * own / mass(n)))
        };
        let mut wanted: BTreeMap<u32, f64> = BTreeMap::new();
        for m in &met {
            for (n, part) in shares(m) {
                *wanted.entry(n).or_default() += part;
            }
        }
        self.slowing.clear(bodies.mass.len());
        let mut springs = Vec::with_capacity(met.len());
        for m in &met {
            let room = |(n, _): (u32, f64)| {
                (ROOM - crowd[n as usize]).max(LEAST) / wanted[&n].max(f64::MIN_POSITIVE)
            };
            let room = shares(m).map(room).into_iter().fold(1.0, f64::min);
            let key = (m.pair, m.node, m.which);
            let old = self.stuck.get(&key).filter(|s| s.seen + 1 == number);
            let old = old.copied();
            let stiffness = hardness * together(m) * room;
            let stiffness = kept(old.map(|s| s.stiffness), stiffness);
            let pull = scale(m.normal, stiffness * m.depth);
            self.slowing.add(&bodies.mass, m.node, pull, 1.0);
            for (&c, w) in m.facet.iter().zip(m.weights) {
                self.slowing.add(&bodies.mass, c, pull, -w);
            }
            // Before the springs are among the forces.
            let place = (&m.facet, m.weights);
            let others = others((&*force, &bodies.mass[..]), m.node, place, m.normal);
            springs.push((stiffness, old, others));
        }
        for (m, (stiffness, old, others)) in met.iter().zip(springs) {
            let key = (m.pair, m.node, m.which);
            let slowed = dot(m.against(self.slowing.by()), m.normal);
            let speed = -dot(m.against(&state.v), m.normal);
            let [part, back] = parts([slowed, others], m.depth, speed, step);
            let push = stiffness * m.depth * part;
            let mut pull = scale(m.normal, push);
            out.kept += 0.5 * stiffness * m.depth * m.depth * back;
            out.depth = kangal_field::larger(out.depth, m.part);
            let mut stuck = Stuck {
                force: [0.0; 3],
                stiffness,
                seen: number,
            };
            if self.friction.is_there() {
                let mut slip = m.against(&state.v);
                let off = dot(slip, m.normal);
                add_to(&mut slip, m.normal, -off);
                let along = rub(
                    old.map_or([0.0; 3], |s| s.force),
                    scale(slip, step),
                    m.normal,
                    stiffness,
                    self.friction.at(length(slip)) * push,
                );
                out.rubbed -= step * dot(along, slip);
                add_to(&mut pull, along, 1.0);
                stuck.force = along;
            }
            self.stuck.insert(key, stuck);
            add_to(&mut force[m.node as usize], pull, 1.0);
            for (&c, w) in m.facet.iter().zip(m.weights) {
                add_to(&mut force[c as usize], pull, -w);
            }
        }
        for (n, part) in wanted {
            crowd[n as usize] += part.min((ROOM - crowd[n as usize]).max(LEAST));
        }
        if number % 1024 == 0 {
            self.stuck.retain(|_, s| s.seen + 1 >= number);
        }
        out
    }
}
