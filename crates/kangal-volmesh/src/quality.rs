// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mesh measures: volume (curved Tet10 included), Jacobians, angles, and all
//! measures of every element ([`element_quality`]). Limits, histograms and
//! the verdict are in [`crate::quality_report`].
//!
//! Design: `docs/design/mesh-quality.md`.

use crate::predicates::{dihedral_range, radius_edge, volume6};
use crate::quality_more::{middle_offset, size_jumps, stretch, FLAT};
use crate::quality_shapes;
use glam::DVec3;
use kangal_field::solid::Solid;
use kangal_field::{ElementType, Mesh, TET_EDGES, TET_FACES};
use std::fmt;

/// The columns `dx/dξ_k` of a Tet10 at barycentric coordinates `l` (corners
/// 0..4, mid-edge nodes on `TET_EDGES`).
fn tet10_columns(x: &[DVec3; 10], l: [f64; 4]) -> [DVec3; 3] {
    // dL_i / dξ for L0 = 1 - ξ - η - ζ, L1 = ξ, L2 = η, L3 = ζ.
    let dl = [DVec3::new(-1.0, -1.0, -1.0), DVec3::X, DVec3::Y, DVec3::Z];
    let mut j = [DVec3::ZERO; 3]; // columns d x / d ξ_k
    let mut add = |p: DVec3, g: DVec3| {
        j[0] += p * g.x;
        j[1] += p * g.y;
        j[2] += p * g.z;
    };
    for i in 0..4 {
        add(x[i], dl[i] * (4.0 * l[i] - 1.0));
    }
    for (k, &(a, b)) in TET_EDGES.iter().enumerate() {
        add(x[4 + k], (dl[b] * l[a] + dl[a] * l[b]) * 4.0);
    }
    j
}

/// `det(dx/dξ)` of a Tet10 at barycentric coordinates `l`. Equals six times
/// the volume for a straight element.
pub fn tet10_det(x: &[DVec3; 10], l: [f64; 4]) -> f64 {
    let j = tet10_columns(x, l);
    j[0].dot(j[1].cross(j[2]))
}

/// Points where Jacobians are checked: corners, edge midpoints, face
/// centres and the centre.
pub fn check_points() -> Vec<[f64; 4]> {
    let mut out = Vec::new();
    for i in 0..4 {
        let mut l = [0.0; 4];
        l[i] = 1.0;
        out.push(l);
    }
    for &(a, b) in &TET_EDGES {
        let mut l = [0.0; 4];
        l[a] = 0.5;
        l[b] = 0.5;
        out.push(l);
    }
    for skip in 0..4 {
        let mut l = [1.0 / 3.0; 4];
        l[skip] = 0.0;
        out.push(l);
    }
    out.push([0.25; 4]);
    out
}

/// Smallest Jacobian over [`check_points`] divided by the straight one.
pub fn jacobian_ratio(x: &[DVec3; 10]) -> f64 {
    let straight = (x[1] - x[0]).dot((x[2] - x[0]).cross(x[3] - x[0]));
    if !(straight > 0.0) {
        return -1.0;
    }
    check_points()
        .into_iter()
        .map(|l| tet10_det(x, l))
        .fold(f64::INFINITY, f64::min)
        / straight
}

fn node(mesh: &Mesh, i: u32) -> DVec3 {
    DVec3::from(mesh.nodes[i as usize])
}

/// Signed volume of a Tet10 with a degree-3 rule, exact for the cubic
/// Jacobian of a curved element.
pub fn tet10_volume(x: &[DVec3; 10]) -> f64 {
    // Keast's 5-point rule (degree 3), weights sum to 1.
    let a = 0.5;
    let b = 1.0 / 6.0;
    let rule: [([f64; 4], f64); 5] = [
        ([0.25; 4], -0.8),
        ([a, b, b, b], 0.45),
        ([b, a, b, b], 0.45),
        ([b, b, a, b], 0.45),
        ([b, b, b, a], 0.45),
    ];
    rule.iter().map(|&(l, w)| w * tet10_det(x, l) / 6.0).sum()
}

fn corners(mesh: &Mesh, c: &[u32]) -> [DVec3; 4] {
    [0, 1, 2, 3].map(|i| node(mesh, c[i]))
}

fn tet10_nodes(mesh: &Mesh, c: &[u32]) -> [DVec3; 10] {
    std::array::from_fn(|i| node(mesh, c[i]))
}

/// Volume of all elements, those with bent faces included.
pub fn volume(mesh: &Mesh) -> f64 {
    let mut v = 0.0;
    for blk in &mesh.blocks {
        for e in 0..blk.len() {
            let c = blk.element(e);
            match blk.ty {
                ElementType::Tet4 => {
                    let p = corners(mesh, c);
                    v += volume6(p[0], p[1], p[2], p[3]) / 6.0;
                }
                ElementType::Tet10 => v += tet10_volume(&tet10_nodes(mesh, c)),
                _ => v += Solid::of(mesh, blk.ty, c).volume(),
            }
        }
    }
    v
}

/// Smallest and largest dihedral angle (degrees), largest radius-edge ratio
/// of the tetrahedra, and the count of elements below 10 degrees. Curved
/// sides do not count.
pub fn angles(mesh: &Mesh) -> (f64, f64, f64, usize) {
    let (mut lo, mut hi, mut re, mut bad) = (f64::INFINITY, 0.0f64, 0.0f64, 0);
    for (_, ty, c) in elements(mesh) {
        let (a, b) = if ty.is_tet() {
            let p = corners(mesh, c);
            re = re.max(radius_edge(p));
            dihedral_range(p)
        } else {
            let own = other_quality(mesh, ty, c);
            (own.min_dihedral, own.max_dihedral)
        };
        lo = lo.min(a);
        hi = hi.max(b);
        if a < 10.0 {
            bad += 1;
        }
    }
    (lo, hi, re, bad)
}

/// Largest error of [`scaled_jacobian`].
pub const SCALED_JACOBIAN_TOLERANCE: f64 = 0.01;

/// Smallest `det(dx/dξ)` anywhere in a Tet10, divided by that of the
/// straight-sided element on the same corners: 1 for a straight element, zero
/// or less where the element is folded, -1 if the corners themselves are flat
/// or inverted.
///
/// Unlike [`jacobian_ratio`], which looks at 15 points, this cannot overlook a
/// fold between them. The columns `dx/dξ_k` are linear in the element, so the
/// determinant is a cubic whose Bernstein coefficients bound it from below;
/// the element is halved until bound and values found agree within
/// [`SCALED_JACOBIAN_TOLERANCE`]. The minimum is exact if it is at a corner.
pub fn scaled_jacobian(x: &[DVec3; 10]) -> f64 {
    let straight = volume6(x[0], x[1], x[2], x[3]);
    if !(straight > 0.0) {
        return -1.0;
    }
    let root: [[DVec3; 3]; 4] = std::array::from_fn(|i| {
        let mut l = [0.0; 4];
        l[i] = 1.0;
        tet10_columns(x, l)
    });
    let tol = SCALED_JACOBIAN_TOLERANCE * straight;
    let mut best = f64::INFINITY;
    let mut open = vec![root];
    // Far more than any element needs; past it the bound itself is given,
    // which errs on the safe side.
    let mut left = 4000;
    while let Some(part) = open.pop() {
        let (bound, at_corners) = determinant_bounds(&part);
        best = best.min(at_corners);
        if bound >= best - tol {
            continue;
        }
        if left == 0 {
            best = best.min(bound);
            continue;
        }
        left -= 1;
        // Halve the edge along which the columns change most.
        let change = |&(a, b): &(usize, usize)| -> f64 {
            (0..3)
                .map(|k| part[a][k].distance_squared(part[b][k]))
                .sum()
        };
        let mut edge = TET_EDGES[0];
        for e in &TET_EDGES[1..] {
            if change(e) > change(&edge) {
                edge = *e;
            }
        }
        let mid: [DVec3; 3] = std::array::from_fn(|k| (part[edge.0][k] + part[edge.1][k]) * 0.5);
        for end in [edge.0, edge.1] {
            let mut half = part;
            half[end] = mid;
            open.push(half);
        }
    }
    best / straight
}

/// A lower bound of the determinant over a tet, and its smallest value at the
/// corners, from the columns `dx/dξ_k` at the four corners (linear between).
fn determinant_bounds(c: &[[DVec3; 3]; 4]) -> (f64, f64) {
    // The coefficient of a corner triple is the mean over its arrangements.
    let mut sum = [0.0; 64];
    let mut count = [0.0; 64];
    for i in 0..4 {
        for j in 0..4 {
            for k in 0..4 {
                let mut key = [i, j, k];
                key.sort_unstable();
                let at = key[0] * 16 + key[1] * 4 + key[2];
                sum[at] += c[i][0].dot(c[j][1].cross(c[k][2]));
                count[at] += 1.0;
            }
        }
    }
    let bound = (0..64)
        .filter(|&at| count[at] > 0.0)
        .map(|at| sum[at] / count[at])
        .fold(f64::INFINITY, f64::min);
    let at_corners = (0..4).map(|i| sum[i * 21]).fold(f64::INFINITY, f64::min);
    (bound, at_corners)
}

/// The measures of one element. Those of bricks, wedges and pyramids are in
/// `quality_shapes.rs`. Of a tetrahedron all but volume, scaled Jacobian, size jump
/// and the offset of the middle nodes are those of the straight-sided tet on the four corners;
/// those follow the curved element.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElementQuality {
    /// Smallest dihedral angle, degrees; 70.53 for the regular tet, 90 for a
    /// box, 0 flat.
    pub min_dihedral: f64,
    /// Largest dihedral angle, degrees; 70.53 for the regular tet, 180 flat.
    pub max_dihedral: f64,
    /// Longest edge over inscribed radius, scaled to 1 for the regular tet;
    /// infinite for a flat or inverted element.
    pub aspect_ratio: f64,
    /// Mean ratio `12 (3V)^(2/3) / Σ l²`: 1 for the regular tet, 0 for a flat
    /// or inverted element.
    pub shape: f64,
    /// [`scaled_jacobian`]; `None` for linear tetrahedra, which cannot fold.
    pub scaled_jacobian: Option<f64>,
    /// Signed volume, mm³.
    pub volume: f64,
    /// Longest over shortest edge; infinite if two corners coincide.
    pub edge_ratio: f64,
    /// `|T| |T⁻¹| / 3` of the map from the regular tet: 1 for that, infinite
    /// for a flat or inverted element.
    pub condition: f64,
    /// `√2 l³ / (12 V)` with the root mean square `l` of the edges: 1 for the
    /// regular tet, infinite for a flat or inverted element.
    pub edge_to_volume: f64,
    /// `6 √2 V` over the largest product of the three edges at a corner: 1
    /// for the regular tet, 0 flat, negative turned inside out.
    pub corner_jacobian: f64,
    /// The volume of the element and of a neighbour, the larger over the
    /// smaller: the largest of its sides. 1 for an element by itself.
    pub size_jump: f64,
    /// How far a middle node stands from the middle of its edge's corners,
    /// over their distance; `None` for linear elements.
    pub middle_offset: Option<f64>,
}

/// Why a mesh cannot be judged or shown.
#[derive(Clone, Debug, PartialEq)]
pub enum QualityError {
    /// The mesh has no element.
    Empty,
    /// The node list of a block is not a whole number of elements.
    BadBlock { block: usize },
    /// An element names a node that does not exist.
    MissingNode { element: usize, node: u32 },
    /// A node's coordinates are not finite numbers.
    BadNode { node: usize },
    /// A side set names an element or an element face that does not exist.
    BadSideSet { name: String },
    /// A limit is not a number, or the error limit comes before the warning.
    BadLimits(String),
    /// The cutting plane has no direction or no place.
    BadPlane,
    /// Measures or marks given for another number of elements than the mesh
    /// has.
    WrongLength { expected: usize, got: usize },
}

impl fmt::Display for QualityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            QualityError::Empty => write!(f, "the mesh has no elements"),
            QualityError::BadBlock { block } => {
                write!(f, "block {block} ends in the middle of an element")
            }
            QualityError::MissingNode { element, node } => {
                write!(f, "element {element} names node {node}, which is missing")
            }
            QualityError::BadNode { node } => {
                write!(f, "node {node} has no finite position")
            }
            QualityError::BadSideSet { name } => {
                write!(
                    f,
                    "the side set {name} names an element face that is missing"
                )
            }
            QualityError::BadLimits(what) => write!(f, "quality limits: {what}"),
            QualityError::BadPlane => write!(f, "the cutting plane has no direction"),
            QualityError::WrongLength { expected, got } => {
                write!(f, "{got} values given for {expected} elements")
            }
        }
    }
}

impl std::error::Error for QualityError {}

/// Refuse a mesh whose elements are missing or broken lists.
pub(crate) fn check_mesh(mesh: &Mesh) -> Result<(), QualityError> {
    if mesh.element_count() == 0 {
        return Err(QualityError::Empty);
    }
    for (block, b) in mesh.blocks.iter().enumerate() {
        if b.conn.len() % b.ty.node_count() != 0 {
            return Err(QualityError::BadBlock { block });
        }
    }
    if let Some(node) = mesh
        .nodes
        .iter()
        .position(|p| p.iter().any(|x| !x.is_finite()))
    {
        return Err(QualityError::BadNode { node });
    }
    for (element, _, c) in elements(mesh) {
        if let Some(&node) = c.iter().find(|&&n| n as usize >= mesh.nodes.len()) {
            return Err(QualityError::MissingNode { element, node });
        }
    }
    // The faces of each element, to look up the sides at once.
    let faces: Vec<u8> = (elements(mesh))
        .map(|(_, ty, _)| ty.faces().len() as u8)
        .collect();
    for (name, sides) in &mesh.side_sets {
        let there = |&(e, k): &(u32, u8)| faces.get(e as usize).is_some_and(|n| k < *n);
        if !sides.iter().all(there) {
            return Err(QualityError::BadSideSet { name: name.clone() });
        }
    }
    Ok(())
}

/// Every element with its number and nodes, counted through the blocks: the
/// numbers of the element and side sets.
pub(crate) fn elements(mesh: &Mesh) -> impl Iterator<Item = (usize, ElementType, &[u32])> {
    mesh.elements()
}

/// The measures of every element, counted through the blocks.
pub fn element_quality(mesh: &Mesh) -> Result<Vec<ElementQuality>, QualityError> {
    check_mesh(mesh)?;
    let mut out: Vec<ElementQuality> = elements(mesh)
        .map(|(_, ty, c)| match ty {
            ElementType::Tet10 => tet10_quality(&tet10_nodes(mesh, c)),
            ElementType::Tet4 => tet4_quality(corners(mesh, c)),
            _ => other_quality(mesh, ty, c),
        })
        .collect();
    let volumes: Vec<f64> = out.iter().map(|q| q.volume).collect();
    for (q, jump) in out.iter_mut().zip(size_jumps(mesh, &volumes)) {
        q.size_jump = jump;
    }
    Ok(out)
}

/// The measures of an element that is no tetrahedron.
fn other_quality(mesh: &Mesh, ty: ElementType, c: &[u32]) -> ElementQuality {
    let nodes: Vec<DVec3> = c.iter().map(|n| node(mesh, *n)).collect();
    quality_shapes::quality(&Solid::of(mesh, ty, c), ty, &nodes)
}

/// The measures of a straight-sided tet.
pub fn tet4_quality(p: [DVec3; 4]) -> ElementQuality {
    let (mut longest, mut shortest, mut squares) = (0.0f64, f64::INFINITY, 0.0);
    for &(a, b) in &TET_EDGES {
        let l = p[a].distance(p[b]);
        longest = longest.max(l);
        shortest = shortest.min(l);
        squares += l * l;
    }
    let edge_ratio = if shortest > 0.0 {
        longest / shortest
    } else {
        f64::INFINITY
    };
    let six_v = volume6(p[0], p[1], p[2], p[3]);
    // Within rounding of zero volume the face normals say nothing.
    if six_v.abs() <= 1e-14 * longest.powi(3) {
        return ElementQuality {
            min_dihedral: 0.0,
            max_dihedral: 180.0,
            aspect_ratio: f64::INFINITY,
            shape: 0.0,
            scaled_jacobian: None,
            volume: 0.0,
            edge_ratio,
            condition: FLAT.condition,
            edge_to_volume: FLAT.edge_to_volume,
            corner_jacobian: FLAT.corner_jacobian,
            size_jump: 1.0,
            middle_offset: None,
        };
    }
    let (min_dihedral, max_dihedral) = dihedral_range(p);
    let (aspect_ratio, shape) = if six_v > 0.0 {
        let area: f64 = TET_FACES
            .iter()
            .map(|f| (p[f[1]] - p[f[0]]).cross(p[f[2]] - p[f[0]]).length() * 0.5)
            .sum();
        let inscribed = 0.5 * six_v / area;
        (
            (longest / (24f64.sqrt() * inscribed)).max(1.0),
            (12.0 * (0.5 * six_v).powf(2.0 / 3.0) / squares).min(1.0),
        )
    } else {
        (f64::INFINITY, 0.0)
    };
    let more = stretch(p, six_v, squares);
    ElementQuality {
        min_dihedral,
        max_dihedral,
        aspect_ratio,
        shape,
        scaled_jacobian: None,
        volume: six_v / 6.0,
        edge_ratio,
        condition: more.condition,
        edge_to_volume: more.edge_to_volume,
        corner_jacobian: more.corner_jacobian,
        size_jump: 1.0,
        middle_offset: None,
    }
}

/// The measures of a parabolic tet.
pub fn tet10_quality(x: &[DVec3; 10]) -> ElementQuality {
    let straight = tet4_quality([x[0], x[1], x[2], x[3]]);
    ElementQuality {
        scaled_jacobian: Some(if straight.volume > 0.0 {
            scaled_jacobian(x)
        } else {
            -1.0
        }),
        volume: tet10_volume(x),
        middle_offset: Some(middle_offset(x)),
        ..straight
    }
}

#[cfg(test)]
#[path = "quality_tests.rs"]
mod tests;
