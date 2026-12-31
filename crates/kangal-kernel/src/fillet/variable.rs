// SPDX-License-Identifier: AGPL-3.0-or-later
//! Variable radius edge fillet, the kernel operation of the Variable Radius
//! Fillet feature (docs/design/fillet-variable.md).
//!
//! The radius is given at points of the filleted edges (their vertices
//! and points between) and follows a [`LawKind`] along each tangent chain
//! between them. Every chain is filleted by B-rep surgery: closed chains
//! by the general sweep (`general`), open ones that end on faces square
//! to them by `open`.

use super::general::{self, Chain, GeneralError, Kind, LawSpec};
use super::{FilletError, FilletFace, FilletOptions, Filleted, LawKind};
use crate::brep::{EdgeId, Solid};
use crate::check::check_solid;
use crate::dressup::propagate;
use crate::tol;
use glam::DVec3;

/// The radii of a variable fillet.
#[derive(Clone, Debug, PartialEq)]
pub struct VariableRadius {
    /// The radius where a chain ends (at a vertex no point is given for),
    /// and along a closed chain without points.
    pub radius: f64,
    /// Points on the edges with their radii. A point belongs to the chain
    /// whose edge passes through it.
    pub points: Vec<(DVec3, f64)>,
    /// How the radius varies between the points.
    pub law: LawKind,
}

/// How far from an edge a point of [`VariableRadius::points`] may lie.
const ON_EDGE: f64 = 1e-4;

/// Fillets `edges` of `solid` with a radius varying along them (see the
/// module docs). Tangent-continuous neighbours are filleted too unless
/// `options` asks for Minimal propagation.
pub fn fillet_variable(
    solid: &Solid,
    edges: &[EdgeId],
    radii: &VariableRadius,
    options: &FilletOptions,
) -> Result<Filleted, FilletError> {
    crate::diag::refused(
        module_path!(),
        "variable fillet",
        variable_in(solid, edges, radii, options),
    )
}

/// The points of `radii` that lie on `chain`.
pub(super) fn points_on(solid: &Solid, chain: &Chain, radii: &VariableRadius) -> Vec<(DVec3, f64)> {
    let on = |p: DVec3| {
        chain.edges.iter().any(|&g| {
            let c = &solid.edges[g];
            let t = c.curve.project_in(p, c.t0, c.t1);
            c.eval(t).distance(p) <= ON_EDGE
        })
    };
    radii.points.iter().copied().filter(|p| on(p.0)).collect()
}

/// The refusal of a point that belongs to none of the filleted edges.
pub(super) fn off_the_edges(solid: &Solid, edge: EdgeId) -> FilletError {
    FilletError::Unsupported {
        edge,
        faces: solid.edge_faces(edge),
        what: "a point of the variable radius is not on a filleted edge",
    }
}

fn variable_in(
    solid: &Solid,
    edges: &[EdgeId],
    radii: &VariableRadius,
    options: &FilletOptions,
) -> Result<Filleted, FilletError> {
    let good = |r: f64| r.is_finite() && r > 10.0 * tol::LINEAR && r < tol::MODEL_SIZE;
    if !good(radii.radius) || radii.points.iter().any(|p| !good(p.1)) {
        return Err(FilletError::BadRadius);
    }
    if edges.is_empty() {
        return Err(FilletError::NoEdges);
    }
    check_solid(solid).map_err(FilletError::InvalidInput)?;
    if let Some(&e) = edges.iter().find(|&&e| e >= solid.edges.len()) {
        return Err(FilletError::UnknownEdge(e));
    }
    let mut list: Vec<EdgeId> = Vec::new();
    for &e in edges {
        if !list.contains(&e) {
            list.push(e);
        }
    }
    if !options.minimal {
        list = propagate(solid, &list);
    }
    // The chains, each with its points.
    let mut chains: Vec<(Chain, Vec<(DVec3, f64)>)> = Vec::new();
    for &e in &list {
        if chains.iter().any(|c| c.0.edges.contains(&e)) {
            continue;
        }
        let chain =
            general::chain_through(solid, e, true).map_err(|what| FilletError::Unsupported {
                edge: e,
                faces: solid.edge_faces(e),
                what,
            })?;
        if let Some(&g) = chain.edges.iter().find(|g| !list.contains(g)) {
            return Err(FilletError::Unsupported {
                edge: g,
                faces: solid.edge_faces(g),
                what: "a variable radius fillet runs along whole tangent chains (Minimal propagation stops inside this one)",
            });
        }
        let points = points_on(solid, &chain, radii);
        chains.push((chain, points));
    }
    let placed: Vec<&(DVec3, f64)> = chains.iter().flat_map(|c| &c.1).collect();
    if radii.points.iter().any(|p| !placed.contains(&p)) {
        return Err(off_the_edges(solid, list[0]));
    }
    // Chains meeting at a vertex would need a corner.
    for (i, (a, _)) in chains.iter().enumerate() {
        for (b, _) in &chains[i + 1..] {
            let ends = |c: &Chain| {
                c.edges
                    .iter()
                    .flat_map(|&g| [solid.edges[g].start, solid.edges[g].end])
                    .collect::<Vec<_>>()
            };
            let eb = ends(b);
            if let Some(vertex) = ends(a).into_iter().find(|v| eb.contains(v)) {
                return Err(FilletError::UnsupportedVertex {
                    vertex,
                    faces: solid.vertex_faces(vertex),
                    what: "variable radius fillets meeting at a corner are not supported yet",
                });
            }
        }
    }
    let mut faces: Vec<FilletFace> = (0..solid.faces.len())
        .map(|face| FilletFace::Input {
            face,
            modified: false,
        })
        .collect();
    let mut current = solid.clone();
    for (chain, points) in &chains {
        let here = general::locate(solid, chain, &current).ok_or(FilletError::DoesNotFit {
            faces: chain.faces(),
        })?;
        let spec = LawSpec {
            points: points.clone(),
            kind: radii.law,
            end: radii.radius,
        };
        let made = if here.closed {
            general::sweep_chain_law(&current, &here, Kind::Fillet(radii.radius), Some(&spec))
                .map(|(s, f, _)| (s, f))
        } else {
            super::open::sweep_open(&current, &here, Kind::Fillet(radii.radius), Some(&spec))
        };
        let (s, face) = made.map_err(|e| match e {
            GeneralError::Unsupported(what) => FilletError::Unsupported {
                edge: chain.edges[0],
                faces: chain.faces(),
                what,
            },
            GeneralError::DoesNotFit(f) => FilletError::DoesNotFit { faces: f },
            GeneralError::Invalid(d) => FilletError::InvalidResult(d),
        })?;
        for f in here.faces() {
            if let Some(FilletFace::Input { modified, .. }) = faces.get_mut(f) {
                *modified = true;
            }
        }
        debug_assert_eq!(face, faces.len());
        faces.push(FilletFace::Fillet {
            edge: chain.edges[0],
            merged: chain.edges[1..].to_vec(),
        });
        current = s;
    }
    Ok(Filleted {
        solid: current,
        faces,
        edges: list,
    })
}
