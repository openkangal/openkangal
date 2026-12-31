// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the electric field is far from its equation `div (c grad φ) = -ρ`
//! (docs/design/electro.md, "A mesh that refines itself"). `c` is the
//! permittivity, of insulators that leak what carries their current.

use super::leaking::{LeakingModel, LeakingState};
use super::model::{ChargeOn, ElectricModel, Permittivity};
use super::result::ElectricState;
use crate::{RoundEdge, WallEdge, EPSILON_0, ROUND};
use kangal_field::mistakes::{mistakes, Edge, Flowing, Local, Solved};
use kangal_field::vec3::{add, V3};
use std::collections::{HashMap, HashSet};

struct Carried<'a> {
    model: &'a ElectricModel<'a>,
    /// Of each region what is in step with the field, and what runs a quarter
    /// ahead of it; `None`: nothing is computed, or not looked at, there.
    by: Vec<Option<[Permittivity; 2]>>,
    field: [&'a [[V3; 4]]; 2],
    /// Of each region, in the units of `by` times V/mm².
    source: Vec<f64>,
    sides: HashMap<[u32; 3], u8>,
    /// Faces with a coating or a charge on them.
    laid: HashSet<[u32; 3]>,
}

fn rising(mut f: [u32; 3]) -> [u32; 3] {
    f.sort_unstable();
    f
}

/// The mean over the three directions.
fn level(p: &Permittivity) -> f64 {
    match p {
        Permittivity::Same(e) => *e,
        Permittivity::Tensor(m) => (m[0][0] + m[1][1] + m[2][2]) / 3.0,
    }
}

impl<'a> Carried<'a> {
    fn new(
        model: &'a ElectricModel<'a>,
        by: Vec<Option<[Permittivity; 2]>>,
        field: [&'a [[V3; 4]]; 2],
    ) -> Carried<'a> {
        let outer = model.mesh.outer.iter();
        let coated = model.conductors.iter().flat_map(|c| &c.on.faces);
        let charged = model.charges.iter().flat_map(|c| match &c.on {
            ChargeOn::Faces { faces, .. } => faces.as_slice(),
            ChargeOn::Region { .. } => &[],
        });
        let mut source = vec![0.0; model.permittivity.len()];
        for c in &model.charges {
            if let ChargeOn::Region { region, density } = c.on {
                source[region as usize] += density / EPSILON_0;
            }
        }
        Carried {
            by,
            field,
            source,
            sides: outer.map(|f| (rising(f.nodes), f.side)).collect(),
            laid: coated.chain(charged).map(|f| rising(*f)).collect(),
            model,
        }
    }
}

impl Solved for Carried<'_> {
    fn elements(&self) -> usize {
        self.model.mesh.tets.len()
    }

    fn nodes(&self, t: usize) -> [u32; 4] {
        self.model.mesh.tets[t]
    }

    fn place(&self, node: u32) -> V3 {
        self.model.mesh.nodes[node as usize]
    }

    fn local(&self, t: usize) -> Option<Local> {
        let region = self.model.mesh.region[t] as usize;
        let [step, ahead] = self.by[region].as_ref()?;
        let strength = level(step).hypot(level(ahead));
        if strength <= 0.0 {
            return None;
        }
        // (step + j ahead) (re + j im).
        let flow = [0, 1, 2, 3].map(|i| {
            let [re, im] = self.field.map(|f| f[t][i]);
            let (mut first, mut second) = (step.times(re), step.times(im));
            add(&mut first, -1.0, ahead.times(im));
            add(&mut second, 1.0, ahead.times(re));
            [first, second]
        });
        Some(Local {
            flowing: Some(Flowing {
                flow,
                strength,
                source: [self.source[region], 0.0],
            }),
            ..Local::default()
        })
    }

    fn edge(&self, _: usize, face: [u32; 3], beside: Option<usize>) -> Edge {
        if let Some(beside) = beside {
            let region = self.model.mesh.region[beside];
            // Beside metal the voltage is given; into what does not leak
            // nothing flows.
            let metal = self.model.conductors.iter();
            return match metal.flat_map(|c| &c.on.regions).any(|r| *r == region) {
                true => Edge::Held,
                false => Edge::Free,
            };
        }
        let face = rising(face);
        let o = &self.model.outside;
        let along = match self.sides.get(&face) {
            _ if self.laid.contains(&face) => false,
            Some(&ROUND) => o.round == RoundEdge::Along,
            Some(side) => o.walls[usize::from(*side)] == WallEdge::Along,
            None => false,
        };
        match along {
            true => Edge::Free,
            false => Edge::Held,
        }
    }

    fn agrees(&self, face: [u32; 3]) -> bool {
        !self.laid.contains(&face)
    }
}

/// How far each element is from its equation, squared: it says where the
/// field is wrong, not how much.
pub fn electric_mistakes(model: &ElectricModel, state: &ElectricState) -> Vec<f64> {
    let still = vec![[[0.0; 3]; 4]; model.mesh.tets.len()];
    let metal = model.conducting();
    let by = model.permittivity.iter().zip(&metal);
    let by = by.map(|(e, metal)| (!metal).then_some([*e, Permittivity::Same(0.0)]));
    let field = [state.corner_field.as_slice(), still.as_slice()];
    mistakes(&Carried::new(model, by.collect(), field))
}

/// The same with insulators that leak. Of a voltage that has settled only
/// those that leak are looked at: the currents through them are asked for.
pub fn leaking_mistakes(model: &LeakingModel, state: &LeakingState) -> Vec<f64> {
    let metal = model.field.conducting();
    let by = metal.iter().enumerate().map(|(r, metal)| {
        if *metal {
            return None;
        }
        let nothing = Permittivity::Same(0.0);
        let Some(swings) = &model.swings else {
            return Some([model.conductivity[r], nothing]);
        };
        // Over that of empty space at this frequency.
        let over = 1.0 / (std::f64::consts::TAU * swings.frequency * EPSILON_0);
        let lost = model.field.permittivity[r].scaled(model.loss[r]);
        let step = model.conductivity[r].scaled(over).plus(&lost);
        Some([step, model.field.permittivity[r]])
    });
    let field = [0, 1].map(|p| state.corner_field[p].as_slice());
    mistakes(&Carried::new(&model.field, by.collect(), field))
}
