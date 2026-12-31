// SPDX-License-Identifier: AGPL-3.0-or-later
//! Plies laid on a surface as the walls of a shell, and how far each of them
//! is from failing (docs/design/composites.md, "A study takes over a layup").
//!
//! The elements of the shell lie on the surface itself and the plies on one
//! side of it. Which plies lie on an element and where their fibres run there
//! is given: this module knows no geometry of a layup.

mod mesh;
mod solid;

pub use mesh::{mesh_laid, middles};
pub use solid::LaidSolid;

use crate::laminate::{layers, states, Lying};
use crate::AnalysisError;
use glam::DVec3;
use kangal_composite::failure::sandwich::WrinklingRule;
use kangal_composite::failure::{between_layers, Criterion, Reserve};
use kangal_composite::{
    CompositeError, Laminate, LayerState, PlyMaterial, Response, Stack, Surroundings,
};
use kangal_shell::{Layers, Model, Rest};

/// The plies on one element.
#[derive(Clone, Debug, PartialEq)]
pub struct OnCell {
    /// From the surface up, with the directions the fibres have there.
    pub stack: Stack,
    /// The number of each of these layers in the layup.
    pub plies: Vec<usize>,
    /// The side of the surface the plies lie on.
    pub up: DVec3,
    /// 0 degrees there, in the surface.
    pub zero: DVec3,
}

/// The plies on every element, as the elements see them.
#[derive(Clone, Debug)]
pub struct LaidShell {
    cells: Vec<Seen>,
}

#[derive(Clone, Debug)]
struct Seen {
    /// From the bottom of the element to its top.
    laminate: Laminate,
    layers: Layers,
    /// The number of each layer in the layup, in the order of `laminate`.
    plies: Vec<usize>,
    zero: DVec3,
}

/// What the plies are asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Asked {
    /// In the layers, by this criterion.
    Layers(Criterion),
    /// Between the layers, in cores, and the faces of a sandwich.
    Beside,
}

/// The weakest place of all plies by one criterion.
#[derive(Clone, Debug, PartialEq)]
pub struct ByCriterion {
    /// `None`: what no criterion of a layer covers, as layers that come apart.
    pub criterion: Option<Criterion>,
    /// The element and what gives way there; the reason when it cannot be
    /// judged.
    pub found: Result<Option<(usize, Weakest)>, String>,
}

/// What gives way first on an element.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Weakest {
    /// In the layup; `None` when the faces of a sandwich give way as a whole.
    pub ply: Option<usize>,
    pub reserve: Reserve,
}

fn in_words(e: CompositeError) -> AnalysisError {
    AnalysisError::Condition(e.to_string())
}

impl LaidShell {
    /// `cells`: for each element its normal and the plies on it. `around`: what
    /// the plies went through since they hardened.
    pub fn new(
        cells: &[(DVec3, OnCell)],
        materials: &[PlyMaterial],
        around: &Surroundings,
    ) -> Result<LaidShell, AnalysisError> {
        let seen = cells
            .iter()
            .map(|(normal, on)| Seen::new(*normal, on, materials, around));
        Ok(LaidShell {
            cells: seen.collect::<Result<_, _>>()?,
        })
    }

    /// The weakest place of each element. `first`: where its elements begin
    /// among the shells of `model`. `still`: the state without the loads, when heat or moisture leaves stresses; the
    /// reserve is a factor on the loads alone.
    pub fn reserves(
        &self,
        model: &Model,
        rest: &Rest,
        still: Option<&Rest>,
        first: usize,
        criterion: Criterion,
    ) -> Result<Vec<Weakest>, AnalysisError> {
        let asked = [Asked::Layers(criterion), Asked::Beside];
        let all = self.weakest(model, rest, still, first, &asked)?;
        let lacks = AnalysisError::BadInput("an element without a layer");
        all.into_iter()
            .map(|w| w.ok_or_else(|| lacks.clone()))
            .collect()
    }

    /// The weakest place by each of the usual criteria, side by side, and that
    /// of what lies beside them. As [`LaidShell::reserves`].
    pub fn by_all(
        &self,
        model: &Model,
        rest: &Rest,
        still: Option<&Rest>,
        first: usize,
    ) -> Vec<ByCriterion> {
        let by = |criterion: Option<Criterion>| {
            let asked = criterion.map_or(Asked::Beside, Asked::Layers);
            let all = self.weakest(model, rest, still, first, &[asked]);
            let found = all.map(|all| {
                let known = all.into_iter().enumerate();
                let known = known.filter_map(|(n, w)| Some((n, w?)));
                known.min_by(|a, b| a.1.reserve.factor.total_cmp(&b.1.reserve.factor))
            });
            ByCriterion {
                criterion,
                found: found.map_err(|e| match e {
                    AnalysisError::Condition(why) => why,
                    e => e.to_string(),
                }),
            }
        };
        let usual = Criterion::USUAL.into_iter().map(Some);
        usual.chain([None]).map(by).collect()
    }

    fn weakest(
        &self,
        model: &Model,
        rest: &Rest,
        still: Option<&Rest>,
        first: usize,
        asked: &[Asked],
    ) -> Result<Vec<Option<Weakest>>, AnalysisError> {
        let mut out = Vec::with_capacity(self.cells.len());
        for (n, cell) in (first..).zip(&self.cells) {
            let mut worst: Option<Weakest> = None;
            for corner in 0..model.shells[n].corners().len() {
                let whole = rest.shells[n].corner(corner).strains;
                let before = still.map(|s| (s.shells[n].corner(corner).strains, s.free));
                for own in cell.asked(&whole, rest.free, before, asked)? {
                    if worst.is_none_or(|w| own.reserve.factor < w.reserve.factor) {
                        worst = Some(own);
                    }
                }
            }
            out.push(worst);
        }
        Ok(out)
    }
}

impl Seen {
    fn new(
        normal: DVec3,
        on: &OnCell,
        materials: &[PlyMaterial],
        around: &Surroundings,
    ) -> Result<Seen, AnalysisError> {
        if on.plies.len() != on.stack.layers.len() {
            return Err(AnalysisError::BadInput("the numbers of the plies"));
        }
        let along = normal.dot(on.up) > 0.0;
        let mut plies = on.plies.clone();
        let stack = if along {
            on.stack.clone()
        } else {
            plies.reverse();
            on.stack.flipped()
        };
        let laminate = Laminate::new(&stack, materials).map_err(in_words)?;
        let half = 0.5 * laminate.thickness();
        let lying = Lying {
            offset: if along { half } else { -half },
            ..Lying::default()
        };
        Ok(Seen {
            layers: layers(&laminate, &lying, around),
            laminate,
            plies,
            zero: on.zero,
        })
    }

    /// Everything that may give way at a place with these strains.
    #[cfg(test)]
    fn at(
        &self,
        whole: &[f64; 8],
        free: f64,
        before: Option<([f64; 8], f64)>,
        criterion: Criterion,
    ) -> Result<Vec<Weakest>, AnalysisError> {
        let both = [Asked::Layers(criterion), Asked::Beside];
        self.asked(whole, free, before, &both)
    }

    /// What of it is asked for.
    fn asked(
        &self,
        whole: &[f64; 8],
        free: f64,
        before: Option<([f64; 8], f64)>,
        asked: &[Asked],
    ) -> Result<Vec<Weakest>, AnalysisError> {
        let (start, held) = before.unwrap_or(([0.0; 8], 0.0));
        let by: [f64; 8] = std::array::from_fn(|i| whole[i] - start[i]);
        // What heat leaves is in both states and cancels.
        let constant = states(&self.laminate, &self.layers, &start, held);
        let grown = states(&self.laminate, &self.layers, &by, free - held);
        let mut out: Vec<Weakest> = Vec::new();
        for own in asked {
            let Asked::Layers(criterion) = own else {
                continue;
            };
            let verdict = self.laminate.reserves_of(&constant, &grown, *criterion);
            let verdict = verdict.map_err(in_words)?;
            out.extend(verdict.layers.iter().map(|l| Weakest {
                ply: Some(self.plies[l.layer]),
                reserve: l.reserve,
            }));
        }
        if !asked.contains(&Asked::Beside) {
            return Ok(out);
        }
        for state in &grown {
            out.extend(self.apart(state)?);
        }
        if self.laminate.has_core() {
            // Of the middle of the laminate, which lies beside the element.
            let up = self.layers.offset;
            let response = Response {
                strain: [0, 1, 2].map(|i| by[i] + up * by[3 + i]),
                curvature: [by[3], by[4], by[5]],
            };
            let faces = self
                .laminate
                .sandwich(&response, WrinklingRule::ALLOWANCE)
                .map_err(in_words)?;
            out.extend(faces.map(|e| Weakest {
                ply: None,
                reserve: once(e),
            }));
        }
        Ok(out)
    }

    /// The shear through a layer; nothing for a material whose strength there
    /// is not known, which `failure::not_judged` tells.
    fn apart(&self, state: &LayerState) -> Result<Option<Weakest>, AnalysisError> {
        let layer = &self.laminate.layers()[state.layer];
        let material = &layer.material;
        if material.strength.and_then(|s| s.between).is_none() {
            return Ok(None);
        }
        let exposure =
            between_layers(material, layer.judged_through(state.shear)).map_err(in_words)?;
        Ok(Some(Weakest {
            ply: Some(self.plies[state.layer]),
            reserve: once(exposure),
        }))
    }
}

/// The reserve of an exposure that grows with the loads from nothing.
fn once(e: kangal_composite::failure::Exposure) -> Reserve {
    Reserve {
        factor: if e.value > 0.0 {
            1.0 / e.value
        } else {
            f64::INFINITY
        },
        mode: e.mode,
    }
}

#[cfg(test)]
#[path = "laid_tests.rs"]
mod tests;
