// SPDX-License-Identifier: AGPL-3.0-or-later
//! Finer elements beside a weld: what a seam bends with is what the plates
//! turn by right beside it, and elements larger than its throat do not show
//! that (docs/design/mesh-connections.md, "The mesh beside a seam").

use crate::analysis::{Behaviour, Region, WeldForm};
use crate::analysis_bodies::{Joining, Taking};
use crate::analysis_case::region;
use crate::joint_kinds::{line_given, sides_of};
use crate::welds::lines::welds;
use glam::DVec3;
use kangal_analysis::structure::WeldShape;
use kangal_analysis::{Influence, MeshSpec};
use kangal_kernel::brep::Solid;

/// The elements are this small up to so many throats from the seam.
const REACH: f64 = 2.0;
/// A butt weld goes through its plates: two elements over their thickness.
const THROUGH: f64 = 0.5;
/// No more elements than this along the seams of one connection: a very long
/// one gets larger ones.
const MOST: f64 = 1000.0;
/// A bent line is followed by straight regions that leave it by no more than
/// this many throats.
const OFF: f64 = 0.5;

/// Gives the bodies on either side of each weld that asks for it small
/// elements along its seams. A weld that is not found is left to the solution,
/// which says why.
pub(crate) fn refine_beside(on: &[Taking], joined: &[Joining], specs: &mut [(&Solid, MeshSpec)]) {
    for j in joined {
        let Behaviour::Weld(values) = j.connection.behaviour else {
            continue;
        };
        if !values.fine || matches!(values.form, WeldForm::Spots { .. }) {
            continue;
        }
        let Ok((bodies, sides)) = sides_of(on, j) else {
            continue;
        };
        let Ok(given) = line_given(on, bodies, j.connection) else {
            continue;
        };
        let Ok(lines) = welds(values.form, &sides, &given) else {
            continue;
        };
        let shapes: Vec<&WeldShape> = lines.iter().map(|l| &l.shape).collect();
        let along = along(&shapes);
        for body in bodies {
            specs[body].1.detail.influences.extend(&along);
        }
    }
}

/// The regions along seams of these shapes.
fn along(seams: &[&WeldShape]) -> Vec<Influence> {
    let seams: Vec<(&[DVec3], f64, f64)> = (seams.iter())
        .filter_map(|s| match s {
            WeldShape::Fillet { path, throat } => Some((&path[..], *throat, *throat)),
            WeldShape::Butt { path, throat, .. } => Some((&path[..], *throat, THROUGH * throat)),
            WeldShape::Spots { .. } => None,
        })
        .collect();
    let long: f64 = (seams.iter())
        .flat_map(|s| s.0.windows(2))
        .map(|w| w[0].distance(w[1]))
        .sum();
    let mut out = Vec::new();
    for (path, throat, size) in seams {
        let size = size.max(long / MOST);
        let radius = REACH * throat.max(size);
        for [from, to] in straight(path, OFF * throat) {
            let ends = [from, to].map(|p| p.to_array());
            out.extend(
                region(Region::Cylinder { ends, radius }).map(|region| Influence { region, size }),
            );
        }
    }
    out
}

/// The line `path` as a few straight pieces that leave none of its points
/// farther than `off` away.
fn straight(path: &[DVec3], off: f64) -> Vec<[DVec3; 2]> {
    let mut out = Vec::new();
    let mut from = 0;
    while from + 1 < path.len() {
        let mut to = from + 1;
        while to + 1 < path.len() && near(&path[from..=to + 1], off) {
            to += 1;
        }
        out.push([path[from], path[to]]);
        from = to;
    }
    out
}

/// Do all points lie within `off` of the line from the first to the last?
fn near(points: &[DVec3], off: f64) -> bool {
    let (first, last) = (points[0], points[points.len() - 1]);
    let Some(way) = (last - first).try_normalize() else {
        return false;
    };
    let long = first.distance(last);
    points.iter().all(|p| {
        let part = (*p - first).dot(way).clamp(0.0, long);
        (first + part * way).distance(*p) <= off
    })
}

#[cfg(test)]
#[path = "weld_sizes_tests.rs"]
mod tests;
