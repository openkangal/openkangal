// SPDX-License-Identifier: AGPL-3.0-or-later
//! What warms the stream: a heater, a burner, or a cooled part that gives
//! its heat away. A burner adds the mass of its fuel.

use super::{Acting, Ends, Passage, Through};
use crate::curve::Curve;

#[derive(Clone, Debug, PartialEq)]
pub struct Heater {
    /// What it costs in pressure.
    pub passage: Passage,
    pub warmth: Warmth,
    pub control: Option<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Warmth {
    /// W over time; negative cools.
    Power(Curve),
    Fuel {
        /// kg/s over time.
        flow: Curve,
        /// Lower heating value, J/kg.
        value: f64,
        /// The part of it that burns.
        burnt: f64,
        /// What the flame does to the gas; none: the gas stays what it is,
        /// only hotter.
        leaves: Option<Burning>,
    },
}

/// The gas a flame leaves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Burning {
    /// The guest it is, by its place.
    pub guest: usize,
    /// kg of air that burn a kilogram of the fuel.
    pub air: f64,
}

/// The stream is not warmed by more than this, K: with nearly no flow there
/// is nothing that could take the heat.
const MOST_WARMER: f64 = 3500.0;
/// Nor cooled below this part of its temperature.
const LEAST_KEPT: f64 = 0.4;

impl Heater {
    pub(super) fn course(&self) -> &Curve {
        match &self.warmth {
            Warmth::Power(c) => c,
            Warmth::Fuel { flow, .. } => flow,
        }
    }

    pub(super) fn wrong(&self) -> Option<&'static str> {
        let own = match &self.warmth {
            Warmth::Power(_) => None,
            Warmth::Fuel {
                flow,
                value,
                burnt,
                leaves,
            } => {
                if flow.values().any(|v| v < 0.0) {
                    Some("the flow of fuel")
                } else if !(value.is_finite() && *value > 0.0) {
                    Some("the heating value")
                } else if !(0.0..=1.0).contains(burnt) {
                    Some("the part of the fuel that burns")
                } else if leaves.is_some_and(|l| !(l.air.is_finite() && l.air > 0.0)) {
                    Some("the air its fuel needs")
                } else {
                    None
                }
            }
        };
        own.or_else(|| self.passage.wrong())
    }

    /// Heat wanted, W, and fuel, kg/s.
    pub(crate) fn wanted(&self, act: &Acting) -> (f64, f64) {
        match &self.warmth {
            Warmth::Power(c) => (c.at(act.time) * act.signal, 0.0),
            Warmth::Fuel {
                flow, value, burnt, ..
            } => {
                let fuel = flow.at(act.time) * act.signal;
                (fuel * value * burnt, fuel)
            }
        }
    }

    pub(crate) fn burning(&self) -> Option<Burning> {
        match &self.warmth {
            Warmth::Fuel { leaves, .. } => *leaves,
            Warmth::Power(_) => None,
        }
    }

    /// The part of `fuel` that finds air in `flow`.
    pub(crate) fn fed(&self, flow: f64, fuel: f64, fresh: f64) -> f64 {
        match self.burning() {
            Some(b) if fuel > 0.0 => (flow.abs() * fresh.max(0.0) / (b.air * fuel)).min(1.0),
            _ => 1.0,
        }
    }

    pub(super) fn through(&self, at: &Ends, flow: f64, act: &Acting, plain: Through) -> Through {
        let (wanted, fuel) = self.wanted(act);
        let fed = self.fed(flow, fuel, act.fresh);
        let wanted = wanted * fed;
        // Fuel without air goes along uncounted, as part of what is burnt.
        let made = self.burning().map_or(0.0, |b| fuel * (1.0 + fed * b.air));
        let (_, t) = at.from(flow);
        let carried = flow.abs() * at.stream(flow).cp(t);
        let [least, most] = match at.stream(flow).real() {
            // Within the temperatures it is known for.
            Some(real) => real.room().map(|h| flow.abs() * h),
            None => [-carried * t * (1.0 - LEAST_KEPT), carried * MOST_WARMER],
        };
        let heat = wanted.clamp(least.min(0.0), most.max(0.0));
        let along = self.passage.through(at, flow, heat, plain);
        Through {
            heat: along.heat + heat,
            added: fuel,
            made,
            ..along
        }
    }
}
