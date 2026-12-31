// SPDX-License-Identifier: AGPL-3.0-or-later
//! One pass of all lots through the flow as it stands, and what they do in it, summed cell by
//! cell in the order of the lots: the sums are those of the very ways that are told
//! (C. T. Crowe, M. P. Sharma, D. E. Stock, Journal of Fluids Engineering 99, 1977).

use super::cargo::{Cargo, Mark, Share};
use super::crowd::Crowd;
use super::{Gaseous, Liquid, Wear};
use crate::read::Chance;
use crate::{Flight, Particle, Track, TrackEnd, Tracks};
use glam::DVec3;

/// What is stripped off a drop is set free once it is this part of a lot.
const SETS_FREE: f64 = 0.03;
/// With more lots than this only larger parts are: each becomes a lot of its own.
const MANY: f64 = 600.0;
/// Operations of the way of one lot, roughly; and lots a thread takes at once.
const WAY: usize = 1_000_000;
const AT_ONCE: usize = 8;

/// Like grains that go one way together.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Parcel {
    pub start: DVec3,
    /// m/s; none: with the fluid.
    pub velocity: Option<DVec3>,
    pub particle: Particle,
    /// K.
    pub temperature: f64,
    /// kg/s of the spray.
    pub rate: f64,
    /// 0 as it left the nozzle; one more each time it was stripped off another.
    pub generation: u32,
}

impl Parcel {
    /// Drops of this generation do not break any more.
    pub const GENERATIONS: u32 = 3;
}

/// The gas, where grains feel its heat.
pub struct Warmth<'a> {
    pub gas: Gaseous,
    /// By cell, and what makes them absolute.
    pub temperature: &'a [f64],
    pub zero: f64,
    /// The part of the gas that is vapour of the drops, by cell; empty: none.
    pub share: &'a [f64],
    /// Of a solid grain, J/(kg K).
    pub capacity: f64,
}

/// What the lots do beside flying.
#[derive(Default)]
pub struct Manner<'a> {
    pub warm: Option<Warmth<'a>>,
    pub wear: Option<Wear>,
    /// They are drops of it.
    pub liquid: Option<Liquid>,
    /// It dries; asks for [`Manner::warm`].
    pub dries: bool,
    pub breaks: bool,
    /// Two join below this Weber number, by the smaller one; `None`: they do not meet.
    pub joins: Option<f64>,
}

/// What a flow is fed with in its cells by what flies through it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fed {
    /// N/m³.
    pub force: Vec<DVec3>,
    /// W/m³; empty: none.
    pub heat: Vec<f64>,
    /// Of the carried substance, kg/(m³ s); empty: none.
    pub vapour: Vec<f64>,
}

/// What became of a lot.
#[derive(Clone, Debug)]
pub struct Way {
    pub track: Track,
    /// It was stripped off another one.
    pub is_child: bool,
    /// kg/s: at its start, and at its end; what it set free, dried and left on walls on the
    /// way is the rest.
    pub began: f64,
    pub left: f64,
    pub dried: f64,
    pub splashed: f64,
    /// The diameter at the start, m.
    pub first: f64,
    /// m, and K at the end.
    pub diameter: f64,
    pub temperature: f64,
}

/// All of a pass.
#[derive(Clone, Debug, Default)]
pub struct Spray {
    pub ways: Vec<Way>,
    pub fed: Fed,
    /// kg of grains in each m³ of a cell.
    pub held: Vec<f64>,
    /// By piece of the boundary: mm³/s eaten, kg/s left in the film.
    pub worn: Vec<f64>,
    pub wet: Vec<f64>,
    /// For the next pass.
    pub crowd: Crowd,
    /// All together on the gas: N, W, kg/s.
    pub push: DVec3,
    pub heat: f64,
    pub vapour: f64,
}

struct Flown {
    way: Way,
    shares: Vec<(u32, Share)>,
    marks: Vec<Mark>,
    children: Vec<Parcel>,
}

impl Tracks<'_> {
    /// Sends all lots, and what they shed, through the flow. The same for any number of
    /// threads.
    pub fn spray(
        &self,
        parcels: Vec<Parcel>,
        flight: &Flight,
        manner: &Manner,
        crowd: &Crowd,
    ) -> Spray {
        let mesh = self.mesh();
        let (cells, whole) = (mesh.fluid, parcels.iter().map(|p| p.rate).sum::<f64>());
        let mut out = Spray {
            fed: Fed {
                force: vec![DVec3::ZERO; cells],
                heat: vec![0.0; cells],
                vapour: vec![0.0; cells],
            },
            held: vec![0.0; cells],
            worn: vec![0.0; mesh.bounds.len()],
            wet: vec![0.0; mesh.bounds.len()],
            crowd: Crowd::of(cells),
            ..Spray::default()
        };
        let mean = whole / parcels.len().max(1) as f64;
        let enough = mean * (SETS_FREE * (parcels.len() as f64 / MANY).max(1.0)).min(0.5);
        let mut chance = Chance::of(flight.seed, u64::MAX);
        let mut lots = parcels;
        let mut first = 0;
        while !lots.is_empty() {
            let mut flown: Vec<Option<Flown>> = Vec::new();
            flown.resize_with(lots.len(), || None);
            let own = &lots;
            crate::parallel::pieces(&mut flown, AT_ONCE, WAY, |from, piece| {
                for (k, flown) in piece.iter_mut().enumerate() {
                    let number = first + (from + k) as u64;
                    let chance = (flight.seed, number, enough);
                    let mut cargo = Cargo::new(
                        manner,
                        (flight.fluid, &mesh.volume),
                        crowd,
                        &own[from + k],
                        chance,
                    );
                    *flown = Some(self.fly(&own[from + k], flight, number, &mut cargo));
                }
            });
            first += lots.len() as u64;
            lots = Vec::new();
            for f in flown.into_iter().flatten() {
                out.add(f, &mut lots, &mut chance);
            }
        }
        for (i, volume) in mesh.volume[..cells].iter().enumerate() {
            out.push += out.fed.force[i];
            out.heat += out.fed.heat[i];
            out.vapour += out.fed.vapour[i];
            out.fed.force[i] /= *volume;
            out.fed.heat[i] /= *volume;
            out.fed.vapour[i] /= *volume;
            out.held[i] /= *volume;
        }
        out
    }

    fn fly(&self, lot: &Parcel, flight: &Flight, number: u64, cargo: &mut Cargo) -> Flown {
        let start = (lot.start, lot.velocity);
        let track = self.ride(start, lot.particle, flight, number, cargo);
        let gone = track.end == TrackEnd::Gone;
        Flown {
            way: Way {
                is_child: lot.generation > 0,
                began: lot.rate,
                left: if gone { 0.0 } else { cargo.rate + cargo.loose },
                dried: cargo.dried,
                splashed: cargo.splashed,
                first: lot.particle.diameter,
                diameter: cargo.diameter,
                temperature: cargo.temperature,
                track,
            },
            shares: std::mem::take(&mut cargo.shares),
            marks: std::mem::take(&mut cargo.marks),
            children: std::mem::take(&mut cargo.children),
        }
    }
}

impl Spray {
    fn add(&mut self, f: Flown, lots: &mut Vec<Parcel>, chance: &mut Chance) {
        for (cell, s) in f.shares {
            let i = cell as usize;
            self.fed.force[i] += s.push;
            self.fed.heat[i] += s.heat;
            self.fed.vapour[i] += s.vapour;
            self.held[i] += s.held;
            self.crowd.add(i, s.count, s.last, chance);
        }
        for m in f.marks {
            self.worn[m.bound] += m.worn;
            self.wet[m.bound] += m.wet;
        }
        lots.extend(f.children);
        self.ways.push(f.way);
    }
}

impl Fed {
    /// Goes the part `ease` of the way to `next`; gives the largest change of what one cell is
    /// fed with, over the largest it is fed with.
    pub fn eased(&mut self, next: &Fed, ease: f64) -> f64 {
        let force = {
            let most = largest(next.force.iter().map(|f| f.length()));
            self.force.resize(next.force.len(), DVec3::ZERO);
            let all = self.force.iter_mut().zip(&next.force);
            let moved = largest(all.map(|(now, next)| {
                let by = *next - *now;
                *now += by * ease;
                by.length()
            }));
            over(moved, most)
        };
        let own = |now: &mut Vec<f64>, next: &Vec<f64>| {
            let most = largest(next.iter().map(|v| v.abs()));
            now.resize(next.len(), 0.0);
            let moved = largest(now.iter_mut().zip(next).map(|(now, next)| {
                let by = next - *now;
                *now += by * ease;
                by.abs()
            }));
            over(moved, most)
        };
        let heat = own(&mut self.heat, &next.heat);
        force.max(heat).max(own(&mut self.vapour, &next.vapour))
    }

    /// Fits every list it has a mesh of so many cells?
    pub(crate) fn fits(&self, cells: usize) -> bool {
        let numbers = [&self.heat, &self.vapour];
        (self.force.is_empty() || self.force.len() == cells)
            && self.force.iter().all(|f| f.is_finite())
            && numbers
                .iter()
                .all(|v| (v.is_empty() || v.len() == cells) && v.iter().all(|v| v.is_finite()))
    }
}

fn largest(all: impl Iterator<Item = f64>) -> f64 {
    all.fold(0.0, f64::max)
}

fn over(moved: f64, most: f64) -> f64 {
    if most > 0.0 {
        moved / most
    } else {
        0.0
    }
}
