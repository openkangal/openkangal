// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rounds of a steady flow of a gas and of the steps in time: what passes the
//! faces, what each cell gets too much, and the change that takes it away.

use super::edges::{Edges, Meets, Struck};
use super::friction::{between, Beside, Thick, Touch};
use super::jets::Jets;
use super::pace::Pace;
use super::past::Past;
use super::point::{Five, Point};
use super::recall::{Recall, Scale};
use super::slopes::{alone, slopes, Slopes};
use super::start::start;
use super::stirred::Stirred;
use super::sweeps::{Sweep, Walled};
use super::upwind::upwind;
use super::{Gas, GasCase};
use crate::parallel;
use crate::read::{is_known, stands};
use crate::scheme::{Cells, Gradient};
use crate::{FlowError, Mesh, Options, Place, Round, Watch};
use glam::DVec3;
use std::collections::BTreeSet;

/// Density and pressure of a cell fall or rise by at most this part in a round.
const AT_MOST: f64 = 0.3;

pub(super) struct Solver<'a> {
    /// One opening against a pressure: what enters there has to leave there, and at the end
    /// nothing passes that remainders could be measured by.
    blind: bool,
    pub case: &'a GasCase,
    pub options: Options,
    pub cells: Cells<'a>,
    pub edges: Edges,
    pub jets: Jets,
    pub now: Vec<Point>,
    /// On the pieces of the boundary.
    pub at: Vec<Point>,
    /// The velocity of each face and of each piece of the boundary, where the whole
    /// region turns.
    pub moves: Vec<DVec3>,
    pub moves_at: Vec<DVec3>,
    by: [Gradient; 3],
    pub size: f64,
    /// The area of the walls of each cell as a vector: walls on two sides of it hold
    /// each other.
    walls: Vec<DVec3>,
    pub stirred: Option<Stirred>,
    pub slopes: Slopes,
    pub touch: Vec<Touch>,
    /// kg/s through each face towards its second cell, and out.
    pub flux: Vec<f64>,
    pub flux_out: Vec<Five>,
    pub rounds: Vec<Round>,
    pub converged: bool,
    pub pace: Pace,
    recall: Recall,
}

/// What passes the faces.
struct Passing {
    faces: Vec<Five>,
    /// The fastest wave with its friction, times the area, m³/s.
    waves: Vec<f64>,
    waves_out: Vec<f64>,
}

impl<'a> Solver<'a> {
    pub fn new(mesh: &'a Mesh, case: &'a GasCase, options: Options) -> Result<Self, FlowError> {
        let cells = Cells::fluid(mesh);
        let known = options.start.clone().unwrap_or_default();
        let now = start(case, &known, cells.count());
        let edges = Edges::new(mesh, &cells, case)?;
        let moving = |at: DVec3| case.turning.map_or(DVec3::ZERO, |a| a.velocity(at));
        let moves = (cells.faces.iter())
            .map(|f| moving(cells.centre[f.from as usize] + f.start))
            .collect();
        let moves_at = (cells.bounds.iter())
            .map(|b| moving(cells.centre[b.cell as usize] + b.offset))
            .collect();
        let by = [Known::Velocity, Known::Pressure, Known::Temperature]
            .map(|k| Gradient::new(&cells, edges.meets.iter().map(|m| k.at(m)).collect()));
        let (low, high) = (cells.centre.iter())
            .fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(l, h), c| {
                (l.min(*c), h.max(*c))
            });
        let at: Vec<Point> = (cells.outer())
            .map(|(i, c, s)| edges.at(i, &case.gas, s.unit, &now[c]))
            .collect();
        let mut walls = vec![DVec3::ZERO; now.len()];
        for (b, meets) in cells.bounds.iter().zip(&edges.meets) {
            if matches!(meets, Meets::Wall { .. }) {
                walls[b.cell as usize] += b.area;
            }
        }
        let open: BTreeSet<Place> = (cells.bounds.iter().zip(&edges.meets))
            .filter(|(_, m)| !matches!(m, Meets::Wall { .. }))
            .map(|(b, _)| b.place)
            .collect();
        let still = |m: &Meets| {
            matches!(
                m,
                Meets::Wall { .. } | Meets::Total(..) | Meets::Pressure(_) | Meets::Quiet(..)
            )
        };
        let blind = case.turning.is_none()
            && open.len() == 1
            && case.jets.is_empty()
            && edges.meets.iter().all(still);
        let mut out = Solver {
            blind,
            jets: Jets::new(&cells, case)?,
            walls,
            size: (high - low).length().max(cells.volume[0].cbrt()),
            slopes: Slopes::none(now.len()),
            stirred: Stirred::new(&cells, &edges, case, &now, known),
            touch: vec![Touch::default(); at.len()],
            flux: vec![0.0; cells.faces.len()],
            flux_out: vec![Five::default(); at.len()],
            rounds: Vec::new(),
            converged: false,
            pace: Pace::steady(),
            recall: Recall::default(),
            case,
            options,
            cells,
            edges,
            now,
            at,
            moves,
            moves_at,
            by,
        };
        out.look();
        Ok(out)
    }

    pub fn steady(&mut self, watch: &mut Watch) -> Result<(), FlowError> {
        for round in 1..=self.options.rounds {
            let mut now = self.round(None)?;
            now.round = round;
            self.stir(None);
            let worst = now.worst();
            if self.pace.after(worst) {
                self.recall.forget();
            }
            self.report(now, watch)?;
            if round > 2 && worst < self.options.tolerance {
                self.converged = true;
                break;
            }
            let (rounds, wanted) = (&self.rounds, &self.options.watched);
            if (self.options.still).is_some_and(|w| stands(rounds, wanted, w))
                || (self.options.within).is_some_and(|w| is_known(rounds, wanted, w))
            {
                break;
            }
        }
        self.look();
        Ok(())
    }

    pub fn report(&mut self, mut now: Round, watch: &mut Watch) -> Result<(), FlowError> {
        now.watched = self.watched();
        (watch.round)(&now);
        self.rounds.push(now);
        match (watch.stopped)() {
            true => Err(FlowError::Stopped),
            false => Ok(()),
        }
    }

    /// The state at the boundary and the slopes, from the state in the cells and
    /// nothing else: with a boundary that is a round behind, the limits of the slopes
    /// go round in circles, and the last rounds tell nothing about the next.
    pub fn look(&mut self) {
        let gas = &self.case.gas;
        let (cells, edges, now) = (&self.cells, &self.edges, &self.now);
        let first_order = self.options.first_order;
        parallel::fill(&mut self.at, 1000, |i| {
            let b = &cells.bounds[i];
            let c = b.cell as usize;
            let inner = if first_order {
                now[c]
            } else {
                alone(cells, gas, edges, now, (c, b.offset), self.size)
            };
            edges.at(i, gas, cells.bound[i].unit, &inner)
        });
        let all = slopes(cells, &self.by, now, &self.at);
        let new = if first_order {
            Slopes::flat(all)
        } else {
            Slopes::new(cells, gas, all, now, &self.at, self.size)
        };
        self.slopes = if self.pace.calm {
            new.at_most(&self.slopes)
        } else {
            new
        };
        let carry = &self.slopes;
        parallel::fill(&mut self.at, 100, |i| {
            let b = &cells.bounds[i];
            let c = b.cell as usize;
            edges.at(
                i,
                gas,
                cells.bound[i].unit,
                &carry.carried(c, &now[c], b.offset),
            )
        });
    }

    fn thick(&self, cell: usize) -> Thick {
        Thick {
            own: self.case.gas.viscosity_at(self.now[cell].temperature),
            added: self
                .stirred
                .as_ref()
                .map_or(0.0, |s| s.model.viscosity[cell]),
        }
    }

    fn rubs(&self) -> bool {
        self.case.gas.viscosity > 0.0
    }

    /// What passes the faces and the boundary now.
    fn pass(&mut self) -> Passing {
        let (cells, gas) = (&self.cells, &self.case.gas);
        let (now, all) = (&self.now, &self.slopes);
        let both: Vec<(Five, f64, f64)> = parallel::collect(cells.faces.len(), 600, |i| {
            let f = &cells.faces[i];
            let (a, b) = (f.from as usize, f.to as usize);
            let (l, mut r) = (
                all.carried(a, &now[a], f.start),
                all.carried(b, &now[b], cells.to_second(i, f.end)),
            );
            r.velocity = cells.to_first(i, r.velocity);
            let mut sum = upwind(gas, &l, &r, f.area, self.moves[i]);
            let mass = sum.mass;
            let mut wave =
                wave(gas, &l, f.area, self.moves[i]).max(wave(gas, &r, f.area, self.moves[i]));
            if self.rubs() {
                let shape = &cells.face[i];
                let (ta, tb) = (self.thick(a), self.thick(b));
                let thick = Thick {
                    own: shape.mean(ta.own, tb.own),
                    added: shape.mean(ta.added, tb.added),
                };
                let there = (&now[a], &now[b]);
                sum += between(gas, cells, i, there, (&all.all[a], &all.all[b]), thick);
                wave += spreads(gas, thick, &there) * shape.size / shape.apart;
            }
            (sum, wave, mass)
        });
        self.pass_out();
        self.flux = both.iter().map(|b| b.2).collect();
        Passing {
            waves_out: self.waves_out(),
            faces: both.iter().map(|b| b.0).collect(),
            waves: both.iter().map(|b| b.1).collect(),
        }
    }

    fn pass_out(&mut self) {
        let (cells, gas) = (&self.cells, &self.case.gas);
        let mut out = std::mem::take(&mut self.flux_out);
        let mut touch = std::mem::take(&mut self.touch);
        for (i, c, s) in cells.outer() {
            let area = cells.bounds[i].area;
            let (q, moves) = (&self.at[i], self.moves_at[i]);
            out[i] = match self.edges.meets[i] {
                Meets::Wall {
                    moves,
                    spin,
                    sticks,
                    heat,
                } => {
                    let push = Five::push(q.pressure, area, moves.dot(area));
                    if sticks {
                        let own = gas.viscosity_at(q.temperature);
                        let beside = Beside {
                            shape: s,
                            q: &self.now[c],
                            slope: &self.slopes.all[c],
                            moves,
                            spin,
                            own,
                            rubs: self.stirred.as_ref().map_or(own, |t| t.viscosity_at[i]),
                            friction: self.stirred.as_ref().map(|t| t.model.friction[i]),
                        };
                        touch[i] = beside.touch(gas, heat);
                    }
                    push + touch[i].passes(s.size, moves)
                }
                Meets::Stream(stream) => {
                    let inner = self.slopes.carried(c, &self.now[c], cells.bounds[i].offset);
                    upwind(gas, &inner, &stream, area, moves)
                }
                _ => q.passes(gas, area, moves.dot(area)),
            };
        }
        self.flux_out = out;
        self.touch = touch;
    }

    /// Through the pieces of the boundary; through walls friction alone passes.
    fn waves_out(&self) -> Vec<f64> {
        let (cells, gas) = (&self.cells, &self.case.gas);
        (cells.outer())
            .map(|(i, c, s)| {
                let q = &self.now[c];
                let mut wave = match self.edges.meets[i] {
                    Meets::Wall { .. } => 0.0,
                    _ => wave(gas, q, cells.bounds[i].area, self.moves_at[i]),
                };
                if self.rubs() {
                    let thick = Thick {
                        own: self.thick(c).own,
                        added: self.stirred.as_ref().map_or(0.0, |t| t.viscosity_at[i]),
                    };
                    wave += 2.0 * spreads(gas, thick, &(q, q)) * s.size / s.apart;
                }
                wave
            })
            .collect()
    }

    /// What the walls hold of the gas that runs into them.
    fn walled(&self) -> Vec<Walled> {
        let (cells, gas) = (&self.cells, &self.case.gas);
        parallel::collect(cells.count(), 100, |i| {
            let mut out = Walled::default();
            for k in cells.skin.bounds(i) {
                if let Meets::Wall { moves, .. } = self.edges.meets[k] {
                    let s = &cells.bound[k];
                    let struck = Struck::new(gas, s.unit, &self.now[i], moves);
                    out.add(s.unit, struck.holds * s.size, moves);
                }
            }
            out
        })
    }

    /// One round; how far off the last one was.
    pub fn round(&mut self, past: Option<&Past>) -> Result<Round, FlowError> {
        self.look();
        let passing = self.pass();
        let (cells, gas) = (&self.cells, &self.case.gas);
        let turning = self.case.turning.map_or(DVec3::ZERO, |a| a.rate);
        let held: Vec<Five> = self.now.iter().map(|q| q.held(gas)).collect();
        // Too much in each cell, per second.
        let mut off: Vec<Five> = parallel::collect(cells.count(), 200, |i| {
            let mut sum = Five::default();
            for (k, second) in cells.skin.faces(i) {
                sum += if second {
                    passing.faces[k].turned(|v| cells.to_second(k, v))
                } else {
                    -passing.faces[k]
                };
            }
            for k in cells.skin.bounds(i) {
                sum += -self.flux_out[k];
            }
            // Only the turning of the velocity is left of the forces of the frame,
            // which is that seen from outside.
            sum.momentum -= turning.cross(held[i].momentum) * cells.volume[i];
            if let Some(p) = past {
                sum += p.slows(i, held[i]) * cells.volume[i];
            }
            sum
        });
        let weight = past.map_or(0.0, |p| p.weights().0);
        let mut holds: Vec<f64> = parallel::collect(cells.count(), 100, |i| {
            let through: f64 = cells.skin.faces(i).map(|(k, _)| passing.waves[k]).sum();
            let out: f64 = cells.skin.bounds(i).map(|k| passing.waves_out[k]).sum();
            let moves = (self.case.turning).map_or(DVec3::ZERO, |a| a.velocity(cells.centre[i]));
            let walls = wave(gas, &self.now[i], self.walls[i], moves);
            0.5 * (through + out + walls) * (1.0 + 1.0 / self.pace.far)
                + (weight + turning.length()) * cells.volume[i]
        });
        self.jets.enter(gas, &self.now, &mut off, &mut holds);
        let walls = self.walled();
        let sweep = Sweep {
            walls: &walls,
            cells,
            gas,
            now: &self.now,
            moves: &self.moves,
            waves: &passing.waves,
            holds: &holds,
        };
        let mut change = sweep.change(&off);
        if past.is_none() && self.pace.is_near() {
            let scale = Scale {
                density: self.now[0].density(gas),
                sound: self.now[0].sound(gas),
            };
            change = (self.recall).better(scale, &cells.volume, &held, change);
        }
        let new = parallel::collect(cells.count(), 60, |i| step(gas, held[i], change[i]));
        self.now = new;
        self.judge(&off)
    }

    /// The residuals: what was off, over what passes.
    fn judge(&self, off: &[Five]) -> Result<Round, FlowError> {
        let gas = &self.case.gas;
        let n = off.len();
        let sound = |i: usize| self.now[i].sound(gas);
        let fastest = (self.now.iter())
            .map(|q| q.velocity.length())
            .fold(0.0, kangal_field::larger);
        let out: f64 = self.flux_out.iter().map(|f| f.mass.abs()).sum();
        let mut passing: f64 = 0.5 * (out + self.jets.mass(&self.case.gas, &self.now));
        if passing == 0.0 || self.blind {
            // A room nothing passes in the end: what sound carries across it.
            let volume: f64 = self.cells.volume.iter().sum();
            let mass: f64 = (0..n)
                .map(|i| self.now[i].density(gas) * self.cells.volume[i])
                .sum();
            passing = mass / volume.cbrt() * sound(0);
        }
        let speed = sound(0).max(fastest);
        let sum = |of: &(dyn Fn(&Five) -> f64 + Sync)| parallel::sum(n, 10, |i| of(&off[i]));
        let out = Round {
            mass: sum(&|f| f.mass.abs()) / passing,
            momentum: sum(&|f| f.momentum.length()) / (passing * speed),
            energy: sum(&|f| f.energy.abs()) / (passing * speed * speed),
            fastest,
            ..Round::default()
        };
        let all = [out.mass, out.momentum, out.energy, fastest];
        if all.iter().all(|v| v.is_finite()) {
            Ok(out)
        } else {
            Err(FlowError::Diverged(self.rounds.len() + 1))
        }
    }

    pub fn stir(&mut self, time: Option<(f64, [f64; 2])>) {
        if let Some(s) = &mut self.stirred {
            let passes = (&self.flux[..], &self.flux_out[..]);
            let state = (&self.now[..], &self.at[..], &self.slopes);
            s.round(&self.cells, self.case, &self.edges, state, passes, time);
        }
    }
}

/// The change, or less of it where the gas would become too thin or too cold.
fn step(gas: &Gas, held: Five, change: Five) -> Point {
    let old = Point::of(held, gas);
    let mut part = (AT_MOST * held.mass / change.mass.abs().max(1e-300)).min(1.0);
    for _ in 0..20 {
        let new = Point::of(held + change * part, gas);
        if (new.pressure / old.pressure - 1.0).abs() <= AT_MOST {
            return new;
        }
        part *= 0.5;
    }
    old
}

/// The fastest wave through an area, times the area.
pub(super) fn wave(gas: &Gas, q: &Point, area: DVec3, moves: DVec3) -> f64 {
    (q.velocity - moves).dot(area).abs() + q.sound(gas) * area.length()
}

/// How fast friction and heat spread, m²/s, twice.
fn spreads(gas: &Gas, thick: Thick, (a, b): &(&Point, &Point)) -> f64 {
    let ratio = |q: &Point| gas.ratio_at(q.pressure, q.temperature);
    let heat = ratio(a).max(ratio(b)) / gas.prandtl.min(0.85);
    let lightest = a.density(gas).min(b.density(gas));
    2.0 * heat.max(4.0 / 3.0) * thick.sum() / lightest
}

/// The boundary values that take part in a gradient.
#[derive(Clone, Copy)]
enum Known {
    Velocity,
    Pressure,
    Temperature,
}

impl Known {
    fn at(self, m: &Meets) -> bool {
        use super::edges::Heated;
        match (self, m) {
            (Known::Velocity, _) => true,
            (Known::Temperature, Meets::Wall { heat, sticks, .. }) => {
                *sticks && matches!(heat, Heated::Temperature(_))
            }
            (_, m) => !matches!(m, Meets::Wall { .. }),
        }
    }
}
