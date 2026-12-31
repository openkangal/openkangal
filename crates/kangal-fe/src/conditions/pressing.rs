// SPDX-License-Identifier: AGPL-3.0-or-later
//! Supports that press but do not pull: an elastic foundation whose springs
//! let go where the faces move away from it. Design:
//! `docs/design/fe-conditions.md`, "Supports that only press".
//!
//! Every integration point of the faces is a spring of its own. Which of them
//! press is found in rounds: the part is solved with those that pressed
//! before, then each is looked at again. For a linear part this is Newton's
//! method on a convex energy, and a search along the line between two rounds
//! keeps it from going in circles.

use super::quadrature::visit_faces;
use super::springs::{accumulate, Springs};
use super::vector::{add, from_axes, norm, scale, sub, V3};
use super::{ConditionError, Side};
use crate::face_shape::FACE_NODES;
use crate::FeError;
use kangal_field::Mesh;

/// What is left of a spring that let go. Under a floor a hundred times as
/// stiff as the part it still must not hold a slender part back: a thousand
/// times as much took 3 % off the lift of a long beam.
const RELEASED: f64 = 1e-12;
/// What is left instead in a round in which the part would fly off.
const STEADIED: f64 = 1e-6;

/// Rounds with a part of the stiffness.
struct Stage {
    part: f64,
    rounds: usize,
}

impl Stage {
    const fn new(part: f64, rounds: usize) -> Stage {
        Stage { part, rounds }
    }
}

/// Where a part lifts off a stiff floor, the edge of what presses goes on by
/// one spring a round, so a fine mesh takes hundreds. On a soft floor it is
/// found at once, and from there in a few rounds on a stiffer one. Most parts
/// settle in the first stage.
const STAGES: [Stage; 5] = [
    Stage::new(1.0, 8),
    Stage::new(1e-6, 60),
    Stage::new(1e-4, 60),
    Stage::new(1e-2, 60),
    Stage::new(1.0, 80),
];
/// Springs that change sides in a stage before the last.
const NEARLY: f64 = 1e-2;
/// Springs that change sides and carry less than this part of all are
/// neither.
const SETTLED: f64 = 1e-8;
/// Springs that let go may hold no more than this part of what acts.
const HOLDS: f64 = 1e-3;

/// The spring at one integration point.
#[derive(Clone, Copy, Debug)]
struct Spot {
    nodes: [u32; FACE_NODES],
    n: [f64; FACE_NODES],
    count: usize,
    /// Out of the part.
    normal: V3,
    /// N/mm, against the support and along it.
    across: f64,
    along: f64,
}

impl Spot {
    fn nodes(&self) -> &[u32] {
        &self.nodes[..self.count]
    }

    /// The displacement at the point, when `at` gives that of a node.
    fn moved(&self, at: impl Fn(u32) -> V3) -> V3 {
        let own = self.nodes().iter().zip(&self.n);
        own.fold([0.0; 3], |sum, (&node, n)| add(sum, scale(at(node), *n)))
    }

    /// How much of the spring is there at this displacement.
    fn part(&self, moved: V3) -> f64 {
        if self.presses(moved) {
            1.0
        } else {
            RELEASED
        }
    }

    fn presses(&self, moved: V3) -> bool {
        // No number counts as pressing: it stays in the result and is found.
        !(dot(self.normal, moved) < 0.0)
    }

    /// The force on the support, which the part feels the other way round.
    /// `part`: how much of the spring is there.
    fn force(&self, moved: V3, part: f64) -> V3 {
        let into = scale(self.normal, dot(self.normal, moved));
        let along = scale(sub(moved, into), self.along);
        scale(add(scale(into, self.across), along), part)
    }

    fn stiffness(&self, part: f64) -> [V3; 3] {
        let mut k = from_axes(
            &[self.normal, [0.0; 3], [0.0; 3]],
            [part * (self.across - self.along), 0.0, 0.0],
        );
        for (i, row) in k.iter_mut().enumerate() {
            row[i] += part * self.along;
        }
        k
    }
}

fn dot(a: V3, b: V3) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

/// Faces that rest on something without being joined to it.
#[derive(Clone, Debug, Default)]
pub struct Rests {
    spots: Vec<Spot>,
}

/// What the springs under the nodes of one element face do.
pub(crate) struct FacePush<'a> {
    pub nodes: &'a [u32],
    /// On each of the nodes.
    pub force: [V3; FACE_NODES],
    /// One block for each pair of nodes, row by row.
    pub stiffness: Vec<[V3; 3]>,
}

impl Rests {
    pub fn is_empty(&self) -> bool {
        self.spots.is_empty()
    }

    /// A foundation under `faces` that only presses: the stiffness per area
    /// (N/mm³) against it and, where it presses, along it.
    pub fn foundation(
        &mut self,
        mesh: &Mesh,
        faces: &[Side],
        across: f64,
        along: f64,
    ) -> Result<(), ConditionError> {
        if ![across, along].iter().all(|k| *k >= 0.0 && k.is_finite()) {
            return Err(ConditionError::BadValue("the stiffness"));
        }
        visit_faces(mesh, faces, None, |p| {
            let mut spot = Spot {
                nodes: [0; FACE_NODES],
                n: [0.0; FACE_NODES],
                count: p.nodes.len(),
                normal: p.normal,
                across: across * p.da,
                along: along * p.da,
            };
            spot.nodes[..spot.count].copy_from_slice(p.nodes);
            spot.n[..spot.count].copy_from_slice(p.n);
            self.spots.push(spot);
        })
    }

    pub(crate) fn check_nodes(&self, count: usize) -> Result<(), ConditionError> {
        let there = |s: &Spot| s.nodes().iter().all(|n| (*n as usize) < count);
        if self.spots.iter().all(there) {
            Ok(())
        } else {
            Err(FeError::BadReference.into())
        }
    }

    /// The springs when all of them press.
    pub fn all_pressed(&self) -> Springs {
        self.springs(&vec![true; self.spots.len()], RELEASED)
    }

    /// The same with a part of the stiffness.
    fn softer(&self, part: f64) -> Rests {
        let mut out = self.clone();
        for spot in &mut out.spots {
            spot.across *= part;
            spot.along *= part;
        }
        out
    }

    /// `left` is what stays of those that let go.
    fn springs(&self, pressed: &[bool], left: f64) -> Springs {
        let mut out = Springs::default();
        let mut first = 0;
        for face in self.faces() {
            let nodes = face[0].nodes();
            let mut blocks = [[[0.0; 3]; 3]; FACE_NODES * FACE_NODES];
            for (spot, &on) in face.iter().zip(&pressed[first..]) {
                let part = if on { 1.0 } else { left };
                accumulate(&mut blocks, &spot.n[..spot.count], &spot.stiffness(part));
            }
            first += face.len();
            out.push_blocks(nodes, &blocks);
        }
        out
    }

    fn faces(&self) -> impl Iterator<Item = &[Spot]> {
        self.spots.chunk_by(|a, b| a.nodes() == b.nodes())
    }

    /// What the springs do at a displacement, face by face; `at` gives that
    /// of a node.
    pub(crate) fn pushes(
        &self,
        at: impl Fn(u32) -> V3,
        stiffness: bool,
        mut each: impl FnMut(FacePush),
    ) {
        for face in self.faces() {
            let nodes = face[0].nodes();
            let mut force = [[0.0; 3]; FACE_NODES];
            let size = if stiffness { nodes.len().pow(2) } else { 0 };
            let mut blocks = vec![[[0.0; 3]; 3]; size];
            for spot in face {
                let moved = spot.moved(&at);
                let part = spot.part(moved);
                let push = spot.force(moved, part);
                for (f, n) in force.iter_mut().zip(&spot.n[..spot.count]) {
                    *f = sub(*f, scale(push, *n));
                }
                if stiffness {
                    accumulate(&mut blocks, &spot.n[..spot.count], &spot.stiffness(part));
                }
            }
            each(FacePush {
                nodes,
                force,
                stiffness: blocks,
            });
        }
    }
}

/// Why the rounds ended without a solution.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Unsettled {
    /// The loads lift the part off: nothing presses that could hold it.
    LiftsOff,
    /// What presses did not stand still.
    Rounds(usize),
}

/// The displacement at a point and the force the rest of the part puts on it
/// there.
type AtSpot = (V3, V3);

/// Solves again until what presses stands still. `rests` are those of each
/// body. `solve` gets the springs of each body and gives a solution, `loose`
/// says of an error that something was not held, `motion` the displacement of
/// a node of a body, and `acting` how much force acts on all of them (N).
/// `straight`: nothing else in the problem changes with the solution.
pub(crate) fn settle<S, E: From<Unsettled>>(
    rests: &[&Rests],
    straight: bool,
    acting: f64,
    mut solve: impl FnMut(&[Springs]) -> Result<S, E>,
    loose: impl Fn(&E) -> bool,
    motion: impl Fn(&S, usize, u32) -> V3,
) -> Result<S, E> {
    let mut pressed: Vec<Vec<bool>> = rests.iter().map(|r| vec![true; r.spots.len()]).collect();
    let mut rounds = 0;
    for stage in STAGES {
        let own: Vec<Rests> = rests.iter().map(|r| r.softer(stage.part)).collect();
        let spots: Vec<(usize, Spot)> = (own.iter().enumerate())
            .flat_map(|(b, r)| r.spots.iter().map(move |s| (b, *s)))
            .collect();
        let whole = stage.part == 1.0;
        let mut known: Option<Vec<AtSpot>> = None;
        for _ in 0..stage.rounds {
            rounds += 1;
            let mut left = RELEASED;
            let springs = |left: f64| -> Vec<Springs> {
                let each = own.iter().zip(&pressed);
                each.map(|(r, p)| r.springs(p, left)).collect()
            };
            let mut found = solve(&springs(left));
            let some_let_go = pressed.iter().flatten().any(|on| !on);
            if whole && some_let_go && found.as_ref().is_err_and(&loose) {
                left = STEADIED;
                found = solve(&springs(left));
            }
            let solution = match found {
                Ok(solution) => solution,
                // Too soft to hold the part: the next stage is stiffer.
                Err(why) if !whole && loose(&why) => break,
                Err(why) if some_let_go && loose(&why) => return Err(Unsettled::LiftsOff.into()),
                Err(why) => return Err(why),
            };
            let states: Vec<AtSpot> = (spots.iter().zip(pressed.iter().flatten()))
                .map(|((b, s), &on)| {
                    let moved = s.moved(|n| motion(&solution, *b, n));
                    (moved, s.force(moved, if on { 1.0 } else { left }))
                })
                .collect();
            let (mut push, mut pull, mut changed) = (0.0, 0.0, 0.0);
            let each = spots.iter().zip(pressed.iter().flatten()).zip(&states);
            for (((_, s), &on), (moved, force)) in each {
                let size = norm(*force);
                if on {
                    push += size;
                } else {
                    pull += size;
                }
                if s.presses(*moved) != on {
                    changed += dot(s.normal, *moved).abs() * s.across;
                }
            }
            if whole && changed <= SETTLED * push {
                let acting = if acting > push { acting } else { push };
                return match pull > HOLDS * acting {
                    true => Err(Unsettled::LiftsOff.into()),
                    false => Ok(solution),
                };
            }
            let done = !whole && changed <= NEARLY * push;
            let next = match known.take().filter(|_| straight) {
                Some(before) => between(&spots, &before, &states),
                None => states,
            };
            for (p, ((_, s), (moved, _))) in
                (pressed.iter_mut().flatten()).zip(spots.iter().zip(&next))
            {
                *p = s.presses(*moved);
            }
            if done {
                break;
            }
            known = Some(next);
        }
    }
    Err(Unsettled::Rounds(rounds).into())
}

/// The state of least energy on the way from `before` to `after`.
fn between(spots: &[(usize, Spot)], before: &[AtSpot], after: &[AtSpot]) -> Vec<AtSpot> {
    let mix = |a: V3, b: V3, t: f64| add(scale(a, 1.0 - t), scale(b, t));
    // The slope of the energy: at the points the springs push back with their
    // force, the rest of the part with one that changes evenly.
    let slope = |t: f64| -> f64 {
        let all = spots.iter().zip(before.iter().zip(after));
        all.map(|((_, s), (a, b))| {
            let moved = mix(a.0, b.0, t);
            let left = sub(s.force(moved, s.part(moved)), mix(a.1, b.1, t));
            dot(sub(b.0, a.0), left)
        })
        .sum()
    };
    let mut to = 1.0;
    if slope(1.0) > 0.0 {
        let mut from = 0.0;
        for _ in 0..60 {
            let middle = 0.5 * (from + to);
            if slope(middle) > 0.0 {
                to = middle;
            } else {
                from = middle;
            }
        }
    }
    (before.iter().zip(after))
        .map(|(a, b)| (mix(a.0, b.0, to), mix(a.1, b.1, to)))
        .collect()
}
