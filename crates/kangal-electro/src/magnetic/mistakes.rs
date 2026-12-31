// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the magnetic field of steady currents is far from `curl H = J`
//! (docs/design/electro.md, "A mesh that refines itself").

use super::laws::{times, Slope};
use super::model::MagneticModel;
use super::result::MagneticState;
use crate::{ElectroMesh, Outside, RoundEdge, WallEdge, ROUND};
use kangal_field::mistakes::{mistakes, Edge, Local, Pair, Solved, Turning};
use kangal_field::vec3::{add, sub, V3};
use std::collections::HashMap;

/// The faces on the outside of a mesh with what the potential does there.
pub(super) struct Around(HashMap<[u32; 3], Edge>);

pub(super) fn rising(mut f: [u32; 3]) -> [u32; 3] {
    f.sort_unstable();
    f
}

impl Around {
    pub fn of(mesh: &ElectroMesh, outside: &Outside) -> Around {
        let of = |side: u8| {
            let across = match side {
                ROUND => outside.round == RoundEdge::Across,
                s => outside.walls[usize::from(s)] == WallEdge::Across,
            };
            // Along the side the potential is given; what goes on beyond the
            // room is not looked at.
            match across {
                true => Edge::Free,
                false => Edge::Held,
            }
        };
        let all = mesh.outer.iter();
        Around(all.map(|f| (rising(f.nodes), of(f.side))).collect())
    }

    /// Of a face by rising numbers.
    pub fn at(&self, face: [u32; 3]) -> Edge {
        self.0.get(&face).copied().unwrap_or(Edge::Held)
    }
}

/// The mean over the three directions.
pub(super) fn stiffness(slope: &Slope) -> f64 {
    (slope[0][0] + slope[1][1] + slope[2][2]) / 3.0
}

struct Steady<'a> {
    model: &'a MagneticModel<'a>,
    state: &'a MagneticState,
    given: Vec<V3>,
    around: Around,
}

impl Solved for Steady<'_> {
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
        let slope = &self.state.slopes[t];
        let field = self.state.corner_flux[t].map(|b| -> Pair {
            // Iron and magnets go on straight from the middle.
            let mut h = self.state.field[t];
            add(&mut h, 1.0, times(slope, sub(b, self.state.flux[t])));
            [h, [0.0; 3]]
        });
        Some(Local {
            turning: Some(Turning {
                field,
                stiffness: stiffness(slope),
            }),
            flowing: None,
            given: [self.given[t], [0.0; 3]],
        })
    }

    fn edge(&self, _: usize, face: [u32; 3], _: Option<usize>) -> Edge {
        self.around.at(rising(face))
    }
}

/// How far each element is from its equation, squared: it says where the
/// field is wrong, not how much. `None` with a current that ends inside the
/// room: its way on is not a part of the model.
pub fn magnetic_mistakes(model: &MagneticModel, state: &MagneticState) -> Option<Vec<f64>> {
    if !state.closed.is_empty() {
        return None;
    }
    let mut given = vec![[0.0; 3]; model.mesh.tets.len()];
    for w in &model.windings {
        for (t, j) in &w.density {
            add(&mut given[*t as usize], w.turns * w.current, *j);
        }
    }
    Some(mistakes(&Steady {
        around: Around::of(model.mesh, &model.outside),
        model,
        state,
        given,
    }))
}
