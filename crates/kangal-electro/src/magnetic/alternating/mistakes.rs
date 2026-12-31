// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where an alternating field is far from `curl H = J` and its currents from
//! `div J = 0` (docs/design/electro.md, "A mesh that refines itself").

use super::model::{AlternatingModel, DriveWay};
use super::result::{AlternatingState, Phasor};
use crate::magnetic::laws::{even, times, Slope};
use crate::magnetic::mistakes::{rising, stiffness, Around};
use kangal_field::mistakes::{mistakes, Edge, Flowing, Local, Solved, Turning};
use kangal_field::vec3::{add, V3};
use std::collections::HashSet;

struct Swinging<'a> {
    model: &'a AlternatingModel<'a>,
    state: &'a AlternatingState,
    slopes: Option<&'a [Slope]>,
    given: Vec<Phasor>,
    around: Around,
    /// Faces with currents along them that no element holds.
    coated: HashSet<[u32; 3]>,
    ends: HashSet<[u32; 3]>,
}

impl Solved for Swinging<'_> {
    fn elements(&self) -> usize {
        self.given.len()
    }

    fn nodes(&self, t: usize) -> [u32; 4] {
        self.model.mesh.tets[t]
    }

    fn place(&self, node: u32) -> V3 {
        self.model.mesh.nodes[node as usize]
    }

    fn local(&self, t: usize) -> Option<Local> {
        let region = self.model.mesh.region[t];
        if self.model.by_skin.contains(&region) {
            return None;
        }
        let slope = match self.slopes {
            Some(own) => own[t],
            None => even(1.0 / (crate::MU_0 * self.state.permeability[t])),
        };
        let conductivity = self.model.inside(region);
        let own = self.given[t];
        Some(Local {
            turning: Some(Turning {
                field: self.state.corner_flux[t].map(|b| b.map(|b| times(&slope, b))),
                stiffness: stiffness(&slope),
            }),
            flowing: (conductivity > 0.0).then(|| Flowing {
                flow: self.state.corner_current[t],
                strength: self.model.turning() * conductivity,
                source: [0.0; 2],
            }),
            given: own,
        })
    }

    fn edge(&self, _: usize, face: [u32; 3], beside: Option<usize>) -> Edge {
        let face = rising(face);
        // The law at a skin that stands for its metal is not looked at.
        let known = beside.is_some() || self.ends.contains(&face) || self.coated.contains(&face);
        match known {
            true => Edge::Held,
            false => self.around.at(face),
        }
    }

    fn agrees(&self, face: [u32; 3]) -> bool {
        !self.coated.contains(&face)
    }
}

/// How far each element is from its equations, squared: it says where the
/// field is wrong, not how much. `slopes`: those the field was solved with,
/// of small changes on a steady one.
pub fn alternating_mistakes(
    model: &AlternatingModel,
    state: &AlternatingState,
    slopes: Option<&[Slope]>,
) -> Vec<f64> {
    let mut given = vec![Phasor::default(); model.mesh.tets.len()];
    for (d, current) in model.drives.iter().zip(&state.drives) {
        // In solid metal the current is one of the field; where it ends in
        // the room it goes on through all of it.
        let (turns, density) = match &d.way {
            DriveWay::Wound { turns, density, .. } => (*turns, density),
            DriveWay::Solid(s) => (1.0, &s.closing),
        };
        for (t, j) in density {
            let own = &mut given[*t as usize];
            add(&mut own[0], turns * current.re, *j);
            add(&mut own[1], turns * current.im, *j);
        }
    }
    mistakes(&Swinging {
        around: Around::of(model.mesh, &model.outside),
        coated: (model.coats.iter())
            .flat_map(|c| &c.faces)
            .map(|f| rising(*f))
            .collect(),
        ends: model.ends.iter().map(|f| rising(*f)).collect(),
        model,
        state,
        slopes,
        given,
    })
}
