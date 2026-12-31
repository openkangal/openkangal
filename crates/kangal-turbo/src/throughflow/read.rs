// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a builder reads from the flow between hub and casing: means over what passes, not over
//! the height, and the numbers of each row.

use super::{Found, Medium, Place, Plan, Span};

/// Means at a station over what passes it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StationRead {
    pub total_pressure: f64,
    pub total_temperature: f64,
    /// Static, over the height.
    pub pressure: f64,
    pub through: f64,
    /// From the way of the fluid, of the mean speeds.
    pub angle: f64,
    pub mach: f64,
}

/// A row at the hub, half way and at the casing, and as a whole.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RowRead {
    /// Angles before and behind it as it sees them.
    pub comes: Span,
    pub leaves: Span,
    /// The speed behind over that in front, as it sees both.
    pub slows: Span,
    /// The diffusion factor; `None` without blades and chord.
    pub diffusion: Option<Span>,
    /// J/kg into the fluid, and W.
    pub work: f64,
    pub power: f64,
    /// Total pressure behind over that before it.
    pub ratio: f64,
    /// Of a turning row: the work without losses over that it gives, or the other way round
    /// where it takes work.
    pub efficiency: Option<f64>,
}

impl Plan {
    /// The mean over what passes: each strip between two lines carries as much.
    fn mean(&self, places: &[Place], of: impl Fn(&Place) -> f64) -> f64 {
        let strips = places.windows(2).map(|w| 0.5 * (of(&w[0]) + of(&w[1])));
        strips.sum::<f64>() / (places.len() - 1) as f64
    }

    /// Enthalpy without losses between two total pressures, J/kg.
    fn best(&self, from: &Place, to: f64) -> f64 {
        match self.medium {
            Medium::Liquid(d) => (to - from.total_pressure) / d,
            Medium::Gas { gamma, .. } => {
                let ratio = to / from.total_pressure;
                from.energy * (ratio.powf((gamma - 1.0) / gamma) - 1.0)
            }
        }
    }
}

impl Found {
    pub fn stations(&self, plan: &Plan) -> Vec<StationRead> {
        (self.places.iter())
            .map(|s| {
                let mean = |of: &dyn Fn(&Place) -> f64| plan.mean(s, of);
                let (through, around) = (mean(&|p| p.through), mean(&|p| p.around));
                let steps = s.windows(2).map(|w| w[0].at.distance(w[1].at));
                let height: f64 = steps.clone().sum();
                let pressed = s.windows(2).map(|w| 0.5 * (w[0].pressure + w[1].pressure));
                StationRead {
                    total_pressure: mean(&|p| p.total_pressure),
                    total_temperature: mean(&|p| p.total_temperature),
                    pressure: pressed.zip(steps).map(|(p, h)| p * h).sum::<f64>() / height,
                    through,
                    angle: around.atan2(through),
                    mach: mean(&|p| p.mach),
                }
            })
            .collect()
    }

    /// The rows in the order of the stations behind them.
    pub fn rows(&self, plan: &Plan) -> Vec<RowRead> {
        let mut out = Vec::new();
        for (i, s) in plan.stations.iter().enumerate().skip(1) {
            let Some(row) = &s.after else { continue };
            let (before, behind) = (&self.places[i - 1], &self.places[i]);
            let last = before.len() - 1;
            let three = [0, last / 2, last];
            let seen = |p: &Place| (p.through, p.seen(row.speed));
            let angle = |p: &Place| {
                let (through, around) = seen(p);
                around.atan2(through)
            };
            let speed = |p: &Place| {
                let (through, around) = seen(p);
                through.hypot(around)
            };
            let slows = three.map(|j| speed(&behind[j]) / speed(&before[j]));
            let diffusion = (row.blades > 0 && row.chord > 0.0).then(|| {
                [0, 1, 2].map(|k| {
                    let (a, b) = (&before[three[k]], &behind[three[k]]);
                    let radius = 0.5 * (a.at.x + b.at.x);
                    let solidity =
                        row.chord * f64::from(row.blades) / (std::f64::consts::TAU * radius);
                    let turned = (a.at.x * a.seen(row.speed) - b.at.x * b.seen(row.speed)).abs();
                    1.0 - slows[k] + turned / (2.0 * radius * solidity * speed(a))
                })
            });
            let work = plan.mean(behind, |p| p.energy) - plan.mean(before, |p| p.energy);
            let ratio =
                plan.mean(behind, |p| p.total_pressure) / plan.mean(before, |p| p.total_pressure);
            let best = (before.iter().zip(behind)).map(|(a, b)| plan.best(a, b.total_pressure));
            let best: Vec<f64> = best.collect();
            let best = best.windows(2).map(|w| 0.5 * (w[0] + w[1])).sum::<f64>() / last as f64;
            let share = if work > 0.0 { best / work } else { work / best };
            out.push(RowRead {
                comes: three.map(|j| angle(&before[j])),
                leaves: three.map(|j| angle(&behind[j])),
                slows,
                diffusion,
                work,
                power: work * plan.flow,
                ratio,
                efficiency: (row.speed != 0.0 && best * work > 0.0).then_some(share),
            });
        }
        out
    }
}
