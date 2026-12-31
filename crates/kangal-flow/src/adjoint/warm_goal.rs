// SPDX-License-Identifier: AGPL-3.0-or-later
//! Results that are read from the temperature of a flow, and how they follow from what is
//! known on the boundary.

use super::goal::Aim;
use super::settled::Settled;
use super::warm::{WarmSeeds, Warmth};
use crate::scheme::Edge;
use crate::{FlowError, Place};

/// The largest temperature has no slope: it jumps from place to place. A mean of this power is
/// close to it and has one.
const POWER: i32 = 20;

/// What is asked of the temperature.
pub(super) enum Asks<'a> {
    Mean(&'a [Place]),
    Uneven(&'a [Place]),
    Hottest(&'a [Place]),
    Heat(&'a [Place]),
}

impl Aim {
    pub(super) fn of_heat(
        &mut self,
        of: &Settled,
        warm: &Warmth,
        asks: Asks,
    ) -> Result<(), FlowError> {
        let m = of.cells.bounds.len();
        let mut seeds = WarmSeeds {
            at: vec![0.0; m],
            heat: vec![0.0; m],
            size: vec![0.0; m],
        };
        let own = |places: &[Place]| -> Vec<usize> {
            let all = of.cells.bounds.iter().enumerate();
            all.filter(|(_, b)| places.contains(&b.place))
                .map(|(i, _)| i)
                .collect()
        };
        match asks {
            Asks::Mean(places) => {
                let own = own(places);
                let (mean, passes) = mean(of, warm, &own)?;
                self.value = mean;
                for i in own {
                    seeds.at[i] = of.state.flux_out[i] / passes;
                    self.seeds.q[i] += (warm.told(of, i)[0] - mean) / passes;
                }
            }
            Asks::Uneven(places) => {
                let own = own(places);
                let (mean, passes) = mean(of, warm, &own)?;
                let off = |i: usize| warm.told(of, i)[0] - mean;
                let square = |i: &usize| of.state.flux_out[*i] * off(*i).powi(2);
                let whole = own.iter().map(square).sum::<f64>() / passes;
                if whole < 0.0 {
                    return Err(FlowError::BadInput(
                        "the evenness of the temperature, where fluid comes back in",
                    ));
                }
                let value = whole.sqrt();
                if value < 1e-9 {
                    return Err(FlowError::BadInput(
                        "the evenness of the temperature, which is complete already",
                    ));
                }
                self.value = value;
                for i in own {
                    seeds.at[i] = of.state.flux_out[i] * off(i) / (passes * value);
                    self.seeds.q[i] += (off(i).powi(2) - whole) / (2.0 * value * passes);
                }
            }
            Asks::Hottest(places) => {
                // Walls whose temperature is given stay as warm as they are.
                let mut own = own(places);
                own.retain(|i| !matches!(warm.edges[*i], Edge::Value(_)));
                if own.is_empty() {
                    return Err(FlowError::BadInput(
                        "the hottest place of walls whose temperature is given",
                    ));
                }
                // From the lowest temperature that is given: a scale of its own has no zero.
                let given = of.cells.outer().filter_map(|(i, ..)| match warm.edges[i] {
                    Edge::Value(v) | Edge::Film(_, v) => Some(v),
                    _ => (of.passes_in(i) > 0.0).then_some(warm.brings[i]),
                });
                let low = given.fold(f64::INFINITY, f64::min);
                let over = |i: usize| (warm.told(of, i)[0] - low).max(0.0);
                let most = own.iter().map(|i| over(*i)).fold(0.0, kangal_field::larger);
                if !(low.is_finite() && most > 0.0) {
                    return Err(FlowError::BadInput(
                        "the hottest place of walls no heat reaches",
                    ));
                }
                let size = |i: usize| of.cells.bound[i].size;
                let whole: f64 = own.iter().map(|i| size(*i)).sum();
                let part = |i: usize| over(i) / most;
                let sum = own
                    .iter()
                    .map(|i| size(*i) * part(*i).powi(POWER))
                    .sum::<f64>()
                    / whole;
                let root = sum.powf(1.0 / f64::from(POWER));
                self.value = low + most * root;
                for i in own {
                    seeds.at[i] = root / sum * size(i) * part(i).powi(POWER - 1) / whole;
                    let more = part(i).powi(POWER) - sum;
                    seeds.size[i] = most * root / (sum * f64::from(POWER)) * more / whole;
                }
            }
            Asks::Heat(places) => {
                for i in own(places) {
                    self.value += warm.told(of, i)[1];
                    seeds.heat[i] = 1.0;
                }
            }
        }
        self.warm = Some(seeds);
        Ok(())
    }
}

/// The mean temperature of what passes these pieces, and how much does, kg/s.
fn mean(of: &Settled, warm: &Warmth, own: &[usize]) -> Result<(f64, f64), FlowError> {
    let passes: f64 = own.iter().map(|i| of.state.flux_out[*i]).sum();
    let all: f64 = own.iter().map(|i| of.state.flux_out[*i].abs()).sum();
    if all == 0.0 || passes.abs() <= 1e-9 * all {
        return Err(FlowError::BadInput("the temperature, where nothing passes"));
    }
    let heat = |i: &usize| of.state.flux_out[*i] * warm.told(of, *i)[0];
    Ok((own.iter().map(heat).sum::<f64>() / passes, passes))
}
