// SPDX-License-Identifier: AGPL-3.0-or-later
//! Circuits whose fluid boils: rooms with liquid and vapour, the compressor of a cooling
//! plant and a steam turbine.

use super::asked::{per_second, Asked, Component, CUBIC_MM, MPA, SQUARE_MM};
use super::links::Known;
use kangal_analysis::AnalysisError;
use kangal_network::part::{Displacer, Expander, TwoPhase};
use kangal_network::{Charge, Curve, Draw, Part, RealFluid, Store};

/// The fluid at point `id` of `c`, which has to be one that may boil.
fn fluid(out: &Asked, c: &Component, id: &str) -> Result<RealFluid, AnalysisError> {
    let fluid = out.places.fluid(c.settings.count(id));
    let real = out.net.fluids[fluid].real().map(|r| r.fluid());
    real.ok_or_else(|| {
        c.refuse(
            "this needs a fluid that may boil: choose Water with Steam or R134a in the study, \
             or by Other Fluid for this circuit",
        )
    })
}

impl Asked {
    /// The open end `c` at `node` gives a fluid that boils.
    pub(super) fn boiling_end(&mut self, c: &Component, node: usize) -> Result<(), AnalysisError> {
        if c.settings.chosen("told_by") == "boiling" {
            fluid(self, c, "point")?;
            self.net.nodes[node].vapour = Some(c.settings.get("vapour"));
        }
        Ok(())
    }

    /// Puts tank `c` with liquid below and vapour above to its two points.
    pub(super) fn drum(&mut self, c: &Component) -> Result<(), AnalysisError> {
        let s = c.settings;
        let of = fluid(self, c, "point")?;
        let pressure = s.get("pressure") * MPA;
        let edges = of.edges(pressure);
        let level = s.get("liquid");
        let masses = [
            level / edges.liquid.volume,
            (1.0 - level) / edges.vapour.volume,
        ];
        let store = Store::Filled {
            volume: s.get("volume") * CUBIC_MM,
            pressure,
            temperature: edges.liquid.temperature,
        };
        let node = self.places.put(&mut self.net, c, store)?;
        self.net.nodes[node].vapour = Some(masses[1] / (masses[0] + masses[1]));
        self.places.second(c, node)?;
        if s.is_on("charged") {
            self.net.charges.push(Charge {
                node,
                mass: s.get("charge"),
            });
        }
        Ok(())
    }

    /// The links `first` to `last` of a component between points `ends` take one phase where
    /// they begin or end at a room with both.
    pub(super) fn draws(&mut self, c: &Component, ends: [&str; 2], [first, last]: [usize; 2]) {
        for (end, (id, link)) in ends.into_iter().zip([first, last]).enumerate() {
            let what = self.places.draw(c.settings.count(id));
            if what != Draw::Mixed {
                self.net.draws(link, end, what);
            }
        }
    }

    /// How friction is found in every channel, by the fluid that runs in it.
    pub(super) fn rub(&mut self) {
        for link in &mut self.net.links {
            let law = self.places.law(self.net.nodes[link.from].fluid);
            match &mut link.part {
                Part::Passage(p) => p.both = law,
                Part::Heater(h) => h.passage.both = law,
                _ => {}
            }
        }
    }
}

pub(super) fn law(id: &str) -> TwoPhase {
    match id {
        "lockhart" => TwoPhase::Lockhart,
        "quick" => TwoPhase::Quick,
        _ => TwoPhase::Friedel,
    }
}

/// Column `k` of its table over the ratio of the pressures.
fn by_ratio(c: &Component, k: usize) -> Result<Curve, AnalysisError> {
    let points = c.rows.iter().filter(|r| r.len() == 3);
    let points = points.map(|r| [r[0], r[k]]).collect();
    Curve::new(points).ok_or_else(|| c.refuse("its table is missing"))
}

pub(super) fn displacer(c: &Component, known: &Known) -> Result<Part, AnalysisError> {
    let s = c.settings;
    let [filled, efficiency] = match s.chosen("known") {
        "table" => [by_ratio(c, 1)?, by_ratio(c, 2)?],
        _ => ["filled", "efficiency"].map(|id| Curve::constant(s.get(id))),
    };
    Ok(Part::Displacer(Displacer {
        volume: s.get("volume") * CUBIC_MM,
        filled,
        efficiency,
        turn: known.turn(c)?,
    }))
}

pub(super) fn expander(c: &Component, known: &Known) -> Result<Part, AnalysisError> {
    let s = c.settings;
    Ok(Part::Expander(Expander {
        area: s.get("area") * SQUARE_MM,
        efficiency: s.get("efficiency"),
        speed: per_second(s.get("speed")),
        turn: known.turn(c)?,
    }))
}
