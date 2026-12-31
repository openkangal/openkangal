// SPDX-License-Identifier: AGPL-3.0-or-later
//! Finds what touches: rounds of Newton steps on a convex problem (the most
//! friction each node can have is fixed during a round), each followed by an
//! exact line search, so a round cannot run in circles. Between the rounds
//! pressure and friction are taken over into the multipliers. How the
//! bodies answer is told by `bodies.rs`; at the end of the steps all unknowns
//! follow, and what rounding left out of balance is solved for again. Design:
//! `docs/design/mesh-connections.md`, "Contact".

use super::bodies::{add, size, spread, Bodies, Step};
use super::bond::{weakened, Bond, Bonding};
use super::law::{respond, Memory, Response};
use super::lines::{Line, Lines};
use super::plan::{ContactNode, ContactPlan};
use super::ContactLaw;
use crate::coupling::error::CouplingError;
use kangal_linsolve::SolveError;

/// The most steps of one phase of the loads.
const STEPS: usize = 300;
/// The most rounds.
const ROUNDS: usize = 60;
/// From this round on the bound of the friction moves by halves.
const CAREFUL: usize = 10;
/// From this round on a node of rough faces that parted stays without
/// friction. Else a node at the edge of what touches can part because it is
/// held, and touch again because it is not.
const PARTED: usize = 3;
/// The springs across and along the faces in each round, as parts of their
/// full stiffness; the last ones stay. Soft ones find what touches and what
/// slides in few steps, stiff ones then settle in few rounds.
const SPRINGS: [[f64; 2]; 7] = [
    [0.01, 0.0005],
    [0.1, 0.005],
    [1.0, 0.05],
    [1.0, 0.1],
    [1.0, 0.25],
    [1.0, 0.5],
    [1.0, 1.0],
];
/// The rounds that must have passed before the state can be the last.
const SOFT: usize = 2;
/// Largest change of a pressure in the last round, as a part of the largest
/// pressure.
const SETTLED: f64 = 1e-4;
/// Forces left over in the last step of a round, relative.
const BALANCED: f64 = 1e-8;
/// How often what rounding left is solved for before that counts as failed.
const CORRECTIONS: usize = 8;
/// The most rounds in which glue gives way, besides the others.
const PEELING: usize = 400;

/// One phase of the loads: tightening the bolts, or everything.
pub(crate) struct Phase {
    /// The forces on the unknowns.
    pub load: Vec<f64>,
    /// The size of those that act from outside. What enforced displacements
    /// ask for is not in it: it is large also where nothing resists, and
    /// what is left over would pass for little beside it.
    pub acting: f64,
    /// Do the enforced displacements act?
    pub enforced: bool,
    /// Do the bolts with a preload have their tension, whatever their
    /// length?
    pub loose: bool,
}

pub(crate) struct Settler<'a> {
    plans: &'a [ContactPlan],
    /// The contact of each node.
    contact_of: Vec<usize>,
    bodies: Box<dyn Bodies + 'a>,
    memory: Vec<Memory>,
    /// The nodes at the end of the last round, in balance with the loads.
    ended: Vec<(Response, Motion)>,
    /// The unknowns.
    pub q: Vec<f64>,
    pub steps: usize,
    /// The part of the springs that acts in this round.
    part: [f64; 2],
}

/// Overlap and sliding of a node.
type Motion = (f64, [f64; 2]);

/// The steps between two looks at the whole bodies.
struct Small {
    /// The nodes at `Settler::q`, and the forces there along the lines.
    origin: Vec<Motion>,
    before: Vec<f64>,
    /// As in [`Phase::acting`].
    acting: f64,
}

impl<'a> Settler<'a> {
    pub fn new(plans: &'a [ContactPlan], bodies: Box<dyn Bodies + 'a>) -> Self {
        let nodes = || {
            plans
                .iter()
                .enumerate()
                .flat_map(|(i, p)| p.nodes.iter().map(move |n| (i, n)))
        };
        let first = |(i, n): (usize, &ContactNode)| Memory {
            // Whatever touches sticks in the first round.
            bound: match plans[i].law {
                ContactLaw::Smooth | ContactLaw::Glued(_) => 0.0,
                _ if n.gap <= 0.0 => f64::INFINITY,
                _ => 0.0,
            },
            bond: match plans[i].law {
                ContactLaw::Glued(glue) => Some(Bond::new(glue)),
                _ => None,
            },
            ..Memory::default()
        };
        Settler {
            plans,
            contact_of: nodes().map(|n| n.0).collect(),
            memory: nodes().map(first).collect(),
            ended: Vec::new(),
            q: vec![0.0; bodies.size()],
            bodies,
            steps: 0,
            part: [1.0; 2],
        }
    }

    /// Follows the loads to the end of `phase`. `step` is told the number of
    /// each step; `false` ends the computation.
    pub fn run(
        &mut self,
        phase: &Phase,
        step: &mut dyn FnMut(usize) -> bool,
    ) -> Result<(), CouplingError> {
        let mut last = self.steps + STEPS;
        let (mut round, mut corrected, mut restless, mut peeled) = (0, 0, 0, 0);
        self.part = SPRINGS[0];
        self.bodies.begin(phase.loose)?;
        let mut small = self.place(phase)?;
        while round < ROUNDS {
            self.part = SPRINGS[round.min(SPRINGS.len() - 1)];
            while !self.advance(&small)? {
                self.steps += 1;
                if !step(self.steps) {
                    return Err(SolveError::Stopped.into());
                }
                if self.steps >= last {
                    return Err(self.unsettled(restless));
                }
            }
            let motions = self.motions(&small);
            self.ended = self.responses(motions);
            let before = self.memory.clone();
            let (change, at) = self.remember(round);
            if !(change <= SETTLED && round >= SOFT) {
                restless = at;
                round += 1;
                continue;
            }
            if let Some(at) = self.peel() {
                (restless, peeled) = (at, peeled + 1);
                if peeled > PEELING {
                    return Err(self.unsettled(restless));
                }
                (last, round) = (self.steps + STEPS, SOFT);
                continue;
            }
            // The bodies follow; the state is the last when they are in
            // balance with it as it was in this round.
            self.memory = before;
            self.follow(&small)?;
            self.ended = self.responses(self.motions_at(&self.q, phase.enforced));
            if self.in_balance(phase) {
                self.remember(round);
                self.anchor();
                return Ok(());
            }
            corrected += 1;
            if corrected > CORRECTIONS {
                return Err(SolveError::NoConvergence(change).into());
            }
            small = self.place(phase)?;
        }
        Err(self.unsettled(restless))
    }

    /// Begins steps at the unknowns as they are.
    fn place(&mut self, phase: &Phase) -> Result<Small, SolveError> {
        let origin = self.motions_at(&self.q, phase.enforced);
        let responses = self.responses(origin.clone());
        let before = self.forces(&responses);
        let left = self.left_over(phase, &responses).0;
        self.bodies.place(left)?;
        Ok(Small {
            origin,
            before,
            acting: phase.acting,
        })
    }

    /// Moves the unknowns as the contacts moved.
    fn follow(&mut self, small: &Small) -> Result<(), SolveError> {
        let now = self.forces(&self.ended);
        let change: Vec<f64> = small.before.iter().zip(&now).map(|(a, b)| a - b).collect();
        add(&mut self.q, 1.0, &self.bodies.follow(&change)?);
        Ok(())
    }

    /// The forces on the unknowns that are not in balance, and what they may
    /// be for rounding and tolerance.
    fn left_over(&self, phase: &Phase, responses: &[(Response, Motion)]) -> (Vec<f64>, f64) {
        let contact = self.spread(&self.forces(responses));
        let inner = self.bodies.product(&self.q);
        let left: Vec<f64> = (phase.load.iter().zip(&contact).zip(&inner))
            .map(|((f, c), k)| f - c - k)
            .collect();
        let scale = phase.acting.max(size(&contact));
        // Of a body that moves far on weak springs, large forces cancel.
        let rounding =
            f64::EPSILON * (4.0 * (left.len() as f64).sqrt()) * self.bodies.magnitude(&self.q);
        (left, (BALANCED * scale).max(rounding))
    }

    fn in_balance(&self, phase: &Phase) -> bool {
        let (left, allowed) = self.left_over(phase, &self.ended);
        // A little more than the steps leave.
        size(&left) <= 2.0 * allowed
    }

    /// The state of each node at the end of the last phase, with its overlap
    /// and sliding.
    pub fn ended(&self) -> &[(Response, Motion)] {
        &self.ended
    }

    fn responses(&self, motions: Vec<Motion>) -> Vec<(Response, Motion)> {
        let all = self.memory.iter().enumerate().zip(motions);
        all.map(|((i, m), motion)| (respond(self.springs(i), m, motion.0, motion.1), motion))
            .collect()
    }

    fn unsettled(&self, node: usize) -> CouplingError {
        let contact = self
            .contact_of
            .get(node)
            .map(|c| self.plans[*c].name.clone());
        CouplingError::NotSettled {
            contact: contact.unwrap_or_default(),
            steps: self.steps,
        }
    }

    fn springs(&self, node: usize) -> super::law::Springs {
        let full = self.plans[self.contact_of[node]].springs;
        super::law::Springs {
            across: self.part[0] * full.across,
            along: self.part[1] * full.along,
        }
    }

    /// The motions of the nodes at the unknowns `q`.
    fn motions_at(&self, q: &[f64], enforced: bool) -> Vec<Motion> {
        let share = if enforced { 1.0 } else { 0.0 };
        let gaps = self
            .plans
            .iter()
            .flat_map(|p| p.nodes.iter().map(|n| n.gap));
        let value = |l: &Line| l.of(q) + share * l.constant;
        let motion = |(l, gap): (&Lines, f64)| {
            let slip = l.along.as_ref().map(|a| [value(&a[0]), value(&a[1])]);
            (value(&l.across) - gap, slip.unwrap_or_default())
        };
        self.bodies.nodes().iter().zip(gaps).map(motion).collect()
    }

    /// The motions of the nodes after the steps so far.
    fn motions(&self, small: &Small) -> Vec<Motion> {
        let by = self.by_node(self.bodies.moved());
        let both = small.origin.iter().zip(by);
        both.map(|(at, by)| moved(at, &by, 1.0)).collect()
    }

    /// Values of the lines as motions of the nodes.
    fn by_node(&self, lines: &[f64]) -> Vec<Motion> {
        let of = self.bodies.first().windows(2).map(|w| &lines[w[0]..w[1]]);
        of.map(|own| {
            (
                own[0],
                if own.len() == 3 {
                    [own[1], own[2]]
                } else {
                    [0.0; 2]
                },
            )
        })
        .collect()
    }

    /// The forces of the contacts along the lines.
    fn forces(&self, responses: &[(Response, Motion)]) -> Vec<f64> {
        let mut out = Vec::with_capacity(self.bodies.moved().len());
        for (l, (r, _)) in self.bodies.nodes().iter().zip(responses) {
            out.push(l.area * r.pressure);
            if l.along.is_some() {
                out.extend(r.friction.map(|f| l.area * f));
            }
        }
        out
    }

    /// Forces along the lines as forces on the unknowns.
    fn spread(&self, forces: &[f64]) -> Vec<f64> {
        let mut out = vec![0.0; self.q.len()];
        spread(self.bodies.nodes(), self.bodies.first(), forces, &mut out);
        out
    }

    /// One Newton step; `true` when the forces were in balance already.
    fn advance(&mut self, small: &Small) -> Result<bool, CouplingError> {
        let motions = self.motions(small);
        let responses = self.responses(motions);
        let contact = self.forces(&responses);
        let change = small.before.iter().zip(&contact).map(|(a, b)| a - b);
        let change: Vec<f64> = change.collect();
        let over = self.bodies.left(&change);
        // All forces of the nodes are in it, so one that is no number is too.
        if !over.is_finite() {
            return Err(SolveError::NoConvergence(over).into());
        }
        if over <= BALANCED * small.acting.max(size(&self.spread(&contact)))
            || over <= self.bodies.rounding()
        {
            return Ok(true);
        }
        let stiffness = responses.iter().map(|r| r.0.stiffness).collect();
        let step = self.bodies.step(stiffness)?;
        let part = self.line_search(&responses, &step);
        self.bodies.take(&step, part);
        Ok(false)
    }

    /// The part of the `step` that takes the energy to its least value
    /// along it, at most the whole step.
    fn line_search(&self, now: &[(Response, Motion)], step: &Step) -> f64 {
        let (start, curve) = (-step.work, step.energy);
        let nodes = self.bodies.nodes();
        let moves = self.by_node(&step.motion);
        let slope = |part: f64| {
            let mut sum = start + part * curve;
            for (i, ((now, at), by)) in now.iter().zip(&moves).enumerate() {
                let (overlap, slip) = moved(at, by, part);
                let r = respond(self.springs(i), &self.memory[i], overlap, slip);
                let more = (r.pressure - now.pressure) * by.0
                    + (r.friction[0] - now.friction[0]) * by.1[0]
                    + (r.friction[1] - now.friction[1]) * by.1[1];
                sum += nodes[i].area * more;
            }
            sum
        };
        if slope(1.0) <= 1e-6 * start.abs() {
            return 1.0;
        }
        let (mut low, mut high) = (0.0, 1.0);
        for _ in 0..50 {
            let middle = 0.5 * (low + high);
            if slope(middle) <= 0.0 {
                low = middle;
            } else {
                high = middle;
            }
            if high - low <= 1e-6 * high {
                break;
            }
        }
        0.5 * (low + high)
    }

    /// Takes pressure and friction over into the multipliers. Gives the
    /// largest change against the largest pressure, and its node.
    fn remember(&mut self, round: usize) -> (f64, usize) {
        let largest = self.ended.iter().map(|r| r.0.pressure).fold(0.0, f64::max);
        let mut most = (0.0, 0);
        for (i, (r, _)) in self.ended.iter().enumerate() {
            // `max` would leave out what is no number.
            if !(r.pressure + r.friction[0] + r.friction[1]).is_finite() {
                return (f64::INFINITY, i);
            }
            // The layer is elastic: no multiplier.
            if r.bonded {
                continue;
            }
            let known = self.memory[i];
            let friction = r.friction[0].hypot(r.friction[1]);
            let plan = &self.plans[self.contact_of[i]];
            let asked = match plan.law {
                ContactLaw::Rough if known.bound <= 0.0 && round >= PARTED => 0.0,
                _ => plan.bound(r.pressure),
            };
            let both = asked.is_finite() && known.bound.is_finite();
            let bound = if both && round >= CAREFUL {
                0.5 * (asked + known.bound)
            } else {
                asked
            };
            // What the friction lacks or has too much; a bound that is not
            // reached does not count.
            let off = if !(r.slides || known.bound <= 0.0) {
                (friction - asked).max(0.0)
            } else if asked.is_finite() {
                (asked - known.bound).abs()
            } else {
                r.pressure
            };
            let turned = [0, 1].map(|k| r.friction[k] - known.friction[k]);
            let change = (r.pressure - known.pressure)
                .abs()
                .max(turned[0].hypot(turned[1]))
                .max(off);
            if change > most.0 {
                most = (change, i);
            }
            self.memory[i] = Memory {
                pressure: r.pressure,
                friction: r.friction,
                bound,
                ..known
            };
        }
        if largest > 0.0 {
            (most.0 / largest, most.1)
        } else {
            (0.0, most.1)
        }
    }

    /// Friction of the next phase counts from here.
    fn anchor(&mut self) {
        for (m, (_, motion)) in self.memory.iter_mut().zip(&self.ended) {
            m.anchor = motion.1;
        }
    }

    /// Lets the glue go where it was led too far. Gives the node where most
    /// of it went, or `None` when it stands as it is.
    fn peel(&mut self) -> Option<usize> {
        let led: Vec<_> = (self.memory.iter().zip(&self.ended))
            .map(|(m, (_, motion))| (m.bond, *motion))
            .collect();
        let mut most = None;
        for (i, before, now) in weakened(&led, SETTLED) {
            self.memory[i].let_go(now, led[i].1 .1);
            if most.is_none_or(|(_, grew)| now - before > grew) {
                most = Some((i, now - before));
            }
        }
        most.map(|m| m.0)
    }

    /// What became of the glue of each contact.
    pub fn bondings(&self) -> Vec<Option<Bonding>> {
        let glued = |p: &ContactPlan| matches!(p.law, ContactLaw::Glued(_));
        let none = Bonding {
            holds: 0.0,
            gone: 0.0,
            used: 0.0,
        };
        let mut out: Vec<Option<Bonding>> = (self.plans.iter())
            .map(|p| glued(p).then_some(none))
            .collect();
        let nodes = self.memory.iter().zip(&self.ended).zip(&self.contact_of);
        for (((memory, (_, motion)), &contact), lines) in nodes.zip(self.bodies.nodes()) {
            let Some(sum) = &mut out[contact] else {
                continue;
            };
            match &memory.bond {
                Some(bond) => {
                    sum.holds += lines.area;
                    sum.used = sum.used.max(bond.glue.used(motion.0, motion.1).min(1.0));
                }
                None => sum.gone += lines.area,
            }
        }
        out
    }
}

fn moved(at: &Motion, by: &Motion, part: f64) -> Motion {
    let slip = [0, 1].map(|k| at.1[k] + part * by.1[k]);
    (at.0 + part * by.0, slip)
}
