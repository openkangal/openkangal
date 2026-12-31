// SPDX-License-Identifier: AGPL-3.0-or-later
//! Checks of a mesh before it is searched, mapped or taken from a file: node
//! ids, coordinates, orientation and the order of the middle nodes.
//! See docs/design/field-exchange.md.

use std::fmt;

use crate::shape::{length, midpoint, Tet, INNER};
use crate::solid::{corners, functions, node_place, stiffness_rule, Solid};
use crate::vec3::V3;
use crate::{cross, dot, sub, ElementType, Mesh};

/// Why a mesh cannot be used. Elements count over all blocks, from zero.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MeshFault {
    NoElements,
    /// Only tetrahedra are handled where this was asked.
    UnsupportedElement {
        ty: ElementType,
    },
    /// The connectivity of a block does not hold whole elements.
    BrokenBlock {
        block: usize,
    },
    UnknownNode {
        element: usize,
    },
    BadCoordinate {
        node: usize,
    },
    /// Flat, or corners ordered for a negative volume.
    NotPositive {
        element: usize,
    },
    /// The middle nodes are not in the order of [`ElementType::edges`], or fold
    /// the element over.
    MiddleNodes {
        element: usize,
    },
}

impl fmt::Display for MeshFault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MeshFault::NoElements => write!(f, "the mesh has no elements"),
            MeshFault::UnsupportedElement { ty } => {
                write!(
                    f,
                    "the mesh has {}; only tetrahedra can be used here",
                    ty.words()
                )
            }
            MeshFault::BrokenBlock { block } => {
                write!(f, "element block {block} ends inside an element")
            }
            MeshFault::UnknownNode { element } => {
                write!(f, "element {element} uses a node that does not exist")
            }
            MeshFault::BadCoordinate { node } => {
                write!(f, "node {node} has a coordinate that is not a number")
            }
            MeshFault::NotPositive { element } => {
                write!(f, "element {element} is flat or turned inside out")
            }
            MeshFault::MiddleNodes { element } => write!(
                f,
                "the middle nodes of element {element} are in the wrong order or fold it over"
            ),
        }
    }
}

impl std::error::Error for MeshFault {}

/// [`check_shapes`] for an engine that takes tetrahedra only: refuses every
/// other shape by its name.
pub fn check_elements(mesh: &Mesh) -> Result<(), MeshFault> {
    match mesh.blocks.iter().find(|b| !b.ty.is_tet()) {
        Some(b) => Err(MeshFault::UnsupportedElement { ty: b.ty }),
        None => check_shapes(mesh),
    }
}

/// Check that the elements, of any shape, have existing nodes and are turned
/// the right way out at their corners. The middle nodes are not looked at.
pub fn check_shapes(mesh: &Mesh) -> Result<(), MeshFault> {
    if mesh.element_count() == 0 {
        return Err(MeshFault::NoElements);
    }
    if let Some(node) = mesh
        .nodes
        .iter()
        .position(|p| p.iter().any(|v| !v.is_finite()))
    {
        return Err(MeshFault::BadCoordinate { node });
    }
    let mut element = 0;
    for (block, b) in mesh.blocks.iter().enumerate() {
        if b.conn.len() % b.ty.node_count() != 0 {
            return Err(MeshFault::BrokenBlock { block });
        }
        for e in 0..b.len() {
            let c = b.element(e);
            if c.iter().any(|&n| n as usize >= mesh.nodes.len()) {
                return Err(MeshFault::UnknownNode { element });
            }
            let p = |i: usize| mesh.nodes[c[i] as usize];
            let good = if b.ty.is_tet() {
                spans([sub(p(1), p(0)), sub(p(2), p(0)), sub(p(3), p(0))])
            } else {
                corners_fit(&Solid::of(mesh, b.ty, c).linear())
            };
            if !good {
                return Err(MeshFault::NotPositive { element });
            }
            element += 1;
        }
    }
    Ok(())
}

/// Do the three span a volume, the third on the side of the normal of the first
/// two?
fn spans([u, v, w]: [V3; 3]) -> bool {
    dot(u, cross(v, w)) > 1e-14 * length(u) * length(v) * length(w)
}

/// Is a linear element turned the right way out at each corner?
fn corners_fit(solid: &Solid) -> bool {
    let mut at = corners(solid.ty).iter();
    at.all(|p| spans(solid.along(&functions(solid.ty, *p).slopes)))
}

/// [`check_shapes`], and that the middle nodes of parabolic elements belong to
/// their edges in the order of [`ElementType::edges`]: for meshes from outside.
pub fn check_node_order(mesh: &Mesh) -> Result<(), MeshFault> {
    check_shapes(mesh)?;
    for (element, ty, conn) in mesh.elements() {
        if !ty.is_parabolic() {
            continue;
        }
        let x = conn
            .iter()
            .map(|n| mesh.nodes[*n as usize])
            .collect::<Vec<_>>();
        let good = on_their_edges(ty, &x)
            && if ty.is_tet() {
                tet_opens(&Tet::new(mesh, ty, conn))
            } else {
                opens(&Solid::of(mesh, ty, conn))
            };
        if !good {
            return Err(MeshFault::MiddleNodes { element });
        }
    }
    Ok(())
}

/// The Jacobian alone is not enough: some wrong orders keep it positive. A node
/// of another edge sits at the middle of that edge, or near it.
fn on_their_edges(ty: ElementType, x: &[V3]) -> bool {
    let middle: Vec<V3> = (ty.edges().iter())
        .map(|&(a, b)| midpoint(x[a], x[b]))
        .collect();
    let mut nodes = x[ty.corner_count()..].iter().enumerate();
    nodes.all(|(k, node)| {
        let own = length(sub(*node, middle[k]));
        let mut others = middle.iter().enumerate().filter(|(j, _)| *j != k);
        others.all(|(_, m)| length(sub(*node, *m)) >= 0.25 * own)
    })
}

/// Does it have a volume at its nodes and all through?
fn opens(solid: &Solid) -> bool {
    let nodes = (0..solid.count()).map(|n| node_place(solid.ty, n));
    let inside = stiffness_rule(solid.ty).into_iter().map(|(p, _)| p);
    nodes.chain(inside).all(|p| solid.det(p) > 0.0)
}

fn tet_opens(tet: &Tet) -> bool {
    (0..4)
        .map(|i| std::array::from_fn(|k| if k == i { 1.0 } else { 0.0 }))
        .chain(INNER)
        .all(|l| tet.jacobian(&l) > 0.0)
}
