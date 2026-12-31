// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies of a nonlinear case that are stiffer in one place than in another or
//! have a stress in them before the loads (docs/design/values-by-place.md,
//! "Nonlinear studies"), as the element layer takes them.

use super::super::check::refuse;
use super::super::spread::PlaceValue;
use super::super::Structure;
use super::Nonlinear;
use crate::{AnalysisError, MaterialAxes, Meshed};
use glam::DVec3;
use kangal_fe::nonlinear::Uneven;

/// How a body differs from its behaviour.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OwnState {
    /// How many times as stiff it is at a place, above 0. The stress at which it
    /// yields stays.
    pub stiffer: Option<PlaceValue>,
    /// The stress in it before anything loads it, MPa along `axes`.
    pub locked: [f64; 3],
    pub axes: MaterialAxes,
}

impl OwnState {
    /// On the elements of `meshed`, each by the place of its middle as drawn.
    fn on(&self, meshed: &Meshed) -> Result<Uneven, AnalysisError> {
        let mesh = &*meshed.mesh;
        let mut out = Uneven::default();
        for (_, ty, conn) in mesh.elements() {
            let corners = &conn[..ty.corner_count()];
            let nodes = corners.iter().map(|n| DVec3::from(mesh.nodes[*n as usize]));
            let middle = nodes.sum::<DVec3>() / corners.len() as f64;
            if let Some(times) = &self.stiffer {
                out.times.push(times.at(middle)?);
            }
            if self.locked != [0.0; 3] {
                out.stress.push(turned(self.locked, self.axes.at(middle)));
            }
        }
        Ok(out)
    }
}

/// The stress `own` along `axes` in those of the part, `xx yy zz yz xz xy`.
fn turned(own: [f64; 3], axes: [DVec3; 3]) -> [f64; 6] {
    let part = |i: usize, j: usize| -> f64 {
        let along = own.iter().zip(&axes);
        along.map(|(s, a)| s * a[i] * a[j]).sum()
    };
    [(0, 0), (1, 1), (2, 2), (1, 2), (0, 2), (0, 1)].map(|(i, j)| part(i, j))
}

pub(super) fn check(structure: &Structure, how: &Nonlinear) -> Result<(), AnalysisError> {
    let fits = how.own.is_empty() || how.own.len() == structure.bodies.len();
    let numbers = how.own.iter().flatten().flat_map(|o| &o.locked);
    match fits && numbers.into_iter().all(|v| v.is_finite()) {
        true => Ok(()),
        false => Err(AnalysisError::BadInput("what differs in a body")),
    }
}

/// How the elements of each body differ; empty: not at all.
pub(super) fn uneven(
    structure: &Structure,
    meshed: &[&Meshed],
    how: &Nonlinear,
) -> Result<Vec<Uneven>, AnalysisError> {
    if how.own.iter().all(Option::is_none) {
        return Ok(Vec::new());
    }
    let bodies = structure.bodies.iter().zip(meshed).zip(&how.own);
    let of = |((body, mesh), own): ((&super::super::Body, &&Meshed), &Option<OwnState>)| {
        let Some(own) = own else {
            return Ok(Uneven::default());
        };
        own.on(mesh).map_err(|e| match e {
            AnalysisError::Condition(why) => refuse(format!("{}: {why}", body.name)),
            e => e,
        })
    };
    bodies.map(of).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stress_turns_with_its_axes() {
        let half = 0.5f64.sqrt();
        let axes = [
            DVec3::new(half, half, 0.0),
            DVec3::new(-half, half, 0.0),
            DVec3::Z,
        ];
        let got = turned([100.0, 0.0, 30.0], axes);
        let want = [50.0, 50.0, 30.0, 0.0, 0.0, 50.0];
        let off = got.iter().zip(want).map(|(a, b)| (a - b).abs());
        assert!(off.fold(0.0, kangal_field::larger) < 1e-12, "{got:?}");
    }
}
