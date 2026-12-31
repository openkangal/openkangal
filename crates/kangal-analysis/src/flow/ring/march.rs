// SPDX-License-Identifier: AGPL-3.0-or-later
//! Several rows of blades, one behind the other, computed in turns until they agree at
//! the planes between them: each row hands on its means over the turn, and gets back
//! the pressure the next one holds against it.

use super::pressed;
use super::spread::{Found, Height, Level, Spread};
use super::turns::{Told, WarmRow};
use super::{Beside, Leaves, Passage, Pressed, FRONT};
use crate::{AnalysisError, Watch};
use kangal_field::larger;
use kangal_flow::Start;
use std::sync::Arc;

/// Turns at most, and rounds of each row in a turn.
const TURNS: usize = 60;
const EACH: usize = 60;
/// Turns before an agreement is believed.
const TRIED: usize = 4;
/// Rows agree when masses and pressures differ by no more than this.
const AGREE: f64 = 2e-3;
/// The part of a change that is taken at once: all of it swings between the rows.
const TAKEN: f64 = 0.5;

/// What a point of the rows is computed for.
#[derive(Clone, Copy)]
pub(super) enum Duty<'a> {
    /// m³/s through all passages, and the density.
    Flow(f64, f64),
    /// The pressure behind the last row, Pa.
    Against(&'a Pressed, f64),
}

/// Between two rows.
struct Plane {
    comes: Spread,
    holds: Spread,
}

pub(super) struct March<'a, 'b> {
    passages: &'b [Passage<'a>],
    planes: Vec<Plane>,
    /// The pressure behind the last row that its swirl needs.
    behind: Option<Spread>,
    starts: Vec<Option<Start>>,
    /// How warm the walls are, where the part tells it.
    pub walls: Option<Arc<Told>>,
}

/// What a point ended with.
pub(super) struct Agreed {
    pub found: Vec<Found>,
    /// By how much the rows still differ, over what passes and over the pressures.
    pub off: f64,
    /// Radius times speed around each row was given, m²/s, the mean over what passes; `None`
    /// for the first, and in a gas, which takes a direction and not a speed.
    pub given: Vec<Option<f64>>,
}

impl Agreed {
    pub fn is_good(&self) -> bool {
        self.off <= AGREE
    }
}

impl<'a, 'b> March<'a, 'b> {
    pub fn new(passages: &'b [Passage<'a>], duty: &Duty) -> March<'a, 'b> {
        let count = passages.len();
        let plane = |i: usize| {
            let pressure = match duty {
                Duty::Flow(..) => 0.0,
                Duty::Against(gas, behind) => {
                    let part = (i as f64 + 1.0) / count as f64;
                    gas.pressure * (behind / gas.pressure).powf(part)
                }
            };
            let level = Level {
                pressure,
                ..Level::default()
            };
            Plane {
                comes: Spread::even(level),
                holds: Spread::even(level),
            }
        };
        March {
            passages,
            planes: (1..count).map(|i| plane(i - 1)).collect(),
            behind: None,
            starts: vec![None; count],
            walls: None,
        }
    }

    /// What pressures are measured by.
    fn scale(&self, duty: &Duty) -> f64 {
        match duty {
            Duty::Against(gas, _) => gas.pressure,
            Duty::Flow(flow, density) => {
                let speeds = self.passages.iter().map(|p| {
                    let blades = f64::from(p.case.blades);
                    let through = flow / (blades * super::area(&p.region.mesh, FRONT));
                    through.max(p.outline.tip * p.speed.abs())
                });
                density * speeds.fold(0.0, kangal_field::larger).powi(2)
            }
        }
    }

    /// Until the rows agree, or no more turns are left.
    pub fn point(&mut self, duty: &Duty, watch: &mut Watch) -> Result<Agreed, AnalysisError> {
        let mut out = self.turn(duty, 1.0, watch)?;
        if self.passages.len() == 1 {
            // One row has no one to agree with.
            return Ok(out);
        }
        for turn in 1..TURNS {
            if turn >= TRIED && out.is_good() {
                break;
            }
            out = self.turn(duty, TAKEN, watch)?;
        }
        Ok(out)
    }

    fn turn(
        &mut self,
        duty: &Duty,
        taken: f64,
        watch: &mut Watch,
    ) -> Result<Agreed, AnalysisError> {
        let scale = self.scale(duty).max(f64::MIN_POSITIVE);
        let mut found = Vec::with_capacity(self.passages.len());
        let mut given = Vec::with_capacity(self.passages.len());
        // kg/s that the row before let go.
        let mut sent: Option<f64> = None;
        let mut off: f64 = 0.0;
        for (i, p) in self.passages.iter().enumerate() {
            let beside = Beside {
                comes: (i > 0).then(|| self.planes[i - 1].comes.clone()),
                leaves: match self.planes.get(i) {
                    Some(next) => Some(next.holds.clone()),
                    None => self.behind.clone(),
                },
                walls: self.walls.clone().map(|told| WarmRow { told, row: i }),
            };
            let comes = beside.comes.as_ref().and_then(Spread::turning);
            given.push(comes.filter(|_| matches!(duty, Duty::Flow(..))));
            let rounds = match self.passages.len() {
                1 => p.case.rounds,
                _ => EACH,
            };
            let own = one(p, duty, &beside, self.starts[i].take(), rounds, watch)?;
            let (mesh, way) = (&p.region.mesh, &p.way);
            if i > 0 {
                let before = Spread::read(&own, mesh, way, FRONT);
                off = larger(off, self.planes[i - 1].holds.follow(&before, taken) / scale);
            }
            let out = Spread::read(&own, mesh, way, p.exit());
            if let Some(next) = self.planes.get_mut(i) {
                off = larger(off, next.comes.follow(&out, taken) / scale);
            } else if i > 0 && p.case.leaves == Leaves::Along {
                let height = Height::of(mesh, way, p.exit());
                let held = out.held(height, |l| duty.density(l), duty.behind());
                match &mut self.behind {
                    Some(b) => off = larger(off, b.follow(&held, taken) / scale),
                    none => *none = Some(held),
                }
            }
            let blades = f64::from(p.case.blades);
            if let Some(sent) = sent {
                let comes = own.enters(FRONT) * blades;
                off = larger(
                    off,
                    (comes - sent).abs() / sent.abs().max(f64::MIN_POSITIVE),
                );
            }
            sent = Some(-own.enters(p.exit()) * blades);
            self.starts[i] = Some(own.start());
            found.push(own);
        }
        Ok(Agreed { found, off, given })
    }
}

impl Duty<'_> {
    fn density(&self, l: &Level) -> f64 {
        match self {
            Duty::Flow(_, density) => *density,
            Duty::Against(gas, _) => {
                let gas = &gas.gas;
                let square = 0.5 * l.speed.length_squared();
                let t = gas.at_enthalpy(gas.enthalpy(l.total_temperature) - square);
                l.pressure / (gas.gas_constant * t)
            }
        }
    }

    fn behind(&self) -> f64 {
        match self {
            Duty::Flow(..) => 0.0,
            Duty::Against(_, behind) => *behind,
        }
    }
}

/// Some rounds of one row.
fn one(
    p: &Passage,
    duty: &Duty,
    beside: &Beside,
    start: Option<Start>,
    rounds: usize,
    watch: &mut Watch,
) -> Result<Found, AnalysisError> {
    Ok(match duty {
        Duty::Flow(flow, density) => {
            Found::Liquid(p.solve(*flow, beside, start, rounds, watch)?, *density)
        }
        Duty::Against(gas, behind) => {
            let rounds = pressed::TIMES * rounds;
            let own = p.solve_gas(gas, *behind, beside, start, rounds, watch)?;
            Found::Gas(own, gas.gas)
        }
    })
}
