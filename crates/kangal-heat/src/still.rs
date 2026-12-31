// SPDX-License-Identifier: AGPL-3.0-or-later
//! Watches how far natural convection goes beyond what its formulas and
//! its fluid are given for. Design: `docs/design/heat.md`, "Natural
//! convection".

use crate::curve::Moment;
use crate::model::{FaceAction, HeatModel};
use crate::result::Note;
use crate::system::System;

/// K; a surface this near to the fluid gives off next to nothing, whatever
/// the formula.
const ALIKE: f64 = 0.1;

/// What one condition met.
#[derive(Clone, Copy)]
struct Met {
    /// The largest Rayleigh number where the surface was colder than the
    /// fluid, and where it was warmer.
    rayleigh: [f64; 2],
    /// The largest difference of surface and fluid, K.
    apart: f64,
    least_prandtl: f64,
    /// The mean temperatures of surface and fluid.
    mean: [f64; 2],
}

/// One entry for each condition.
pub(crate) struct Still(Vec<Option<Met>>);

impl Still {
    pub fn new(system: &System) -> Still {
        let met = |c: &crate::Condition| {
            let natural = matches!(c.action, FaceAction::NaturalConvection { .. });
            natural.then_some(Met {
                rayleigh: [0.0; 2],
                apart: 0.0,
                least_prandtl: f64::MAX,
                mean: [f64::MAX, f64::MIN],
            })
        };
        Still(system.model.conditions.iter().map(met).collect())
    }

    /// Looks at the temperatures `t`.
    pub fn look(&mut self, system: &System, moment: Moment, t: &[f64]) {
        let conditions = system.model.conditions.iter().zip(&system.surfaces);
        for (met, (c, (faces, _))) in self.0.iter_mut().zip(conditions) {
            let (
                Some(met),
                FaceAction::NaturalConvection {
                    surface,
                    fluid,
                    around,
                },
            ) = (met, &c.action)
            else {
                continue;
            };
            let around = around.at(moment);
            let nodes = faces.iter().flat_map(|f| f.nodes());
            let ends = nodes.fold([f64::MAX, f64::MIN], |[low, high], n| {
                let t = t[*n as usize];
                [low.min(t), high.max(t)]
            });
            for t in ends {
                let [rayleigh, prandtl] = surface.numbers(fluid, t, around);
                let most = &mut met.rayleigh[usize::from(t >= around)];
                *most = most.max(rayleigh);
                met.apart = met.apart.max((t - around).abs());
                met.least_prandtl = met.least_prandtl.min(prandtl);
                let mean = 0.5 * (t + around);
                met.mean = [met.mean[0].min(mean), met.mean[1].max(mean)];
            }
        }
    }

    pub fn notes(&self, model: &HeatModel) -> Vec<Note> {
        let mut out = Vec::new();
        for (met, c) in self.0.iter().zip(&model.conditions) {
            let (Some(met), FaceAction::NaturalConvection { surface, fluid, .. }) =
                (met, &c.action)
            else {
                continue;
            };
            let mut say = |number, given, reached| {
                out.push(Note::OutsideFormula {
                    condition: c.name.clone(),
                    number,
                    given,
                    reached,
                });
            };
            let main = usize::from(met.rayleigh[1] >= met.rayleigh[0]);
            for (side, &reached) in met.rayleigh.iter().enumerate() {
                let given = surface.known(side == 1).rayleigh;
                // Every surface passes through small numbers on its way to
                // the temperature around it: only the largest counts.
                let small = side == main && met.apart > ALIKE && reached < given[0];
                if small || reached > given[1] {
                    say("Rayleigh", given, reached);
                }
            }
            let least = surface.known(true).prandtl;
            if met.least_prandtl < least {
                say("Prandtl", [least, f64::INFINITY], met.least_prandtl);
            }
            if let Some(given) = fluid.range() {
                if met.mean[0] < given[0] || met.mean[1] > given[1] {
                    out.push(Note::OutsideFluid {
                        condition: c.name.clone(),
                        given,
                        reached: met.mean,
                    });
                }
            }
        }
        out
    }
}
