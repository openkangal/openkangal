// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where each restraint of a structure stands and what it holds, for supports
//! that shake each by itself (docs/design/response-by-modes.md).

use super::Structure;
use crate::narrow::Narrow;
use crate::supports::nodes;
use crate::{Axes, Hold, Meshed};
use glam::DVec3;

/// Does restraint `i` hold its faces along this axis of the part, 0 to 2?
pub fn holds_along(structure: &Structure, i: usize, axis: usize) -> bool {
    match structure.restraints.get(i).map(|r| &r.hold) {
        Some(Hold::Clamp) => true,
        Some(Hold::Directions {
            axes: Axes::Part,
            values,
        }) => values.get(axis).is_some_and(Option::is_some),
        _ => false,
    }
}

/// The middle of what restraint `i` holds, mm.
pub fn support_place(structure: &Structure, meshed: &[&Meshed], i: usize) -> Option<DVec3> {
    let own = structure.restraints.get(i)?;
    let mut all: Vec<DVec3> = Vec::new();
    for f in &own.faces {
        let mesh = &meshed.get(f.body)?.mesh;
        let on = nodes(mesh, f.face).ok()?;
        all.extend(on.iter().map(|n| DVec3::from(mesh.nodes[*n as usize])));
    }
    for (body, narrow) in &own.narrow {
        let solid = structure.bodies.get(*body)?.solid;
        all.push(match narrow {
            Narrow::Corner(v) => *solid.vertices.get(*v)?,
            Narrow::Edge(e) => {
                let e = solid.edges.get(*e)?;
                e.eval(0.5 * (e.t0 + e.t1))
            }
        });
    }
    let count = all.len() as f64;
    (!all.is_empty()).then(|| all.iter().sum::<DVec3>() / count)
}
