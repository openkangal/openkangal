// SPDX-License-Identifier: AGPL-3.0-or-later
//! Why a stress may have no limit at a place: a sharp inner corner, the
//! border of a support, or the border between two materials at the surface.
//! It is read off the mesh, so it also warns before the first refinement.
//!
//! Design: `docs/design/error-estimate.md`.

use super::skin_edges::{degrees, sides, Edges, SkinFace};
use super::{check_regions, distance, dot, region_of, sub, tet_block, EstimateError};
use kangal_field::{edge_node, ElementType, Mesh, TET_FACES};
use std::collections::BTreeSet;

/// A reason for a value without limit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cause {
    /// An edge with more than 180 degrees of material around it.
    InnerCorner { degrees: f64 },
    /// The border between held and free nodes.
    SupportBorder,
    /// Two materials meet at the surface.
    MaterialBorder,
}

impl std::fmt::Display for Cause {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Cause::InnerCorner { degrees } => {
                write!(f, "a sharp inner corner ({degrees:.0} degrees of material)")
            }
            Cause::SupportBorder => write!(f, "the border of a support"),
            Cause::MaterialBorder => write!(f, "the border between two materials"),
        }
    }
}

/// An edge of the mesh skin with material on more than half its turn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InnerCorner {
    pub nodes: [u32; 2],
    /// Angle of the material, over 180 degrees.
    pub degrees: f64,
}

/// Degrees from flat at which an inner corner counts as sharp.
pub const SHARP_TURN: f64 = 40.0;

/// All inner corners that turn by at least `turn_degrees` from a flat
/// surface. Parabolic elements are judged by their curved faces, so a hole
/// is no corner; linear ones turn by the element angle, so take more than
/// that (40 suits the mesher's default).
pub fn inner_corners(mesh: &Mesh, turn_degrees: f64) -> Result<Vec<InnerCorner>, EstimateError> {
    let edges = sides(&mesh.nodes, &faces_of(mesh, &skin(mesh)?));
    Ok(corners(&edges, turn_degrees))
}

/// The possible causes within `reach` of a place, in the order of [`Cause`]. `held` are the nodes of the
/// supports, `regions` the material region of each element (empty: one).
pub fn causes_at(
    mesh: &Mesh,
    place: [f64; 3],
    reach: f64,
    held: &[u32],
    regions: &[u32],
) -> Result<Vec<Cause>, EstimateError> {
    let block = tet_block(mesh)?;
    check_regions(regions, block.len())?;
    let faces = skin(mesh)?;
    let near = |[a, b]: [u32; 2]| {
        segment_distance(place, mesh.nodes[a as usize], mesh.nodes[b as usize]) <= reach
    };
    let mut edges = sides(&mesh.nodes, &faces_of(mesh, &faces));
    edges.retain(|&k, _| near(k));

    let mut out = Vec::new();
    let sharpest = corners(&edges, SHARP_TURN)
        .into_iter()
        .map(|c| c.degrees)
        .fold(0.0, f64::max);
    if sharpest > 0.0 {
        out.push(Cause::InnerCorner { degrees: sharpest });
    }
    // A support ends where a free skin face meets held nodes.
    let held: BTreeSet<u32> = held.iter().copied().collect();
    let ends_here = faces.iter().any(|&(e, f)| {
        let c = TET_FACES[f].map(|i| block.element(e)[i]);
        let is_held = c.map(|n| held.contains(&n));
        is_held.contains(&false)
            && (0..3).any(|i| is_held[i] && distance(mesh.nodes[c[i] as usize], place) <= reach)
    });
    if ends_here {
        out.push(Cause::SupportBorder);
    }
    let region = |face: usize| region_of(regions, faces[face].0);
    if edges
        .values()
        .any(|s| s.iter().any(|x| region(x.face) != region(s[0].face)))
    {
        out.push(Cause::MaterialBorder);
    }
    Ok(out)
}

/// The skin of a checked mesh, as `(element, local face)`.
fn skin(mesh: &Mesh) -> Result<Vec<(usize, usize)>, EstimateError> {
    tet_block(mesh)?;
    Ok(mesh.boundary_faces(0))
}

fn corners(edges: &Edges, turn_degrees: f64) -> Vec<InnerCorner> {
    edges
        .iter()
        .filter_map(|(&nodes, sides)| {
            let [p, q] = sides.as_slice() else {
                return None;
            };
            let degrees = degrees(p, q)?;
            (degrees >= 180.0 + turn_degrees).then_some(InnerCorner { nodes, degrees })
        })
        .collect()
}

/// The faces of the skin with their nodes.
fn faces_of(mesh: &Mesh, faces: &[(usize, usize)]) -> Vec<SkinFace> {
    let block = &mesh.blocks[0];
    let of = |&(e, f): &(usize, usize)| {
        let conn = block.element(e);
        let [a, b, c] = TET_FACES[f];
        let middles = [(a, b), (b, c), (c, a)].map(|(i, j)| edge_node(i, j));
        SkinFace {
            corners: [a, b, c].map(|i| conn[i]),
            middles: (block.ty == ElementType::Tet10).then(|| middles.map(|i| conn[i])),
        }
    };
    faces.iter().map(of).collect()
}

/// How far `p` is from the line from `a` to `b`.
pub fn segment_distance(p: [f64; 3], a: [f64; 3], b: [f64; 3]) -> f64 {
    let (ab, ap) = (sub(b, a), sub(p, a));
    let t = (dot(ap, ab) / dot(ab, ab).max(f64::MIN_POSITIVE)).clamp(0.0, 1.0);
    distance(p, [0, 1, 2].map(|i| a[i] + t * ab[i]))
}
