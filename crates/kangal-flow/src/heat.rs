// SPDX-License-Identifier: AGPL-3.0-or-later
//! The temperature of the fluid and of the solid beside it, solved together.

use crate::bodies::Bodies;
use crate::fluid::Fluids;
use crate::linear::Goal;
use crate::scheme::{Carried, Cells, Edge, KeptValue, Means, Pace, Transport};
use crate::shine::{with_shine, Shining, Shone};
use crate::solve::{Edges, Medium, Passing, State, ZoneShares};
use crate::turbulence::{temperature_law, Model};
use crate::{Case, Condition, Mesh, Place, WallHeat};
use glam::DVec3;

pub(crate) struct HeatField<'a> {
    bodies: Bodies,
    /// Fluid and solid; the faces and pieces of the fluid come first.
    cells: Cells<'a>,
    /// So many cells are fluid.
    fluid: usize,
    edges: Vec<Edge>,
    field: Carried,
    /// The temperatures of earlier steps in time, with the density of the fluid.
    past: Vec<(Vec<f64>, Vec<f64>)>,
    /// Heat that enters by spreading at each piece, W/m².
    entering: Vec<f64>,
    /// How well each piece lets heat pass to its cell, W/(m² K).
    films: Vec<f64>,
    /// W made inside in the last round.
    made: f64,
    /// The walls shine at each other.
    shining: Option<Shining>,
    /// Net into each piece of the fluid in the last round, W/m².
    shone: Vec<f64>,
    /// W that light brought to walls behind which a body begins, and to the gas.
    lit: f64,
    /// W, the most the flow carried from its coldest to its warmest place in any round.
    carried: f64,
}

/// The flow that carries the heat.
pub(crate) struct Moves<'a> {
    pub state: &'a State,
    /// The flow as each cell sees it.
    pub passing: &'a Passing,
    pub edges: &'a Edges,
    pub zones: &'a ZoneShares,
    pub cells: &'a Cells<'a>,
    pub turbulence: Option<&'a Model>,
    pub fluids: &'a Fluids,
    pub medium: &'a Medium,
    /// W that friction makes in each cell; empty: it is left out.
    pub rubs: &'a [f64],
}

/// Heat spreads by turbulence nearly as momentum does.
const TURBULENT_PRANDTL: f64 = 0.85;

impl Moves<'_> {
    /// The conductivity at the faces and at the boundary of the fluid, where it has the
    /// temperatures `t` in the cells and `at` on the boundary.
    fn conductivity(&self, t: &[f64], at: &[f64]) -> (Vec<f64>, Vec<f64>) {
        let stirred = self.turbulence;
        let inner = (self.cells.inner())
            .map(|(_, a, b, s)| {
                let (kind, between) = (self.fluids.of(a), s.mean(t[a], t[b]));
                let own = kind.conductivity(between);
                stirred.map_or(own, |e| {
                    let eddies = s.mean(e.viscosity[a], e.viscosity[b]);
                    own + kind.heat_capacity(between) / TURBULENT_PRANDTL * eddies
                })
            })
            .collect();
        let outer = (self.cells.outer())
            .map(|(i, c, s)| {
                let (kind, film) = (self.fluids.of(c), 0.5 * (t[c] + at[i]));
                let own = kind.conductivity(film);
                let Some(e) = stirred.filter(|_| self.edges.meets[i].is_wall()) else {
                    return own;
                };
                let (density, viscosity) = (self.medium.density[c], self.medium.viscosity[c]);
                let y = density * e.friction[i] * s.apart / viscosity;
                let prandtl = viscosity * kind.heat_capacity(film) / own;
                if y > 1e-6 {
                    own * (prandtl * y / temperature_law(y, prandtl)).max(1.0)
                } else {
                    own
                }
            })
            .collect();
        (inner, outer)
    }
}

/// What the results ask of a temperature that was computed. Lists by cell, or by piece
/// of the boundary, those of the fluid first.
pub(crate) trait Warm {
    fn temperature(&self) -> &[f64];
    fn at(&self) -> &[f64];
    /// W/m² into the fluid.
    fn entering(&self) -> &[f64];
    /// W/(m² K); times the difference of wall and fluid it is what enters.
    fn films(&self) -> &[f64];
    /// W that enter through walls and the outside of the solid, or are made inside.
    /// `sizes`: of the pieces, m².
    fn through_skin(&self, sizes: &[f64]) -> f64;
}

impl<'a> HeatField<'a> {
    /// `known`: temperatures to begin with, if there are any.
    pub fn new(mesh: &'a Mesh, case: &Case, flow: &Edges, known: &[f64]) -> HeatField<'a> {
        let cells = Cells::all(mesh);
        let edges = edges(mesh, case);
        let begin = if known.len() == cells.count() {
            known.to_vec()
        } else {
            vec![start(case, flow, &edges); cells.count()]
        };
        let bodies = Bodies::of(case);
        let shining = (case.shine.as_ref()).map(|s| {
            let fluid = Cells::fluid(mesh);
            Shining::new(s, &fluid, begin.first().copied().unwrap_or(0.0))
        });
        // A wall that lets no heat through but shines has a temperature of its own.
        let as_told: Vec<Edge> = (edges.iter().enumerate())
            .map(|(i, e)| match (e, &shining) {
                (Edge::Enters(_), Some(s)) if i < mesh.bounds.len() && s.is_lit(i) => {
                    Edge::Film(0.0, 0.0)
                }
                _ => *e,
            })
            .collect();
        let mut field = Carried::new(&cells, &as_told, begin);
        field.whole_from = mesh.fluid;
        if bodies.all.len() > 1 {
            let of = |c: u32| c as usize - mesh.fluid;
            field.unlike = vec![false; mesh.faces.len()];
            (field.unlike)
                .extend((mesh.solid_faces.iter()).map(|f| bodies.parts(of(f.from), of(f.to))));
        }
        HeatField {
            field,
            bodies,
            fluid: mesh.fluid,
            entering: vec![0.0; cells.bounds.len()],
            films: vec![0.0; cells.bounds.len()],
            past: Vec::new(),
            made: 0.0,
            shining,
            shone: Vec::new(),
            lit: 0.0,
            carried: 0.0,
            cells,
            edges,
        }
    }

    /// What a round begins from: the values and the heat that was carried.
    pub fn keep(&self) -> (KeptValue, f64) {
        (self.field.keep(), self.carried)
    }

    pub fn back(&mut self, (field, carried): &(KeptValue, f64)) {
        self.field.back(field);
        self.carried = *carried;
    }

    /// The gradient of the temperature in the cells, those of the fluid first, K/m.
    pub fn slope(&self) -> Vec<DVec3> {
        self.field.gradient(&self.cells)
    }

    /// What holds at the boundary.
    pub fn edges(&self) -> &[Edge] {
        &self.edges
    }

    /// Do its own equations change with the temperature? Then a step in time takes several
    /// rounds.
    pub fn bends(&self) -> bool {
        self.bodies.all.iter().any(|b| b.warms.is_some())
    }

    /// What light brings into piece `i`, W/m².
    pub fn shine_at(&self, i: usize) -> f64 {
        self.shone.get(i).copied().unwrap_or(0.0)
    }

    /// What the walls shone in the last round.
    pub fn shone(&self, flow: &Cells) -> Option<Shone> {
        self.shining.as_ref().map(|s| s.shone(flow))
    }

    /// `density`: of the fluid at this step in time.
    pub fn remember(&mut self, density: &[f64]) {
        let now = (self.field.value.clone(), density.to_vec());
        self.past.insert(0, now);
        self.past.truncate(2);
    }

    /// One round; gives how far off the last one was, over the heat at work.
    pub fn round(&mut self, flow: &Moves, time: Option<(f64, [f64; 2])>, pace: Pace) -> f64 {
        let (n, t, at) = (self.fluid, &self.field.value, &self.field.at);
        // What leaves a cell carries the heat of that cell. Told by the differences to its
        // neighbours this is the flow times the mean capacity between the two temperatures.
        let holds = |a: usize, b: usize| flow.fluids.of(a).mean_capacity(t[a], t[b]);
        let mut flux: Vec<f64> = (flow.cells.inner())
            .map(|(i, a, b, _)| flow.state.flux[i] * holds(a, b))
            .collect();
        let mut seen: Vec<[f64; 2]> = (flow.cells.inner().zip(&flow.passing.seen))
            .map(|((_, a, b, _), seen)| seen.map(|v| v * holds(a, b)))
            .collect();
        if !seen.is_empty() {
            seen.resize(self.cells.faces.len(), [0.0; 2]);
        }
        let mut brings: Vec<f64> = flow.edges.entering.iter().map(|e| e.temperature).collect();
        let mut flux_out: Vec<f64> = (flow.cells.outer())
            .map(|(i, c, _)| {
                let passes = flow.passing.out[i];
                let outside = if passes < 0.0 { brings[i] } else { t[c] };
                passes * flow.fluids.of(c).mean_capacity(t[c], outside)
            })
            .collect();
        let (mut spread, mut spread_out) = flow.conductivity(t, at);
        let first = spread.len();
        flux.resize(self.cells.faces.len(), 0.0);
        spread.extend((self.cells.inner().skip(first)).map(|(i, a, b, s)| {
            let of = |c: usize| self.bodies.body(c - n).conductivity(t[c]);
            self.bodies.through(i - first, s, [of(a), of(b)])
        }));
        let first = spread_out.len();
        flux_out.resize(self.cells.bounds.len(), 0.0);
        brings.resize(flux_out.len(), 0.0);
        spread_out.extend(
            (self.cells.outer().skip(first))
                .map(|(i, c, _)| (self.bodies.body(c - n)).conductivity(0.5 * (t[c] + at[i]))),
        );

        let count = self.cells.count();
        let mut made = vec![0.0; count];
        let mut taken = vec![0.0; count];
        flow.zones.heat(flow.cells, &mut made);
        for (made, rubs) in made.iter_mut().zip(flow.rubs) {
            *made += rubs;
        }
        for (i, (made, volume)) in made.iter_mut().zip(self.cells.volume).skip(n).enumerate() {
            *made += self.bodies.body(i).solid.source * volume;
        }
        self.made = made.iter().sum();
        let pieces = flow.cells.bounds.len();
        let mut edges = self.edges.clone();
        let (mut lit, mut told) = (Vec::new(), Vec::new());
        let mut to_gas = 0.0;
        if let Some(s) = &mut self.shining {
            let brings = s.round(flow.cells, [&t[..n], &at[..pieces]]);
            for (i, [q, less]) in brings.iter().enumerate() {
                let volume = self.cells.volume[i];
                taken[i] += less * volume;
                made[i] += (q + less * t[i]) * volume;
                to_gas += q * volume;
            }
            lit = vec![[0.0; 2]; edges.len()];
            told = (0..pieces).map(|i| s.at(i, at[i])).collect();
            for (i, brings) in told.iter().enumerate() {
                match edges[i] {
                    Edge::Joined(_) => lit[i] = *brings,
                    given => edges[i] = with_shine(given, *brings),
                }
            }
        }
        let old = time.map_or([0.0; 2], |t| t.1);
        for ((past, density), w) in self.past.iter().zip(old) {
            for i in 0..count {
                let holds = w
                    * self.cells.volume[i]
                    * match i.checked_sub(n) {
                        None => density[i] * flow.fluids.of(i).mean_capacity(t[i], past[i]),
                        Some(s) => self.bodies.body(s).holds(t[i], past[i]),
                    };
                taken[i] += holds;
                made[i] += holds * past[i];
            }
        }
        let transport = Transport {
            flux: &flux,
            seen: &seen,
            flux_out: &flux_out,
            spread: &spread,
            spread_out: &spread_out,
            edges: &edges,
            lit: &lit,
            brings: &brings,
            made: &made,
            taken: &taken,
            fixed: None,
            pace,
            first_order: false,
        };
        let goal = Goal {
            part: 1e-3,
            rounds: 30,
        };
        let off = self.field.round(&self.cells, &transport, Means::Grid(goal));
        let slope = self.field.gradient(&self.cells);
        self.entering = (0..self.edges.len())
            .map(|i| self.field.enters(&self.cells, &transport, &slope, i))
            .collect();
        self.films = (spread_out.iter().zip(&self.cells.bound))
            .map(|(s, b)| s / b.apart)
            .collect();
        let shone: Vec<f64> = (told.iter().zip(&self.field.at))
            .map(|([less, whole], t)| whole - less * t)
            .collect();
        // What the walls shine has to rest as well, and is heat at work: between plates in gas
        // that hardly conducts, all of it. Without it such a room never counted as settled.
        let before = self.shone.iter().chain(std::iter::repeat(&0.0));
        let (mut moved, mut shines) = (0.0, 0.0);
        for ((new, old), b) in shone.iter().zip(before).zip(&self.cells.bound) {
            moved += (new - old).abs() * b.size;
            shines += 0.5 * new.abs() * b.size;
        }
        self.shone = shone;
        let joined = lit.iter().zip(&self.field.at).zip(&self.cells.bound);
        let joined = joined.map(|(([less, whole], t), b)| (whole - less * t) * b.size);
        self.lit = to_gas + joined.sum::<f64>();
        (off + moved) / (self.at_work(&flux_out) + shines).max(f64::MIN_POSITIVE)
    }

    fn at_work(&mut self, flux_out: &[f64]) -> f64 {
        let (low, high) = (self.field.value.iter().chain(&self.field.at))
            .fold((f64::MAX, f64::MIN), |(l, h), v| (l.min(*v), h.max(*v)));
        let walls: f64 = (self.entering.iter().zip(&self.cells.bound))
            .map(|(q, b)| (q * b.size).abs())
            .sum();
        let carried: f64 = flux_out.iter().map(|f| f.abs()).sum::<f64>() * 0.5 * (high - low);
        // What passes between two walls is counted at both. What only flows past
        // is no measure where walls give heat: it can be a hundred times more.
        // Where all becomes equally warm nothing is carried in the end, and what is left has to
        // be small beside what was.
        self.carried = self.carried.max(carried);
        (walls * 0.5 + self.made.abs()).max(1e-4 * self.carried)
    }
}

impl Warm for HeatField<'_> {
    fn temperature(&self) -> &[f64] {
        &self.field.value
    }

    fn at(&self) -> &[f64] {
        &self.field.at
    }

    fn entering(&self) -> &[f64] {
        &self.entering
    }

    fn films(&self) -> &[f64] {
        &self.films
    }

    fn through_skin(&self, _: &[f64]) -> f64 {
        let skin: f64 = (self.edges.iter().zip(&self.entering).zip(&self.cells.bound))
            .filter(|((e, _), _)| !matches!(e, Edge::Joined(_)))
            .map(|((_, q), b)| q * b.size)
            .sum();
        skin + self.made + self.lit
    }
}

/// A temperature to start from: the mean of those that are given.
fn start(case: &Case, flow: &Edges, edges: &[Edge]) -> f64 {
    if let crate::Heat::Rising { at, .. } = case.heat {
        return at;
    }
    let given: Vec<f64> = (flow.meets.iter().zip(&flow.entering))
        .filter(|(m, _)| m.is_opening())
        .map(|(_, e)| e.temperature)
        .chain(edges.iter().filter_map(|e| match e {
            Edge::Value(v) | Edge::Film(_, v) => Some(*v),
            _ => None,
        }))
        .collect();
    given.iter().sum::<f64>() / given.len().max(1) as f64
}

fn edges(mesh: &Mesh, case: &Case) -> Vec<Edge> {
    let at_wall = |place: Place, at: DVec3| match case.condition(place) {
        Some(Condition::Wall(w)) => match &w.heat {
            WallHeat::Insulated => Edge::Enters(0.0),
            WallHeat::Temperature(t) => Edge::Value(*t),
            WallHeat::TemperatureBy(t) => Edge::Value((t.0)(at)),
            WallHeat::Flux(q) => Edge::Enters(*q),
            WallHeat::FluxBy(q) => Edge::Enters((q.0)(at)),
            WallHeat::Film(h, t) => Edge::Film(*h, *t),
        },
        _ => Edge::Enters(0.0),
    };
    let mut out: Vec<Edge> = (mesh.bounds.iter().chain(&mesh.solid_bounds))
        .map(|b| at_wall(b.place, mesh.bound_centre(b)))
        .collect();
    let fluid = mesh.bounds.len();
    for &(a, b) in &mesh.contacts {
        let b = fluid + b as usize;
        out[a as usize] = Edge::Joined(b as u32);
        out[b] = Edge::Joined(a);
    }
    out
}
