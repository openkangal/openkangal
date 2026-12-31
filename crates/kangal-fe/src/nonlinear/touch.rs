// SPDX-License-Identifier: AGPL-3.0-or-later
//! Faces that press on each other and can part, while the bodies flow. The
//! faces are met and a node answers as in the static case (`coupling/contact`);
//! here the springs and multipliers of the nodes stand in the equations of
//! the whole model, because its stiffness changes with every correction.
//! Design: `docs/design/nonlinear.md`, "Faces that can part".

use super::joints::Past;
use super::matrix::Square;
use super::{ContactState, Entered, Worn};
use crate::coupling::contact::{
    outcome, respond, weakened, Bond, ContactPlan, NodeMemory, Response, Springs,
};
use crate::coupling::{Bonding, ContactLaw};
use crate::face_shape::face_corners;
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};

/// The springs between the faces against those of the static case. The
/// multipliers take out what they leave.
const SOFT: f64 = 0.1;
/// Largest change of a pressure in the last round against the largest one.
const SETTLED: f64 = 1e-3;
/// Less growth of the part of the glue that is gone does not count.
const GROWN: f64 = 1e-4;
/// From this round on the bound of the friction moves by halves.
const CAREFUL: usize = 6;

/// The motions between the faces at one node as sums over the freedoms.
struct Node {
    contact: usize,
    /// Its number over all bodies.
    number: usize,
    area: f64,
    gap: f64,
    /// How far the faces were in each other without load.
    over: f64,
    springs: Springs,
    /// Across the faces, and in two directions along them.
    terms: [Vec<(u32, f64)>; 3],
    /// How it had slid when the faces were met.
    met: [f64; 2],
}

/// Where a fluid can go in the nodes of a contact.
#[derive(Default)]
struct Ways {
    /// By node over all contacts, those beside it.
    beside: Vec<Vec<u32>>,
    /// The sources at whose place it is.
    at: Vec<Vec<u32>>,
    /// Which closed line round the joint it lies on, from 1 on; 0: inside.
    rim: Vec<u32>,
}

/// All contacts of a model.
pub(super) struct Touching {
    plans: Vec<ContactPlan>,
    nodes: Vec<Node>,
    /// Contact and node with what is added to the overlap of the places
    /// themselves, so that the faces begin as the contact says.
    begun: BTreeMap<(usize, usize), f64>,
    /// By contact and node: [`Node::over`].
    overs: BTreeMap<(usize, usize), f64>,
    /// The part of these overlaps that does not press yet.
    held: Cell<f64>,
    ways: Ways,
}

type Motion = (f64, [f64; 2]);

/// How far the faces overlap at a node by the places alone.
fn drawn(node: &Node, places: &[f64]) -> f64 {
    let terms = node.terms[0].iter();
    terms.map(|&(i, w)| w * places[i as usize]).sum()
}

impl Node {
    /// The direction a motion along line `k` stands for: that of the node
    /// itself.
    fn axis(&self, k: usize) -> [f64; 3] {
        let first = 3 * self.number as u32;
        let mut out = [0.0; 3];
        for &(i, w) in &self.terms[k] {
            if (first..first + 3).contains(&i) {
                out[(i - first) as usize] += w;
            }
        }
        let size = out.iter().map(|x| x * x).sum::<f64>().sqrt();
        out.map(|x| x / size.max(f64::MIN_POSITIVE))
    }
}

impl Touching {
    /// The faces before any load; `places` are those of the nodes by freedom.
    pub fn new(plans: Vec<ContactPlan>, places: &[f64]) -> Touching {
        let mut out = Touching::of(plans);
        let began = |n: &Node| ((n.contact, n.number), -n.gap - drawn(n, places));
        out.begun = out.nodes.iter().map(began).collect();
        for n in &mut out.nodes {
            n.over = (-n.gap).max(0.0);
        }
        let over = |n: &Node| ((n.contact, n.number), n.over);
        out.overs = out.nodes.iter().map(over).collect();
        out
    }

    /// The faces met again on moved bodies.
    /// `places` without load, `u` the displacements since.
    pub fn again(plans: Vec<ContactPlan>, first: &Touching, places: &[f64], u: &[f64]) -> Touching {
        let mut out = Touching::of(plans);
        out.begun.clone_from(&first.begun);
        out.overs.clone_from(&first.overs);
        out.held.set(first.held.get());
        for n in &mut out.nodes {
            let more = first.begun.get(&(n.contact, n.number)).unwrap_or(&0.0);
            n.gap = -drawn(n, places) - more;
            let over = first.overs.get(&(n.contact, n.number));
            n.over = over.copied().unwrap_or(0.0);
            n.met = Self::motion(n, u).1;
        }
        out
    }

    fn of(plans: Vec<ContactPlan>) -> Touching {
        let node = |contact: usize, plan: &ContactPlan| {
            let springs = Springs {
                across: SOFT * plan.springs.across,
                along: SOFT * plan.springs.along,
            };
            (plan.nodes.iter())
                .map(|n| Node {
                    contact,
                    number: n.node,
                    area: n.area,
                    gap: n.gap,
                    over: 0.0,
                    springs,
                    terms: [0, 1, 2].map(|direction| {
                        let of = |(at, w): &(usize, [[f64; 3]; 3])| {
                            let (at, w) = (3 * *at as u32, w[direction]);
                            [0, 1, 2].map(|k| (at + k as u32, w[k]))
                        };
                        n.weights.iter().flat_map(of).collect()
                    }),
                    met: [0.0; 2],
                })
                .collect::<Vec<_>>()
        };
        let nodes: Vec<Node> = (plans.iter().enumerate())
            .flat_map(|(i, p)| node(i, p))
            .collect();
        Touching {
            ways: Ways::of(&plans, &nodes),
            plans,
            nodes,
            begun: BTreeMap::new(),
            overs: BTreeMap::new(),
            held: Cell::new(0.0),
        }
    }

    /// The overlaps the faces were drawn or set with press by the part `eased`
    /// from now on: 1 is all of it.
    pub fn ease(&self, eased: f64) {
        self.held.set(1.0 - eased);
    }

    /// Overlap and sliding as they press.
    fn acting(&self, node: &Node, u: &[f64]) -> Motion {
        let (overlap, slip) = Self::motion(node, u);
        (overlap - self.held.get() * node.over, slip)
    }

    /// How near parts of a body may have come to each other since the faces were
    /// met at `at` (empty: without load), as a part of the way they surely had.
    /// More than 1: they may have gone through each other.
    pub fn neared(&self, u: &[f64], at: &[f64]) -> f64 {
        let mut most = 0.0f64;
        for plan in &self.plans {
            let Some(own) = &plan.own else { continue };
            let nodes: BTreeSet<u32> = own.skin.facets().iter().flatten().copied().collect();
            let way = |n: &u32| -> [f64; 3] {
                let i = 3 * *n as usize;
                std::array::from_fn(|k| u[i + k] - at.get(i + k).copied().unwrap_or(0.0))
            };
            // The body as a whole comes no nearer to itself.
            let mut mean = [0.0; 3];
            for w in nodes.iter().map(way) {
                (0..3).for_each(|k| mean[k] += w[k] / nodes.len() as f64);
            }
            let off = |n: &u32| {
                let w = way(n);
                (0..3).map(|k| (w[k] - mean[k]).powi(2)).sum::<f64>()
            };
            let far = nodes.iter().map(off).fold(0.0, kangal_field::larger).sqrt();
            most = kangal_field::larger(most, 2.0 * far / own.room);
        }
        most
    }

    pub fn plans(&self) -> &[ContactPlan] {
        &self.plans
    }

    /// What the nodes of `old` remember, on the nodes met now: pressure by
    /// node, friction as the vector it is. Sliding counts from `u`; with
    /// `going_on` what slid in the last step still does, by the same way.
    pub fn carry(&self, old: &Touching, past: &mut Past, u: &[f64], going_on: bool) {
        let slid: BTreeSet<(usize, usize)> = (old.nodes.iter().zip(&past.slides))
            .filter(|(_, slid)| **slid)
            .map(|(n, _)| (n.contact, n.number))
            .collect();
        let known = &past.touches;
        let before: BTreeMap<(usize, usize), (&Node, &NodeMemory)> = (old.nodes.iter())
            .zip(known)
            .map(|(n, m)| ((n.contact, n.number), (n, m)))
            .collect();
        let of = |n: &Node| {
            let Some((was, m)) = before.get(&(n.contact, n.number)) else {
                return NodeMemory {
                    anchor: Self::motion(n, u).1,
                    ..NodeMemory::default()
                };
            };
            let axes = |n: &Node| [n.axis(1), n.axis(2)];
            let (from, to) = (axes(was), axes(n));
            let turned = |v: [f64; 2]| -> [f64; 2] {
                let whole: [f64; 3] =
                    std::array::from_fn(|k| v[0] * from[0][k] + v[1] * from[1][k]);
                to.map(|t| (0..3).map(|k| t[k] * whole[k]).sum())
            };
            let mut anchor = Self::motion(n, u).1;
            if going_on && slid.contains(&(n.contact, n.number)) {
                let now = Self::motion(was, u).1;
                let way = turned([now[0] - was.met[0], now[1] - was.met[1]]);
                anchor = [anchor[0] - way[0], anchor[1] - way[1]];
            }
            NodeMemory {
                friction: turned(m.friction),
                anchor,
                still: going_on,
                ..**m
            }
        };
        let touches = self.nodes.iter().map(of).collect();
        let slides = |n: &Node| slid.contains(&(n.contact, n.number));
        past.slides = self.nodes.iter().map(slides).collect();
        past.touches = touches;
    }

    /// [`Touching::carry`] where contacts have come or gone since `old`: those
    /// that came begin untouched, as the bodies stand at `u`.
    pub fn take_over(&self, old: &Touching, past: &mut Past, u: &[f64]) {
        self.carry(old, past, u, false);
        let new = self.untouched();
        for ((n, known), new) in self.nodes.iter().zip(&mut past.touches).zip(new) {
            if old.plans.get(n.contact).is_none_or(|p| p.nodes.is_empty()) {
                *known = NodeMemory {
                    anchor: known.anchor,
                    ..new
                };
            }
        }
    }

    /// The largest angle between the directions across the faces now and in
    /// `old`, at nodes that are in both.
    pub fn turned(&self, old: &Touching) -> f64 {
        let was: BTreeMap<(usize, usize), &Node> = (old.nodes.iter())
            .map(|n| ((n.contact, n.number), n))
            .collect();
        let angle = |n: &Node| {
            let (a, b) = (n.axis(0), was.get(&(n.contact, n.number))?.axis(0));
            let off = (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt();
            Some(2.0 * (0.5 * off).min(1.0).asin())
        };
        self.nodes.iter().filter_map(angle).fold(0.0, f64::max)
    }

    /// How far the nodes that press have slid since the faces were met, the
    /// furthest one, in distances between two nodes. The pairs are those of
    /// that moment: a push goes to where the other face was met.
    pub fn slid(&self, u: &[f64], known: &[NodeMemory]) -> f64 {
        let mut furthest = 0.0f64;
        for (i, _) in self.plans.iter().enumerate() {
            let own = || self.nodes.iter().zip(known).filter(|n| n.0.contact == i);
            let area: f64 = own().map(|(n, _)| n.area).sum();
            let apart = (area / own().count().max(1) as f64).sqrt();
            for (n, _) in own().filter(|(_, m)| m.pressure > 0.0) {
                let slip = Self::motion(n, u).1;
                let way = (slip[0] - n.met[0]).hypot(slip[1] - n.met[1]);
                furthest = furthest.max(way / apart.max(f64::MIN_POSITIVE));
            }
        }
        furthest
    }

    /// The freedoms that meet at each node.
    pub fn groups(&self) -> impl Iterator<Item = Vec<u32>> + '_ {
        (self.nodes.iter()).map(|n| n.terms[0].iter().map(|t| t.0).collect())
    }

    /// Nothing can touch as the bodies stand.
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// There are no contacts at all.
    pub fn is_empty_for_good(&self) -> bool {
        self.plans.is_empty()
    }

    /// What the nodes know before anything happened: what touches holds.
    pub fn untouched(&self) -> Vec<NodeMemory> {
        let of = |n: &Node| NodeMemory {
            bound: match self.plans[n.contact].law {
                ContactLaw::Smooth | ContactLaw::Glued(_) => 0.0,
                _ if n.gap <= 0.0 => f64::INFINITY,
                _ => 0.0,
            },
            bond: match self.plans[n.contact].law {
                ContactLaw::Glued(glue) => Some(Bond::new(glue)),
                _ => None,
            },
            ..NodeMemory::default()
        };
        self.nodes.iter().map(of).collect()
    }

    fn motion(node: &Node, u: &[f64]) -> Motion {
        let along =
            |terms: &[(u32, f64)]| (terms.iter()).map(|&(i, w)| w * u[i as usize]).sum::<f64>();
        let [a, b, c] = &node.terms;
        (along(a) - node.gap, [along(b), along(c)])
    }

    /// Adds the forces of the faces on the nodes to `out` and hands their
    /// stiffness to `add`.
    pub fn push(
        &self,
        u: &[f64],
        known: &[NodeMemory],
        out: &mut [f64],
        add: &mut dyn FnMut(Square),
    ) {
        for (node, known) in self.nodes.iter().zip(known) {
            let (overlap, slip) = self.acting(node, u);
            let r = respond(node.springs, known, overlap, slip);
            let forces = [r.pressure + known.fluid, r.friction[0], r.friction[1]];
            for (terms, f) in node.terms.iter().zip(forces) {
                if f != 0.0 {
                    for &(i, w) in terms {
                        out[i as usize] -= node.area * f * w;
                    }
                }
            }
            if r.stiffness[0] != 0.0 {
                add(Square {
                    terms: node.terms[0].clone(),
                    factor: node.area * r.stiffness[0],
                });
            }
            for (k, [a, b]) in main_directions(&r) {
                let both = node.terms[1].iter().zip(&node.terms[2]);
                add(Square {
                    terms: both.map(|(x, y)| (x.0, a * x.1 + b * y.1)).collect(),
                    factor: node.area * k,
                });
            }
        }
    }

    /// Takes pressure and friction at `u` over into the multipliers. `true`
    /// when they were right already.
    pub fn remember(&self, u: &[f64], known: &mut [NodeMemory], round: usize) -> bool {
        let answers = self.answers(u, known);
        let largest = (answers.iter()).fold(0.0f64, |m, (r, _)| m.max(r.pressure));
        let mut change = 0.0f64;
        for ((node, known), (r, (_, slip))) in self.nodes.iter().zip(known).zip(&answers) {
            // The layer is elastic: no multiplier.
            if r.bonded {
                continue;
            }
            let mut worn = 0.0;
            if let Some(wear) = &self.plans[node.contact].wear {
                let soft = wear.whole() * known.rubbed(node.springs.along, *slip);
                // As a pressure that the same depth would make.
                let across = node.springs.across;
                worn = across * r.pressure * (soft - known.soft).abs() / (1.0 + across * soft);
                known.soft = soft;
            }
            let asked = self.plans[node.contact].bound(r.pressure);
            let both = asked.is_finite() && known.bound.is_finite();
            let friction = r.friction[0].hypot(r.friction[1]);
            // A bound that is not reached does not count.
            let off = if !(r.slides || known.bound <= 0.0) {
                (friction - asked).max(0.0)
            } else if both {
                (asked - known.bound).abs()
            } else {
                r.pressure
            };
            let turned = [0, 1].map(|k| r.friction[k] - known.friction[k]);
            let pressed = (r.pressure - known.pressure).abs();
            change =
                kangal_field::largest([change, pressed, turned[0].hypot(turned[1]), off, worn]);
            known.pressure = r.pressure;
            known.friction = r.friction;
            known.bound = if both && round >= CAREFUL {
                0.5 * (asked + known.bound)
            } else {
                asked
            };
        }
        change <= SETTLED * largest
    }

    /// Lets glue go where `u` leads it too far; `true` when some did.
    pub fn peel(&self, u: &[f64], known: &mut [NodeMemory]) -> bool {
        let led: Vec<_> = (self.nodes.iter().zip(&*known))
            .map(|(n, m)| (m.bond, self.acting(n, u)))
            .collect();
        let given = weakened(&led, GROWN);
        for &(i, _, now) in &given {
            let known = &mut known[i];
            known.let_go(now, led[i].1 .1);
        }
        !given.is_empty()
    }

    /// What became of the glue of contact `contact`.
    fn bonding(&self, contact: usize, u: &[f64], known: &[NodeMemory]) -> Option<Bonding> {
        let ContactLaw::Glued(_) = self.plans[contact].law else {
            return None;
        };
        let mut out = Bonding {
            holds: 0.0,
            gone: 0.0,
            used: 0.0,
        };
        let own = self.nodes.iter().zip(known);
        for (node, known) in own.filter(|n| n.0.contact == contact) {
            match &known.bond {
                Some(bond) => {
                    let (overlap, slip) = self.acting(node, u);
                    out.holds += node.area;
                    out.used = out.used.max(bond.glue.used(overlap, slip).min(1.0));
                }
                None => out.gone += node.area,
            }
        }
        Some(out)
    }

    /// The friction of the next step counts from `u`. Tells which nodes slid
    /// in this one, which is not to be seen afterwards.
    pub fn anchor(&self, u: &[f64], known: &mut [NodeMemory]) -> Vec<bool> {
        let answers = self.answers(u, known);
        (known.iter_mut().zip(answers).zip(&self.nodes))
            .map(|((known, (r, motion)), node)| {
                let plan = &self.plans[node.contact];
                if let Some(wear) = &plan.wear {
                    let mut shares = wear.shares();
                    if !plan.first_follows {
                        shares.swap(0, 1);
                    }
                    for (worn, share) in known.worn.iter_mut().zip(shares) {
                        *worn += share * known.soft * r.pressure;
                    }
                    (known.soft, known.still) = (0.0, false);
                }
                known.anchor = motion.1;
                r.slides
            })
            .collect()
    }

    fn answers(&self, u: &[f64], known: &[NodeMemory]) -> Vec<(Response, Motion)> {
        let both = self.nodes.iter().zip(known);
        both.map(|(node, known)| {
            let motion = self.acting(node, u);
            let r = respond(node.springs, known, motion.0, motion.1);
            // What is worn off is a gap like any other.
            (r, (motion.0 - known.worn[0] - known.worn[1], motion.1))
        })
        .collect()
    }

    /// How the contacts stand at `u`. The force is that on the first face.
    pub fn stands(&self, u: &[f64], past: &Past, first_nodes: &[usize]) -> Vec<ContactState> {
        let mut answers = self.answers(u, &past.touches);
        for ((r, _), slid) in answers.iter_mut().zip(&past.slides) {
            r.slides |= slid;
        }
        let mut from = 0;
        let mut out = Vec::with_capacity(self.plans.len());
        let first = |number: usize| self.nodes.partition_point(|n| n.contact < number);
        for (number, plan) in self.plans.iter().enumerate() {
            let own = outcome(plan, &answers[from..from + plan.nodes.len()]);
            from += plan.nodes.len();
            let body = |n: usize| first_nodes.partition_point(|&f| f <= n);
            let side = plan.nodes.first().map_or(0, |n| body(n.node));
            let mut force = [0.0; 3];
            let follower = &plan.interface.sides[usize::from(!plan.first_follows)];
            for (n, f) in &own.forces {
                // Both sides of a body with itself have its number.
                let is_own = match plan.own {
                    Some(_) => follower.nodes.contains_key(n),
                    None => body(*n) == side,
                };
                if is_own {
                    (0..3).for_each(|k| force[k] += f[k]);
                }
            }
            if !plan.first_follows {
                force = force.map(|f| -f);
            }
            out.push(ContactState {
                name: plan.name.clone(),
                pressure: own.pressure.into_iter().collect(),
                force,
                area: own.area,
                gap: own.gap,
                standing: own.standing,
                bonding: self.bonding(number, u, &past.touches),
                worn: self.worn(number, first(number), &past.touches),
                entered: self.entered(number, first(number), &past.touches),
            });
        }
        out
    }
}

impl Ways {
    fn of(plans: &[ContactPlan], nodes: &[Node]) -> Ways {
        let mut out = Ways::default();
        if plans.iter().all(|p| p.fluid.is_none()) {
            return out;
        }
        out.beside = vec![Vec::new(); nodes.len()];
        out.at = vec![Vec::new(); nodes.len()];
        out.rim = vec![0; nodes.len()];
        let mut lines = 0;
        for (number, plan) in plans.iter().enumerate() {
            let Some(fluid) = &plan.fluid else { continue };
            let first = nodes.partition_point(|n| n.contact < number);
            let own = &nodes[first..first + plan.nodes.len()];
            let place: BTreeMap<usize, u32> = (own.iter().zip(first as u32..))
                .map(|(n, i)| (n.number, i))
                .collect();
            for (n, at) in own.iter().zip(&mut out.at[first..]) {
                let touched = |nodes: &BTreeSet<usize>| {
                    (n.terms[0].iter())
                        .any(|(i, w)| *w != 0.0 && nodes.contains(&(*i as usize / 3)))
                };
                let all = (0u32..).zip(&fluid.sources);
                at.extend(all.filter(|(_, s)| touched(&s.2)).map(|(i, _)| i));
            }
            let mut sides: BTreeMap<[u32; 2], usize> = BTreeMap::new();
            for facet in &plan.facets {
                let face: Vec<u32> = facet.iter().filter_map(|n| place.get(n).copied()).collect();
                for a in &face {
                    let others = face.iter().filter(|b| *b != a);
                    out.beside[*a as usize].extend(others);
                }
                // Of element faces that lie on the other face with all nodes.
                if face.len() < facet.len() {
                    continue;
                }
                let corners = face_corners(face.len());
                for i in 0..corners {
                    let (a, b) = (face[i], face[(i + 1) % corners]);
                    *sides.entry([a.min(b), a.max(b)]).or_default() += 1;
                }
            }
            let rim: Vec<[u32; 2]> = (sides.into_iter())
                .filter(|(_, count)| *count == 1)
                .map(|(side, _)| side)
                .collect();
            lines = out.lines_of(&rim, lines);
        }
        out.beside.iter_mut().for_each(|b| {
            b.sort_unstable();
            b.dedup();
        });
        out
    }

    /// Numbers the closed lines the sides `rim` make, from `last + 1` on; gives the
    /// last number used.
    fn lines_of(&mut self, rim: &[[u32; 2]], mut last: u32) -> u32 {
        let mut next: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
        for [a, b] in rim {
            next.entry(*a).or_default().push(*b);
            next.entry(*b).or_default().push(*a);
        }
        for start in next.keys() {
            if self.rim[*start as usize] != 0 {
                continue;
            }
            last += 1;
            let mut open = vec![*start];
            while let Some(n) = open.pop() {
                if std::mem::replace(&mut self.rim[n as usize], last) == 0 {
                    let more = next[&n].iter().copied();
                    open.extend(more.filter(|m| self.rim[*m as usize] == 0));
                }
            }
        }
        last
    }
}

impl Touching {
    /// The pressures of the fluids under the factors `loads` of the load sets. A
    /// node dries where the faces press on it, beside the fluid, as hard as would
    /// have kept it out: a little later than it might, but never to and fro.
    pub fn flood(&self, known: &mut [NodeMemory], loads: &[f64]) {
        for (node, known) in self.nodes.iter().zip(known) {
            let Some(fluid) = &self.plans[node.contact].fluid else {
                continue;
            };
            let Some(source) = known.wet else { continue };
            let now = fluid.pressure(source, loads);
            if now <= 0.0 || known.pressure >= fluid.factor * now {
                (known.wet, known.fluid) = (None, 0.0);
            } else {
                known.fluid = now;
            }
        }
    }

    /// Lets the fluids go from where they are to all places beside that are pressed
    /// too little; `true` when one went on.
    pub fn enter(&self, known: &mut [NodeMemory], loads: &[f64]) -> bool {
        if self.ways.at.is_empty() {
            return false;
        }
        let mut went = false;
        let fluid = |n: usize| self.plans[self.nodes[n].contact].fluid.as_ref();
        let opens = |n: usize, source: u32, known: &[NodeMemory]| {
            let fluid = fluid(n)?;
            let now = fluid.pressure(source, loads);
            let free = known[n].wet.is_none() && known[n].bond.is_none();
            (free && now > 0.0 && known[n].pressure < fluid.factor * now).then_some(now)
        };
        let mut open: Vec<(usize, u32)> = Vec::new();
        for (n, at) in self.ways.at.iter().enumerate() {
            // The largest one that stands there.
            let own = at.iter().filter_map(|s| Some((opens(n, *s, known)?, *s)));
            if let Some((now, source)) = own.max_by(|a, b| a.0.total_cmp(&b.0)) {
                (known[n].wet, known[n].fluid) = (Some(source), now);
                went = true;
            }
        }
        open.extend((0..known.len()).filter_map(|n| Some((n, known[n].wet?))));
        while let Some((n, source)) = open.pop() {
            for &m in &self.ways.beside[n] {
                let m = m as usize;
                if let Some(now) = opens(m, source, known) {
                    (known[m].wet, known[m].fluid) = (Some(source), now);
                    open.push((m, source));
                    went = true;
                }
            }
        }
        went
    }

    fn of_contact<'t>(
        &'t self,
        contact: usize,
        first: usize,
        known: &'t [NodeMemory],
    ) -> impl Iterator<Item = (usize, &'t Node, &'t NodeMemory)> + 't {
        let own = first..first + self.plans[contact].nodes.len();
        let nodes = self.nodes[own.clone()].iter().zip(&known[own.clone()]);
        own.zip(nodes).map(|(n, (node, known))| (n, node, known))
    }

    fn worn(&self, contact: usize, first: usize, known: &[NodeMemory]) -> Option<Worn> {
        let plan = &self.plans[contact];
        plan.wear?;
        let mut out = Worn::default();
        let mut area = 0.0;
        for (_, node, known) in self.of_contact(contact, first, known) {
            let mut both = known.worn;
            out.nodes.push((node.number, both[0] + both[1]));
            if !plan.first_follows {
                both.swap(0, 1);
            }
            for (k, worn) in both.into_iter().enumerate() {
                out.depth[k] = kangal_field::larger(out.depth[k], worn);
                out.volume[k] += node.area * worn;
            }
            area += node.area;
        }
        let apart = (area / plan.nodes.len().max(1) as f64).sqrt();
        out.part = out.depth[0].max(out.depth[1]) / apart.max(f64::MIN_POSITIVE);
        Some(out)
    }

    fn entered(&self, contact: usize, first: usize, known: &[NodeMemory]) -> Option<Entered> {
        self.plans[contact].fluid.as_ref()?;
        let mut out = Entered::default();
        let mut elsewhere = false;
        // The lines round the joint the fluid stands at.
        let own = || self.of_contact(contact, first, known);
        let begins: BTreeSet<(u32, u32)> = own()
            .flat_map(|(n, ..)| self.ways.at[n].iter().map(move |s| (self.ways.rim[n], *s)))
            .collect();
        out.through = own().next().is_some();
        for (n, node, known) in own() {
            let Some(source) = known.wet else {
                out.through = false;
                continue;
            };
            out.area += node.area;
            out.force += node.area * known.fluid;
            let rim = self.ways.rim[n];
            elsewhere |= rim != 0 && !begins.contains(&(rim, source));
            elsewhere |= self.ways.at[n].iter().any(|s| *s != source);
        }
        out.through |= elsewhere;
        Some(out)
    }
}

/// The stiffness along the faces as two springs in directions of their own.
fn main_directions(r: &Response) -> impl Iterator<Item = (f64, [f64; 2])> {
    let [_, a, b, c] = r.stiffness;
    let turn = 0.5 * (2.0 * b).atan2(a - c);
    let (sin, cos) = turn.sin_cos();
    let one = a * cos * cos + 2.0 * b * sin * cos + c * sin * sin;
    let two = a + c - one;
    [(one, [cos, sin]), (two, [-sin, cos])]
        .into_iter()
        .filter(|(k, _)| *k > 0.0)
}
