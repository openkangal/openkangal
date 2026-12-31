// SPDX-License-Identifier: AGPL-3.0-or-later
//! The elements of a mesh of one or several blocks, counted one after the
//! other as the side sets count them. Design: `docs/design/element-shapes.md`,
//! "In the studies".

use crate::element::balance_rule;
use crate::FeError;
use kangal_field::{ElementType, Mesh};
use std::collections::HashMap;

/// The elements of all blocks of a mesh.
#[derive(Clone, Copy)]
pub(crate) struct Elements<'a>(&'a Mesh);

/// Refuses a mesh without elements, or with nodes that are not there.
pub(crate) fn solids(mesh: &Mesh) -> Result<Elements<'_>, FeError> {
    let out = Elements(mesh);
    if mesh.blocks.is_empty() {
        return Err(FeError::Unsupported);
    }
    if out.nodes().any(|n| n as usize >= mesh.nodes.len()) {
        return Err(FeError::BadReference);
    }
    Ok(out)
}

impl<'a> Elements<'a> {
    pub fn len(&self) -> usize {
        self.0.element_count()
    }

    pub fn ty(&self, e: usize) -> ElementType {
        self.0.element_type(e)
    }

    /// The nodes of element `e`.
    pub fn element(&self, e: usize) -> &'a [u32] {
        self.0.element(e)
    }

    /// Every element with its number, type and nodes.
    pub fn all(&self) -> impl Iterator<Item = (usize, ElementType, &'a [u32])> {
        self.0.elements()
    }

    /// The nodes of all elements, one element after the other.
    pub fn nodes(&self) -> impl Iterator<Item = u32> + 'a {
        self.0.blocks.iter().flat_map(|b| b.conn.iter().copied())
    }

    /// How many [`Elements::nodes`] gives.
    pub fn node_count(&self) -> usize {
        self.0.blocks.iter().map(|b| b.conn.len()).sum()
    }

    /// The corners among the nodes of element `e`.
    pub fn corners(&self, e: usize) -> &'a [u32] {
        let (ty, conn) = self.0.find_element(e).expect("an element of the mesh");
        &conn[..ty.corner_count()]
    }
}

/// Have all elements middle nodes?
pub(crate) fn is_parabolic(mesh: &Mesh) -> bool {
    mesh.blocks.iter().all(|b| b.ty.is_parabolic())
}

/// The points at which the stiffness of each element of a mesh is summed, and
/// with it all that has to balance it. A brick with 20 nodes takes 8 of them:
/// with 27 it locks when the material keeps its volume. With 8 it has six
/// forms besides the rigid ones that cost no energy. Neighbours along two
/// directions hold them; along one they do not: a row of bricks would bend
/// without a force. So a brick alone or in a row takes all 27.
pub(crate) struct Points {
    /// For each element; empty when no brick is alone or in a row.
    alone: Vec<bool>,
}

impl Points {
    pub fn of(mesh: &Mesh) -> Points {
        let brick = |ty: ElementType| ty == ElementType::Hex20;
        if !mesh.blocks.iter().any(|b| brick(b.ty)) {
            return Points { alone: Vec::new() };
        }
        let sides = |ty: ElementType, conn: &[u32]| {
            let four = ty.faces().iter().filter(|f| f.len() == 4);
            let key = |f: &&[usize]| {
                let mut key = [f[0], f[1], f[2], f[3]].map(|c| conn[c]);
                key.sort_unstable();
                key
            };
            four.map(|f| key(&&f[..])).collect::<Vec<[u32; 4]>>()
        };
        let mut times: HashMap<[u32; 4], u32> = HashMap::new();
        for (_, ty, conn) in mesh.elements() {
            for side in sides(ty, conn) {
                *times.entry(side).or_insert(0) += 1;
            }
        }
        let of = |(_, ty, conn): (usize, ElementType, &[u32])| {
            let mut held = sides(ty, conn);
            held.retain(|side| times[side] > 1);
            // Opposite sides, those of a row, share no corner.
            let meet = |a: &[u32; 4], b: &[u32; 4]| a != b && a.iter().any(|n| b.contains(n));
            let crosses = held.iter().any(|a| held.iter().any(|b| meet(a, b)));
            brick(ty) && !crosses
        };
        let alone: Vec<bool> = mesh.elements().map(of).collect();
        Points {
            alone: if alone.contains(&true) {
                alone
            } else {
                Vec::new()
            },
        }
    }

    /// Is element `e` a brick with 20 nodes without neighbours along two
    /// directions?
    pub fn alone(&self, e: usize) -> bool {
        self.alone.get(e).copied().unwrap_or(false)
    }

    /// The points of element `e` with their weights.
    pub fn rule(&self, e: usize, ty: ElementType) -> Vec<([f64; 3], f64)> {
        balance_rule(ty, self.alone(e))
    }
}

#[cfg(test)]
#[path = "elements_tests.rs"]
mod tests;
