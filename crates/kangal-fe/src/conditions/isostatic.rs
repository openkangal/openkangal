// SPDX-License-Identifier: AGPL-3.0-or-later
//! The smallest support that stops every rigid motion and strains nothing:
//! three nodes, six directions. For parts whose loads balance themselves,
//! and for free expansion. Design: `docs/design/fe-conditions.md`.

use super::motion::pieces;
use super::vector::{add, cross, dot, norm, perpendiculars, scale, sub, unit, V3};
use super::{solids, ConditionError, Supports};
use kangal_field::Mesh;
use std::collections::BTreeSet;

/// The support and the nodes it stands on, for the symbols in the view.
#[derive(Clone, Debug)]
pub struct Isostatic {
    pub supports: Supports,
    /// Held in three, two and one directions.
    pub nodes: [u32; 3],
}

/// Chooses three corner nodes far apart: the first is held in every
/// direction, the second across the line to the first, the third across the
/// plane of the three. The part can expand freely. The reactions are zero
/// when the loads balance; check that with
/// [`super::StaticSolution::balance`].
pub fn isostatic(mesh: &Mesh) -> Result<Isostatic, ConditionError> {
    let block = solids(mesh)?;
    match pieces(mesh)?.count {
        0 => return Err(ConditionError::Empty("elements")),
        1 => {}
        n => return Err(ConditionError::SeparatePieces(n)),
    }
    let corners: BTreeSet<u32> = (0..block.len())
        .flat_map(|e| block.corners(e).iter().copied())
        .collect();
    let at = |n: u32| mesh.nodes[n as usize];
    let farthest = |distance: &dyn Fn(V3) -> f64| {
        // The first of equal ones, so the choice is the same every time.
        let mut best = (0u32, -1.0);
        for &n in &corners {
            let d = distance(at(n));
            if d > best.1 * (1.0 + 1e-9) {
                best = (n, d);
            }
        }
        best
    };
    let sum = corners.iter().fold([0.0; 3], |s, &n| add(s, at(n)));
    let centre = scale(sum, 1.0 / corners.len() as f64);
    let (a, _) = farthest(&|p| norm(sub(p, centre)));
    let (b, length) = farthest(&|p| norm(sub(p, at(a))));
    let line = unit(sub(at(b), at(a))).ok_or(ConditionError::Degenerate)?;
    let across = |p: V3| {
        let d = sub(p, at(a));
        sub(d, scale(line, dot(d, line)))
    };
    let (c, height) = farthest(&|p| norm(across(p)));
    if !(height > 1e-6 * length) {
        return Err(ConditionError::Degenerate);
    }
    let mut supports = Supports::default();
    supports.clamp(mesh, &[a])?;
    for d in perpendiculars(line) {
        supports.hold(b, d, 0.0)?;
    }
    supports.hold(c, cross(line, across(at(c))), 0.0)?;
    Ok(Isostatic {
        supports,
        nodes: [a, b, c],
    })
}
