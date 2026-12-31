// SPDX-License-Identifier: AGPL-3.0-or-later
//! Gases that mix in a flow (docs/design/air-of-rooms.md): each is carried and spreads by
//! itself, the medium is what is left over. What they weigh can move the flow, and a vapour
//! settles on walls colder than its dew point. The viscosity and the heat the mixture holds
//! stay those of the medium.

use crate::air::{saturated, share_of};
use crate::fluid::Fluids;
use crate::heat::Warm;
use crate::scheme::{Cells, Edge, KeptValue};
use crate::solve::{Edges, Medium};
use crate::substance::{Around, Brings, SubstanceField};
use crate::{Case, Entering, FlowError, Heat, Place};
use glam::DVec3;
use std::collections::BTreeMap;

/// Gases beside the medium, at most.
pub const GASES: usize = 3;
/// More than this part of all that was carried beyond what can be is told.
const CLIPPED: f64 = 1e-6;
/// Spreading at a wall whose exchange is told by itself, over that exchange: large enough not
/// to count.
const FREE: f64 = 1e6;

/// A gas beside the medium.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mixed {
    /// How fast it spreads by itself, m²/s.
    pub spreads: f64,
    /// kg/kmol.
    pub molar: f64,
}

/// A vapour that settles on cold walls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dew {
    /// Its number among the gases. It is water: the pressure of saturation is that of water.
    pub which: usize,
    /// Around, absolute, Pa.
    pub pressure: f64,
    /// What is added to the temperatures of the case to make them °C.
    pub zero: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Gases {
    pub kinds: Vec<Mixed>,
    /// Of the medium, kg/kmol.
    pub medium: f64,
    /// The density follows the mixture, and what is lighter rises against this, m/s² (zero:
    /// nothing falls). `None`: the density stays that of the medium.
    pub weighs: Option<DVec3>,
    pub dew: Option<Dew>,
}

impl Gases {
    /// Density of a mixture over that of the medium at the same temperature.
    pub fn lighter(&self, share: impl Fn(usize) -> f64) -> f64 {
        let (mut others, mut amount) = (0.0, 0.0);
        for (k, kind) in self.kinds.iter().enumerate() {
            let own = share(k);
            others += own;
            amount += own / kind.molar;
        }
        1.0 / (self.medium * (amount + (1.0 - others) / self.medium))
    }

    pub(crate) fn check(&self, case: &Case) -> Result<(), FlowError> {
        let bad = |why| Err(FlowError::BadInput(why));
        let good = |v: f64| v > 0.0 && v.is_finite();
        if self.kinds.is_empty() || self.kinds.len() > GASES || !good(self.medium) {
            return bad("the gases that mix");
        }
        if self
            .kinds
            .iter()
            .any(|k| !good(k.spreads) || !good(k.molar))
        {
            return bad("how fast a gas spreads, or what it weighs");
        }
        if !case.others.is_empty() || case.burning.is_some() {
            return bad("gases that mix beside several fluids or a flame");
        }
        let brought = case.conditions.iter().filter_map(|(_, c)| c.entering());
        for e in brought {
            let own = &e.gases[..self.kinds.len()];
            let sum: f64 = own.iter().sum();
            if own.iter().any(|y| !(0.0..=1.0).contains(y)) || sum > 1.0 {
                return bad("the parts of the gases that enter: together no more than all of it");
            }
        }
        if let Some(d) = self.dew {
            if d.which >= self.kinds.len() || !good(d.pressure) || case.heat == Heat::None {
                return bad("a vapour that settles in a flow without heat");
            }
        }
        Ok(())
    }
}

pub(crate) struct GasFields {
    pub of: Gases,
    fields: Vec<SubstanceField>,
    /// The density over that of the medium: in the cells, and of what enters at each piece.
    lighter: [Vec<f64>; 2],
    /// Of the vapour that settles, kg/(m² s) at each piece of the boundary.
    settles: Vec<f64>,
    /// What had to be cut off in the last round, over all that is carried.
    clipped: f64,
}

/// What the exchange at cold walls is told from.
pub(crate) struct Walls<'a> {
    pub warmth: Option<&'a dyn Warm>,
    pub fluids: &'a Fluids,
    pub stirred: bool,
}

impl GasFields {
    /// `known`: the parts to begin with, for each gas by cell; else there is none of them.
    pub fn new(cells: &Cells, edges: &Edges, of: &Gases, known: &[Vec<f64>]) -> GasFields {
        let fields = (of.kinds.iter().enumerate())
            .map(|(k, kind)| {
                let mut field = SubstanceField::new(cells, edges, kind.spreads);
                if let Some(list) = known.get(k).filter(|l| l.len() == cells.count()) {
                    field.begin(list);
                }
                field
            })
            .collect();
        let entering = |e: &Entering| of.lighter(|k| e.gases[k]);
        let mut out = GasFields {
            lighter: [
                vec![1.0; cells.count()],
                edges.entering.iter().map(entering).collect(),
            ],
            settles: vec![0.0; cells.bounds.len()],
            clipped: 0.0,
            of: of.clone(),
            fields,
        };
        out.weigh();
        out
    }

    pub fn weighs(&self) -> bool {
        self.of.weighs.is_some()
    }

    /// The density over that of the medium, in the cells and of what enters.
    pub fn lighter(&self) -> Option<(&[f64], &[f64])> {
        let [cells, entering] = &self.lighter;
        self.weighs().then_some((&cells[..], &entering[..]))
    }

    pub fn amounts(&self) -> Vec<Vec<f64>> {
        self.fields.iter().map(|f| f.amount().to_vec()).collect()
    }

    /// The parts of each gas in a cell.
    pub fn in_cell(&self, cell: usize) -> [f64; GASES] {
        std::array::from_fn(|k| self.fields.get(k).map_or(0.0, |f| f.amount()[cell]))
    }

    pub fn clipped(&self) -> Option<f64> {
        (self.clipped > CLIPPED).then_some(self.clipped)
    }

    /// The vapour that settles on each wall, kg/s.
    pub fn settled(&self, cells: &Cells) -> Vec<(Place, f64)> {
        let mut out: BTreeMap<Place, f64> = BTreeMap::new();
        for ((settles, b), s) in self.settles.iter().zip(&cells.bounds).zip(&cells.bound) {
            if *settles > 0.0 {
                *out.entry(b.place).or_default() += settles * s.size;
            }
        }
        out.into_iter().collect()
    }

    pub fn remember(&mut self, density: &[f64]) {
        self.fields.iter_mut().for_each(|f| f.remember(density));
    }

    pub fn keep(&self) -> Vec<KeptValue> {
        self.fields.iter().map(SubstanceField::keep).collect()
    }

    pub fn back(&mut self, kept: &[KeptValue]) {
        for (f, k) in self.fields.iter_mut().zip(kept) {
            f.back(k);
        }
        self.weigh();
    }

    fn weigh(&mut self) {
        let amounts: Vec<&[f64]> = self.fields.iter().map(SubstanceField::amount).collect();
        let of = &self.of;
        let own = |i: usize| of.lighter(|k| amounts[k][i]);
        self.lighter[0] = (0..self.lighter[0].len()).map(own).collect();
    }

    /// One round of every gas; gives how far off the worst was, over what passes.
    pub fn round(
        &mut self,
        around: &Around,
        walls: &Walls,
        time: Option<(f64, [f64; 2])>,
        together: bool,
    ) -> f64 {
        let cells = around.cells;
        let cold = (self.of.dew.zip(walls.warmth)).map(|(d, w)| {
            let amount = self.fields[d.which].amount();
            let own = self.of.kinds[d.which];
            (d.which, settling(around, walls, w, (&d, &own), amount))
        });
        let mut worst = 0.0;
        for (k, field) in self.fields.iter_mut().enumerate() {
            let at_walls = cold.as_ref().filter(|c| c.0 == k).map(|c| &c.1[..]);
            let brings = Brings {
                enters: &|e: &Entering| e.gases[k],
                made: 0.0,
                fed: &[],
                at_walls,
                together,
            };
            let off = field.round_with(around, &brings, time);
            worst = kangal_field::larger(worst, off);
            if at_walls.is_some() {
                self.settles = field.settles().to_vec();
            }
        }
        self.clip(cells, around.medium);
        self.weigh();
        worst
    }

    /// No part is below none, and all together are no more than all.
    fn clip(&mut self, cells: &Cells, medium: &Medium) {
        let (mut cut, mut whole) = (0.0, 0.0);
        for i in 0..cells.count() {
            let mass = medium.density[i] * cells.volume[i];
            let mut sum = 0.0;
            for f in &mut self.fields {
                let own = f.amount()[i];
                let kept = own.clamp(0.0, 1.0);
                cut += (own - kept).abs() * mass;
                f.put(i, kept);
                sum += kept;
            }
            whole += sum * mass;
            if sum > 1.0 {
                cut += (sum - 1.0) * mass;
                for f in &mut self.fields {
                    let own = f.amount()[i];
                    f.put(i, own / sum);
                }
            }
        }
        self.clipped = if whole > 0.0 { cut / whole } else { 0.0 };
    }

    /// The density of a medium that does not follow its temperature; else that is done with
    /// the temperature.
    pub fn follow(&self, around: &Around, fluids: &Fluids, relax: f64, medium: &mut Medium) {
        let Some((lighter, entering)) = self.lighter() else {
            return;
        };
        let cells = around.cells;
        for (i, by) in lighter.iter().enumerate() {
            let new = fluids.of(i).fluid.density * by;
            medium.density[i] += relax * (new - medium.density[i]);
        }
        medium.spread(cells);
        for (i, c, _) in cells.outer() {
            let meets = around.edges.meets[i];
            let enters = meets.is_opening() && (!meets.is_free() || around.flow.flux_out[i] < 0.0);
            medium.density_at[i] = match enters {
                true => fluids.of(c).fluid.density * entering[i],
                false => medium.density[c],
            };
        }
    }

    /// What the mixture weighs less than the medium, N/m³ against each cell.
    pub fn rises(&self, density: &[f64], out: &mut [DVec3]) {
        let Some(gravity) = self.of.weighs else {
            return;
        };
        for ((b, d), by) in out.iter_mut().zip(density).zip(&self.lighter[0]) {
            *b += gravity * (d * (1.0 - 1.0 / by));
        }
    }
}

/// At each piece of the boundary: how the vapour is held there. Heat and vapour cross the
/// layer at a wall alike (Chilton & Colburn), and what settles draws more after it.
fn settling(
    around: &Around,
    walls: &Walls,
    warmth: &dyn Warm,
    (dew, own): (&Dew, &Mixed),
    amount: &[f64],
) -> Vec<Option<Edge>> {
    let (at, films) = (warmth.at(), warmth.films());
    (around.cells.outer())
        .map(|(i, c, _)| {
            // Before the first round of the heat nothing is known of the walls.
            if !around.edges.meets[i].is_wall() || films[i] <= 0.0 {
                return None;
            }
            let wall = share_of(saturated(at[i] + dew.zero), dew.pressure);
            let there = amount[c].min(1.0 - 1e-9);
            if there <= wall {
                return None;
            }
            let fluid = walls.fluids.of(c);
            let holds = fluid.heat_capacity(at[i]);
            let density = around.medium.density[c];
            // Its spreading over that of heat.
            let alike = own.spreads * density * holds / fluid.conductivity(at[i]);
            let power = if walls.stirred { 2.0 / 3.0 } else { 1.0 };
            let passes = films[i] / holds * alike.powf(power);
            let drawn = ((1.0 - wall) / (1.0 - there)).ln() / (there - wall);
            Some(Edge::Film(passes * drawn, wall))
        })
        .collect()
}

/// So fast it would have to spread for the exchange `film` at a wall `apart` away to be all
/// that holds it.
pub(crate) fn no_hold(film: f64, apart: f64) -> f64 {
    FREE * film * apart
}

#[cfg(test)]
#[path = "gases_tests.rs"]
mod tests;
