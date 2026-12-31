// SPDX-License-Identifier: AGPL-3.0-or-later
//! A force and a moment on edges, or on corners
//! (docs/design/analysis-options.md, "Edges and corners"). The force is even
//! along the edges; the moment, and what a force beside them turns, grows
//! with the distance from their middle, so that both sums are exact.
//!
//! The stress right at a loaded edge grows as the mesh gets finer; further
//! away it does not.

use super::check::refuse;
use super::loads::BodyLoad;
use super::Structure;
use crate::compute::{condition_error, solve_error};
use crate::{AnalysisError, Narrow};
use glam::{DMat3, DVec3};
use kangal_fe::conditions::{edge_segments, line_load};
use kangal_field::Mesh;

/// A part of the moment smaller than this against the whole counts as carried.
const LEFT: f64 = 1e-6;

/// What acts on edges or corners.
#[derive(Clone, Debug, PartialEq)]
pub struct EdgeLoad {
    /// Edges or corners, not both, each with the number of its body.
    pub on: Vec<(usize, Narrow)>,
    /// N.
    pub force: DVec3,
    /// N·mm.
    pub moment: DVec3,
    /// Where they act; `None`: in the middle of the edges.
    pub at: Option<DVec3>,
}

/// A node of a body with its place and its share.
struct Shared {
    body: usize,
    node: u32,
    place: DVec3,
    share: f64,
}

pub(super) fn check(structure: &Structure, load: &EdgeLoad) -> Result<(), AnalysisError> {
    if load.on.is_empty() {
        return Err(refuse("a load on edges has no edge".into()));
    }
    let there = |(b, n): &(usize, Narrow)| {
        let body = structure.bodies.get(*b);
        body.is_some_and(|b| n.is_of(b.solid))
    };
    if !load.on.iter().all(there) {
        return Err(refuse("a load stands on an edge that is not there".into()));
    }
    let corners = load.on.iter().filter(|(_, n)| is_corner(n)).count();
    if corners > 0 && corners < load.on.len() {
        return Err(refuse(
            "a load stands on edges and on corners, which share no force: make two loads".into(),
        ));
    }
    let finite = load.force.is_finite() && load.moment.is_finite();
    if finite && load.at.is_none_or(|p| p.is_finite()) {
        Ok(())
    } else {
        Err(AnalysisError::BadInput("the value of a load"))
    }
}

fn is_corner(n: &Narrow) -> bool {
    matches!(n, Narrow::Corner(_))
}

/// The nodes `load` stands on; the shares together are 1.
fn shared(
    structure: &Structure,
    meshes: &[Mesh],
    load: &EdgeLoad,
) -> Result<Vec<Shared>, AnalysisError> {
    let mut out = Vec::new();
    for &(body, narrow) in &load.on {
        let mesh = &meshes[body];
        let nodes = narrow.nodes(structure.bodies[body].solid, mesh);
        let nodes = nodes.map_err(solve_error)?;
        let mut add = |node: u32, share: f64| {
            let place = DVec3::from(mesh.nodes[node as usize]);
            out.push(Shared {
                body,
                node,
                place,
                share,
            });
        };
        if is_corner(&narrow) {
            nodes.into_iter().for_each(|n| add(n, 1.0));
            continue;
        }
        let segments = edge_segments(mesh, &nodes).map_err(condition_error)?;
        let even = line_load(mesh, &segments, |_| [1.0, 0.0, 0.0]).map_err(condition_error)?;
        let along = (0u32..).zip(even.values().chunks_exact(3));
        along
            .filter(|(_, f)| f[0] != 0.0)
            .for_each(|(n, f)| add(n, f[0]));
    }
    let all: f64 = out.iter().map(|s| s.share).sum();
    if !(all > 0.0) {
        return Err(refuse("the edges a load stands on have no length".into()));
    }
    out.iter_mut().for_each(|s| s.share /= all);
    Ok(out)
}

/// The field `turn` of forces `share × (turn × arm)` with the moment `couple`;
/// `None` when the nodes cannot carry it: they lie on one line, or are one
/// point.
fn turn_of(on: &[Shared], middle: DVec3, couple: DVec3) -> Option<DVec3> {
    if couple == DVec3::ZERO {
        return Some(DVec3::ZERO);
    }
    let mut spread = DMat3::ZERO;
    let mut size: f64 = 0.0;
    for s in on {
        let r = s.place - middle;
        let outer = DMat3::from_cols(r * r.x, r * r.y, r * r.z);
        spread += s.share * (DMat3::from_diagonal(DVec3::splat(r.length_squared())) - outer);
        size += s.share * r.length_squared();
    }
    if !(size > 0.0) {
        return None;
    }
    // Edges on one line carry no moment about it: a trace of stiffness there
    // keeps the equations solvable, and what is left tells.
    let firm = spread + DMat3::from_diagonal(DVec3::splat(1e-9 * size));
    let turn = firm.inverse() * couple;
    let left = (spread * turn - couple).length();
    (left <= LEFT * couple.length()).then_some(turn)
}

/// Adds the forces of `load` to those on the nodes of the bodies.
pub(super) fn add(
    structure: &Structure,
    meshes: &[Mesh],
    load: &EdgeLoad,
    out: &mut [BodyLoad],
) -> Result<(), AnalysisError> {
    let on = shared(structure, meshes, load)?;
    let middle: DVec3 = on.iter().map(|s| s.share * s.place).sum();
    let arm = load.at.map_or(DVec3::ZERO, |at| at - middle);
    let mut couple = load.moment + arm.cross(load.force);
    // Rounding of a force that acts in the middle is no moment.
    if couple.length() <= 1e-9 * arm.length() * load.force.length() {
        couple = DVec3::ZERO;
    }
    let turn = turn_of(&on, middle, couple).ok_or_else(|| {
        refuse(
            "a moment, or a force beside the edges it stands on, turns about the line these \
             edges lie on, which they cannot carry: take a face, or another edge as well"
                .into(),
        )
    })?;
    for s in on {
        let force = s.share * (load.force + turn.cross(s.place - middle));
        let at = 3 * s.node as usize;
        (0..3).for_each(|k| out[s.body].forces[at + k] += force[k]);
    }
    Ok(())
}
