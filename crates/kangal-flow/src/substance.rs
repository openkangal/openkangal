// SPDX-License-Identifier: AGPL-3.0-or-later
//! A substance that the flow carries and that does not act back on it: how
//! two streams mix, how long something stays.

use crate::gases::no_hold;
use crate::linear::Goal;
use crate::scheme::{Carried, Cells, Edge, KeptValue, Means, Pace, Transport};
use crate::solve::{Edges, Medium, Passing, State};
use crate::Entering;

/// Eddies spread a substance a little faster than motion: their viscosity over this
/// (the Schmidt number of turbulence; 0.2 to 1.3 is found, 0.7 the usual value after
/// Tominaga & Stathopoulos 2007, Atmospheric Environment 41).
const EDDIES: f64 = 0.7;
/// While the flow feels it: as a temperature that drives the flow.
const TOGETHER: Pace = Pace {
    relax: 0.7,
    follow: 1.0,
    stands: false,
};

/// The flow it is carried by.
pub(crate) struct Around<'a> {
    pub cells: &'a Cells<'a>,
    pub flow: &'a State,
    /// The same as each cell sees it.
    pub passing: &'a Passing,
    pub edges: &'a Edges,
    pub medium: &'a Medium,
    /// At the faces, with that of the eddies.
    pub viscosity: &'a [f64],
}

/// Where it comes from.
pub(crate) struct Brings<'a> {
    /// The amount in what enters.
    pub enters: &'a dyn Fn(&Entering) -> f64,
    /// Made in each kilogram and second.
    pub made: f64,
    /// kg/(m³ s) that come into each cell from what flies through it; empty: none.
    /// Comes into each cell besides, kg/(m³ s); empty: none.
    pub fed: &'a [f64],
    /// Pieces of the boundary where it is held; `None` at one: it leaves only with the flow.
    pub at_walls: Option<&'a [Option<Edge>]>,
    /// The flow feels it.
    pub together: bool,
}

pub(crate) struct SubstanceField {
    /// m²/s
    spreads: f64,
    edges: Vec<Edge>,
    field: Carried,
    /// With the density.
    past: Vec<(Vec<f64>, Vec<f64>)>,
    /// Leaves through each piece of the boundary by spreading, per second and square metre.
    settles: Vec<f64>,
}

impl SubstanceField {
    pub fn new(cells: &Cells, flow: &Edges, spreads: f64) -> SubstanceField {
        // It leaves only with the flow.
        let edges = vec![Edge::Enters(0.0); flow.meets.len()];
        SubstanceField {
            spreads,
            field: Carried::new(cells, &edges, vec![0.0; cells.count()]),
            settles: vec![0.0; edges.len()],
            edges,
            past: Vec::new(),
        }
    }

    /// Begins with these amounts, as many as there are cells.
    pub fn begin(&mut self, amounts: &[f64]) {
        self.field.value.copy_from_slice(amounts);
    }

    pub fn put(&mut self, cell: usize, amount: f64) {
        self.field.value[cell] = amount;
    }

    pub fn keep(&self) -> KeptValue {
        self.field.keep()
    }

    pub fn back(&mut self, kept: &KeptValue) {
        self.field.back(kept);
    }

    pub fn settles(&self) -> &[f64] {
        &self.settles
    }

    pub fn amount(&self) -> &[f64] {
        &self.field.value
    }

    /// `density`: at this step in time.
    pub fn remember(&mut self, density: &[f64]) {
        let now = (self.field.value.clone(), density.to_vec());
        self.past.insert(0, now);
        self.past.truncate(2);
    }

    /// One round; gives how far off the last one was, over what passes. `fed`: kg/(m³ s) that
    /// come into each cell; empty: none.
    pub fn round(
        &mut self,
        cells: &Cells,
        (flow, passing): (&State, &Passing),
        edges: &Edges,
        medium: &Medium,
        (viscosity, fed): (&[f64], &[f64]),
        time: Option<(f64, [f64; 2])>,
    ) -> f64 {
        let around = Around {
            cells,
            flow,
            passing,
            edges,
            medium,
            viscosity,
        };
        let brings = Brings {
            enters: &|e| e.substance,
            made: 0.0,
            fed,
            at_walls: None,
            together: false,
        };
        self.round_with(&around, &brings, time)
    }

    /// The same for what comes from elsewhere too.
    pub fn round_with(
        &mut self,
        around: &Around,
        of: &Brings,
        time: Option<(f64, [f64; 2])>,
    ) -> f64 {
        let Around {
            cells,
            flow,
            passing,
            edges,
            medium,
            viscosity,
        } = *around;
        let n = cells.count();
        let own = |density: &f64| self.spreads * density;
        let spread: Vec<f64> = (viscosity.iter().zip(&medium.viscosity_face))
            .zip(&medium.density_face)
            .map(|((v, molecular), d)| own(d) + (v - molecular).max(0.0) / EDDIES)
            .collect();
        let mut spread_out: Vec<f64> = medium.density_at.iter().map(own).collect();
        for (i, _, s) in cells.outer() {
            let held = of.at_walls.and_then(|w| w[i]);
            self.edges[i] = held.unwrap_or(Edge::Enters(0.0));
            if let Some(Edge::Film(film, _)) = held {
                spread_out[i] = no_hold(film, s.apart);
            }
        }
        let brings: Vec<f64> = edges.entering.iter().map(of.enters).collect();
        let mut made: Vec<f64> = (medium.density.iter().zip(cells.volume))
            .map(|(d, v)| of.made * d * v)
            .collect();
        let mut taken = vec![0.0; n];
        for ((past, density), w) in self.past.iter().zip(time.map_or([0.0; 2], |t| t.1)) {
            for i in 0..n {
                let holds = density[i] * cells.volume[i] * w;
                taken[i] += holds;
                made[i] += holds * past[i];
            }
        }
        for ((m, f), v) in made.iter_mut().zip(of.fed).zip(cells.volume) {
            *m += f * v;
        }
        let transport = Transport {
            flux: &flow.flux,
            seen: &passing.seen,
            flux_out: &passing.out,
            spread: &spread,
            spread_out: &spread_out,
            edges: &self.edges,
            lit: &[],
            brings: &brings,
            made: &made,
            taken: &taken,
            fixed: None,
            pace: match (time, of.together) {
                (Some(_), _) => Pace::AT_ONCE,
                (None, true) => TOGETHER,
                (None, false) => Pace::ALONE,
            },
            first_order: false,
        };
        let goal = Goal {
            part: 1e-3,
            rounds: 30,
        };
        let off = self.field.round(cells, &transport, Means::Grid(goal));
        if of.at_walls.is_some() {
            let slope = self.field.gradient(cells);
            for (i, settles) in self.settles.iter_mut().enumerate() {
                *settles = -self.field.enters(cells, &transport, &slope, i);
            }
        }
        // What is made in it is measured by itself: the time a room holds is no part of 1.
        let whole: f64 = (medium.density.iter().zip(cells.volume))
            .map(|(d, v)| d * v)
            .sum();
        let fed: f64 = of.fed.iter().zip(cells.volume).map(|(f, v)| f * v).sum();
        let passes = fed + passing.out.iter().map(|f| 0.5 * f.abs()).sum::<f64>();
        let at_work = match of.made > 0.0 {
            true => of.made * whole,
            false => passes,
        };
        off / at_work.max(f64::MIN_POSITIVE)
    }
}
