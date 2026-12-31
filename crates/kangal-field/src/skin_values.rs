// SPDX-License-Identifier: AGPL-3.0-or-later
//! Values on the skin of one mesh, read at places near it: a pressure
//! computed on the walls of a flow for the faces of a part with a mesh of
//! its own (docs/design/field-exchange.md).

use crate::box_tree::BoxTree;
use crate::nearest::on_triangle;
use crate::shape::{length, Aabb};
use crate::{cross, dot, sub};

/// Triangles with a value at each node.
pub struct SkinValues {
    corners: Vec<[[f64; 3]; 3]>,
    values: Vec<[f64; 3]>,
    tree: BoxTree,
}

/// What is read at a place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NearSkin {
    pub value: f64,
    /// How far the nearest point of the skin is, mm.
    pub away: f64,
    /// Out of the solid there, length one; zero for a triangle without area.
    pub normal: [f64; 3],
}

/// Why there is nothing to read from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkinFault {
    /// A triangle names a node that is not there.
    Node,
    /// Not every node has a value that is a number.
    Value,
    /// There is no triangle.
    Empty,
}

impl std::fmt::Display for SkinFault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            SkinFault::Node => "a triangle of the skin names a node that is not there",
            SkinFault::Value => "not every node of the skin has a value",
            SkinFault::Empty => "the skin has no triangles",
        })
    }
}

impl std::error::Error for SkinFault {}

impl SkinValues {
    pub fn new(
        nodes: &[[f64; 3]],
        triangles: &[[u32; 3]],
        values: &[f64],
    ) -> Result<SkinValues, SkinFault> {
        if triangles.is_empty() {
            return Err(SkinFault::Empty);
        }
        if values.len() != nodes.len() {
            return Err(SkinFault::Value);
        }
        let (mut corners, mut own) = (Vec::new(), Vec::new());
        for t in triangles {
            let t = t.map(|n| n as usize);
            if t.iter().any(|n| *n >= nodes.len()) {
                return Err(SkinFault::Node);
            }
            corners.push(t.map(|n| nodes[n]));
            own.push(t.map(|n| values[n]));
        }
        if own.iter().flatten().any(|v| !v.is_finite()) {
            return Err(SkinFault::Value);
        }
        let boxes = corners.iter().map(box_of).collect();
        Ok(SkinValues {
            corners,
            values: own,
            tree: BoxTree::new(boxes),
        })
    }

    /// The value at the point of the skin nearest to `p`; none for a point
    /// that is not a number.
    pub fn near(&self, p: [f64; 3]) -> Option<NearSkin> {
        if p.iter().any(|v| !v.is_finite()) {
            return None;
        }
        let place = |i: u32| {
            let t = &self.corners[i as usize];
            let l = on_triangle(p, t);
            let at: [f64; 3] =
                std::array::from_fn(|k| l[0] * t[0][k] + l[1] * t[1][k] + l[2] * t[2][k]);
            (l, length(sub(p, at)))
        };
        let (i, away) = self.tree.nearest(p, |i| place(i).1)?;
        let (l, _) = place(i);
        let own = self.values[i as usize];
        let t = &self.corners[i as usize];
        let normal = cross(sub(t[1], t[0]), sub(t[2], t[0]));
        let size = length(normal);
        Some(NearSkin {
            value: dot(l, own),
            away,
            normal: if size > 0.0 {
                normal.map(|v| v / size)
            } else {
                [0.0; 3]
            },
        })
    }

    /// The mean length of the edges, mm: how fine the skin is.
    pub fn size(&self) -> f64 {
        let edges = |t: &[[f64; 3]; 3]| {
            let of = |a: usize, b: usize| length(sub(t[a], t[b]));
            of(0, 1) + of(1, 2) + of(2, 0)
        };
        self.corners.iter().map(edges).sum::<f64>() / (3 * self.corners.len()) as f64
    }
}

fn box_of(t: &[[f64; 3]; 3]) -> Aabb {
    let mut out = Aabb::EMPTY;
    t.iter().for_each(|p| out.add(*p));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A square of 10 by 10 at z = 0 with the value x.
    fn square() -> SkinValues {
        let nodes = [
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [10.0, 10.0, 0.0],
            [0.0, 10.0, 0.0],
        ];
        let values = nodes.map(|n| n[0]);
        SkinValues::new(&nodes, &[[0, 1, 2], [0, 2, 3]], &values).unwrap()
    }

    #[test]
    fn a_value_is_read_between_the_nodes_and_beside_the_skin() {
        let s = square();
        let n = s.near([3.0, 8.0, 0.5]).unwrap();
        assert!((n.value - 3.0).abs() < 1e-12 && (n.away - 0.5).abs() < 1e-12);
        assert_eq!(n.normal, [0.0, 0.0, 1.0]);
        // Outside the edge the nearest point of the edge counts.
        let n = s.near([12.0, 5.0, 0.0]).unwrap();
        assert!((n.value - 10.0).abs() < 1e-12 && (n.away - 2.0).abs() < 1e-12);
        assert_eq!(s.near([f64::NAN, 0.0, 0.0]), None);
        assert!(s.size() > 10.0 && s.size() < 14.2);
    }

    #[test]
    fn a_skin_without_its_values_is_refused() {
        let nodes = [[0.0; 3]; 3];
        let new = |t: &[[u32; 3]], v: &[f64]| SkinValues::new(&nodes, t, v).err();
        assert_eq!(new(&[], &[0.0; 3]), Some(SkinFault::Empty));
        assert_eq!(new(&[[0, 1, 3]], &[0.0; 3]), Some(SkinFault::Node));
        assert_eq!(new(&[[0, 1, 2]], &[0.0; 2]), Some(SkinFault::Value));
        assert_eq!(
            new(&[[0, 1, 2]], &[0.0, 0.0, f64::NAN]),
            Some(SkinFault::Value)
        );
    }
}
