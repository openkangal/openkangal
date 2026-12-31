// SPDX-License-Identifier: AGPL-3.0-or-later
//! What holds a structure from outside, body by body
//! (docs/design/analysis-options.md, "Edges and corners").

use super::check::refuse;
use super::{Restraint, Structure};
use crate::compute::solve_error;
use crate::narrow;
use crate::reactions::{Held, Stand};
use crate::AnalysisError;
use kangal_field::Mesh;

impl Restraint {
    /// What it is on each of the bodies it stands on.
    pub(super) fn by_body(&self) -> Vec<(usize, crate::Restraint)> {
        let faces = self.faces.iter().map(|f| f.body);
        let mut bodies: Vec<usize> = faces.chain(self.narrow.iter().map(|n| n.0)).collect();
        bodies.sort_unstable();
        bodies.dedup();
        let of = |b: usize| {
            let faces = self.faces.iter().filter(|f| f.body == b);
            let narrow = self.narrow.iter().filter(|n| n.0 == b);
            let own = crate::Restraint {
                hold: self.hold,
                faces: faces.map(|f| f.face).collect(),
                narrow: narrow.map(|n| n.1).collect(),
            };
            (b, own)
        };
        bodies.into_iter().map(of).collect()
    }
}

/// Is every restraint on something there is, and can it hold there?
pub(super) fn check(structure: &Structure) -> Result<(), AnalysisError> {
    for r in &structure.restraints {
        let own = r.by_body();
        if own.is_empty() {
            return Err(refuse("a restraint stands on nothing".to_owned()));
        }
        for (b, own) in own {
            let body = structure.bodies.get(b);
            let body = body.ok_or_else(|| {
                refuse("a restraint stands on a body that is not there".to_owned())
            })?;
            narrow::check(body.solid, &own)?;
        }
    }
    Ok(())
}

/// The places of each restraint, whose forces are added up.
pub(super) fn held(structure: &Structure, meshes: &[&Mesh]) -> Result<Vec<Held>, AnalysisError> {
    let of = |r: &Restraint| {
        let own = r.by_body().into_iter();
        own.map(|(b, own)| {
            Stand::new(b, structure.bodies[b].solid, meshes[b], &own).map_err(solve_error)
        })
        .collect()
    };
    structure.restraints.iter().map(of).collect()
}
