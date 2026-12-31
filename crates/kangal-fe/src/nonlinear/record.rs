// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is written down of every balanced step: the history, the checks of
//! its quality and, for some, the fields. Design: `docs/design/nonlinear.md`,
//! "Results" and "Quality".

use super::forces::Memories;
use super::newton::{norm, Balanced, State};
use super::setup::Ready;
use super::solid::{Sharing, Solid};
use super::support::Split;
use super::uneven::AtRest;
use super::warming;
use super::{HistoryPoint, KeptStep, Peak, Quality, Reached, Spread};

type V3 = [f64; 3];

/// Outer forces below this part of the largest ones are the rounding that is left
/// after everything was taken off: no doubt is raised about them.
const UNLOADED: f64 = 1e-6;

fn part(of: f64, whole: f64) -> f64 {
    if whole > 0.0 {
        of / whole
    } else {
        0.0
    }
}

/// What the next step is measured by.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Book {
    /// Of the last step: the forces of supports and beds, the forces that
    /// strain the elements and how the energy depends on the warming.
    pub supports: Vec<f64>,
    /// What the equations of each joint between points put on its first point.
    pub holding: Vec<(V3, V3)>,
    pub beds: Vec<f64>,
    pub inner: Vec<f64>,
    pub heat: Vec<Vec<f64>>,
    /// The work done on the elements so far, and the most it ever was.
    pub work: f64,
    pub most_work: f64,
}

impl Book {
    /// Is it of the same model as `other`?
    pub fn fits(&self, other: &Book) -> bool {
        let sizes = |b: &Book| [b.supports.len(), b.beds.len(), b.inner.len()];
        sizes(self) == sizes(other)
            && self.holding.len() == other.holding.len()
            && self.heat.len() == other.heat.len()
    }
}

pub(super) struct Record<'a> {
    ready: &'a Ready<'a>,
    pub history: Vec<HistoryPoint>,
    pub kept: Vec<KeptStep>,
    /// Where the last step moved most.
    pub moving: Peak,
    pub book: Book,
    /// Of a study with weak damping: the part of the forces that is drag at
    /// the end of the step, and the work it has taken so far.
    pub drag: (f64, f64),
    /// The largest sum of the outer forces so far.
    most_force: f64,
}

impl<'a> Record<'a> {
    /// The first entry is the model without load.
    pub fn new(ready: &'a Ready<'a>) -> Record<'a> {
        let freedoms = ready.layout.freedoms();
        let rest = ready.at_rest().unwrap_or_else(|| AtRest {
            inner: vec![0.0; freedoms],
            heat: vec![Vec::new(); ready.solids.len()],
            energy: 0.0,
        });
        let start = HistoryPoint {
            at: Reached {
                stage: 0,
                part: 0.0,
            },
            loads: vec![0.0; ready.sets.len()],
            moved: 0.0,
            hours: 0.0,
            tensions: vec![0.0; ready.study.model.bolts.len()],
            iterations: 0,
            watched: vec![[0.0; 3]; ready.study.watched.len()],
            applied: [0.0; 3],
            held: vec![[0.0; 3]; ready.solids.len()],
            largest_displacement: Peak::default(),
            spread: Spread::default(),
            elastic_energy: rest.energy,
            plastic_work: 0.0,
            drag_work: 0.0,
            rooms: ready.rooms_at_rest(),
            quality: Quality::default(),
        };
        Record {
            ready,
            history: vec![start],
            kept: Vec::new(),
            moving: Peak::default(),
            book: Book {
                supports: vec![0.0; freedoms],
                holding: vec![([0.0; 3], [0.0; 3]); ready.study.model.joints.len()],
                beds: vec![0.0; freedoms],
                inner: rest.inner,
                heat: rest.heat,
                work: rest.energy,
                most_work: rest.energy,
            },
            drag: (0.0, 0.0),
            most_force: 0.0,
        }
    }

    /// Goes on with `book` from `state`: the first entry is that one.
    /// It stands at the end of stage `stages`, counted from 1.
    pub fn go_on(&mut self, stages: usize, state: &State, book: Book) {
        self.book = book;
        self.most_force = norm(&self.book.inner);
        let start = &mut self.history[0];
        start.at = Reached {
            stage: stages.saturating_sub(1),
            part: 1.0,
        };
        start.loads.clone_from(&state.factors.loads);
        start.moved = state.factors.moved;
        start.hours = state.factors.hours;
        start.tensions = state.past.holds.iter().map(|h| h.tension).collect();
    }

    pub fn last(&self) -> &HistoryPoint {
        &self.history[self.history.len() - 1]
    }

    /// Writes down the step from `before` to `balanced`.
    pub fn add(&mut self, at: Reached, before: &State, balanced: &Balanced) {
        let (state, forces) = (&balanced.state, &balanced.forces);
        let layout = &self.ready.layout;
        let split = self.ready.split(forces);
        let sum = |v: &[f64]| {
            v.chunks_exact(3)
                .fold([0.0; 3], |s, f| [s[0] + f[0], s[1] + f[1], s[2] + f[2]])
        };
        let held = |b: usize| {
            let own = layout.of_body(b);
            let (a, b) = (sum(&split.supports[own.clone()]), sum(&forces.beds[own]));
            [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
        };
        let held = (0..self.ready.solids.len()).map(held).collect();
        let change: Vec<f64> = state.u.iter().zip(&before.u).map(|(a, b)| a - b).collect();
        self.moving = self.ready.largest(&change);
        let plastic = self.ready.plastic_work(state);
        let energy = self.energy(before, balanced, &change, plastic);
        let watched = (self.ready.study.watched.iter())
            .map(|w| {
                let at = 3 * (layout.first_node[w.body] + w.node as usize);
                [state.u[at], state.u[at + 1], state.u[at + 2]]
            })
            .collect();
        let [off, size] = self.ready.balance(forces, &split);
        self.most_force = self.most_force.max(size);
        self.history.push(HistoryPoint {
            at,
            loads: state.factors.loads.clone(),
            moved: state.factors.moved,
            hours: state.factors.hours,
            tensions: (self.ready.joints.bolts).tensions(
                &state.u,
                &before.past.holds,
                state.factors.pulling.as_ref(),
            ),
            iterations: balanced.iterations,
            watched,
            applied: sum(&self.ready.pushes(&forces.outer)),
            held,
            largest_displacement: self.ready.largest(&state.u),
            spread: self.ready.spread(&before.memories, &state.memories),
            elastic_energy: forces.energies.elastic,
            plastic_work: plastic,
            drag_work: self.drag.1,
            rooms: forces.rooms.iter().map(|r| r.state).collect(),
            quality: Quality {
                left: balanced.left,
                balance: part(off, size.max(UNLOADED * self.most_force)),
                energy,
                volume: self.ready.volume_scatter(state),
                drag: self.drag.0,
                sheared: self.ready.sheared(state),
            },
        });
        let Split {
            supports, holding, ..
        } = split;
        (self.book.supports, self.book.holding) = (supports, holding);
        self.book.beds.clone_from(&forces.beds);
        self.book.inner.clone_from(&forces.inner);
        self.book.heat.clone_from(&forces.energies.heat);
    }

    /// Adds the work of this step and holds all of it against the energy.
    fn energy(&mut self, before: &State, balanced: &Balanced, change: &[f64], plastic: f64) -> f64 {
        let forces = &balanced.forces;
        let mean = self.book.inner.iter().zip(&forces.inner);
        self.book.work += mean
            .zip(change)
            .map(|((a, b), d)| 0.5 * (a + b) * d)
            .sum::<f64>();
        for (b, (old, new)) in self.book.heat.iter().zip(&forces.energies.heat).enumerate() {
            let (was, now) = (&before.factors, &balanced.state.factors);
            let free = [was, now].map(|f| self.ready.free_strain(f, b));
            self.book.work += warming::work([old, new], [&free[0], &free[1]]);
        }
        let kept = forces.energies.elastic + plastic;
        self.book.most_work = self.book.most_work.max(self.book.work.abs()).max(kept);
        // Without plastic flow the state does not depend on the steps.
        if plastic > 0.0 {
            (self.book.work - kept).abs() / self.book.most_work
        } else {
            0.0
        }
    }

    /// Keeps the fields of `state`, the last one written down.
    pub fn keep(&mut self, state: &State) {
        let history = self.history.len() - 1;
        if self.kept.last().is_some_and(|k| k.history == history) {
            return;
        }
        let (mut off, mut all) = (0.0, 0.0);
        let mut bodies = Vec::with_capacity(self.ready.solids.len());
        for (b, solid) in self.ready.solids.iter().enumerate() {
            let own = self.ready.layout.of_body(b);
            if solid.asleep {
                bodies.push(solid.nothing());
                continue;
            }
            let free = self.ready.free_strain(&state.factors, b);
            let large = self.ready.study.large;
            let mut fields = solid.fields(&state.u, &free, &state.memories[b], large);
            fields.state.displacement = state.u[own.clone()].to_vec();
            fields.state.reaction = self.book.supports[own.clone()].to_vec();
            fields.state.beds = self.book.beds[own].to_vec();
            off += fields.off;
            all += fields.all;
            bodies.push(fields.state);
        }
        let point = |i: usize| {
            let at = self.ready.layout.of_point(i);
            std::array::from_fn(|k| state.u[at + k])
        };
        let stands = (self.ready.meeting().touching).stands(
            &state.u,
            &state.past,
            &self.ready.layout.first_node,
        );
        let (model, joints) = (self.ready.study.model, &self.ready.joints);
        self.kept.push(KeptStep {
            contacts: stands,
            bolts: (joints.bolts).carried(
                &state.u,
                &state.past.holds,
                state.factors.pulling.as_ref(),
            ),
            joints: (joints.turned(&state.u, state.factors.moved)).unwrap_or_else(|| {
                model.joint_forces(&self.ready.layout, &state.u, &self.book.holding)
            }),
            history,
            bodies,
            points: (0..self.ready.study.model.points.len())
                .map(point)
                .collect(),
            stress_error: if all > 0.0 { (off / all).sqrt() } else { 0.0 },
        });
    }
}

impl Ready<'_> {
    pub fn plastic_work(&self, state: &State) -> f64 {
        let bodies = self.solids.iter().zip(&state.memories);
        let of = |(s, own): (&Solid, &Vec<super::plastic::Memory>)| -> f64 {
            let points = own.iter().enumerate();
            points.map(|(i, m)| s.volume_without_load(i) * m.work).sum()
        };
        bodies.map(of).sum()
    }

    /// The node that moves furthest.
    fn largest(&self, u: &[f64]) -> Peak {
        let mut out = Peak::default();
        for (body, solid) in self.solids.iter().enumerate() {
            if solid.asleep {
                continue;
            }
            let own = &u[self.layout.of_body(body)];
            for (u, at) in own.chunks_exact(3).zip(&self.meshes[body].nodes) {
                let value = length(u);
                if value > out.value {
                    out = Peak {
                        value,
                        body,
                        at: *at,
                    };
                }
            }
        }
        out
    }

    fn spread(&self, before: &Memories, after: &Memories) -> Spread {
        let mut out = Spread::default();
        let mut all = 0.0;
        for (body, solid) in self.solids.iter().enumerate() {
            if solid.asleep {
                continue;
            }
            let elements = (0..solid.elements()).flat_map(|e| solid.points(e).map(move |_| e));
            let points = before[body].iter().zip(&after[body]).zip(&solid.of_points);
            for (e, ((was, now), volume)) in elements.zip(points) {
                all += volume;
                if now.gathered > 0.0 {
                    out.yielded += volume;
                }
                if now.gathered > was.gathered {
                    out.yielding += volume;
                }
                let peak = |value: f64| Peak {
                    value,
                    body,
                    at: solid.middle(e),
                };
                if now.gathered > out.strain.value {
                    out.strain = peak(now.gathered);
                }
                if now.crept > out.creep.value {
                    out.creep = peak(now.crept);
                }
            }
        }
        out.yielded /= all;
        out.yielding /= all;
        out
    }

    /// See [`Quality::sheared`].
    fn sheared(&self, state: &State) -> f64 {
        if !self.study.large {
            return 0.0;
        }
        let bodies = self.solids.iter().zip(&state.memories);
        kangal_field::largest(bodies.map(|(s, own)| s.sheared(&state.u, own)))
    }

    /// See [`Quality::volume`].
    fn volume_scatter(&self, state: &State) -> f64 {
        let (mut sum, mut all) = (0.0, 0.0);
        for (solid, own) in self.solids.iter().zip(&state.memories) {
            let (s, a) = solid.scatter(&state.u, own, self.study.large);
            sum += s;
            all += a;
        }
        if all > 0.0 {
            (sum / all).sqrt()
        } else {
            0.0
        }
    }
}

impl Solid {
    /// Over the elements with one change of volume that have yielded: the volume
    /// times the square of the difference between the swelling of a point and
    /// that of its element, and the volume.
    fn scatter(&self, u: &[f64], memory: &[super::plastic::Memory], large: bool) -> (f64, f64) {
        let (mut sum, mut all) = (0.0, 0.0);
        for e in (0..self.elements()).filter(|e| self.sharing(*e) == Sharing::Element) {
            let own = &memory[self.points(e)];
            if own.iter().all(|m| m.gathered == 0.0) {
                continue;
            }
            let moved = self.moved(u, e);
            let places = (0..own.len()).map(|p| self.place(e, p));
            let ratios: Vec<(f64, f64)> = places
                .map(|p| (p.volume, Solid::swelling(&p.gradient(&moved), large)))
                .collect();
            let whole: f64 = ratios.iter().map(|r| r.0).sum();
            let mean = ratios.iter().map(|(v, j)| v * j).sum::<f64>() / whole;
            sum += ratios
                .iter()
                .map(|(v, j)| v * (j / mean - 1.0).powi(2))
                .sum::<f64>();
            all += whole;
        }
        (sum, all)
    }
}

fn length(v: &[f64]) -> f64 {
    v.iter().map(|x| x * x).sum::<f64>().sqrt()
}
