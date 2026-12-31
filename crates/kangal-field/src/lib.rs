// SPDX-License-Identifier: AGPL-3.0-or-later
//! Volume mesh data model shared by every simulation engine.
//!
//! A [`Mesh`] holds nodes, element blocks (one element type per block), named
//! node and element sets and named fields. There is no physics here and no
//! platform code, so it builds for wasm.
//!
//! # Element conventions
//!
//! Tet4 has four corner nodes `0..4`. Tet10 adds six mid-edge nodes `4..10`
//! on the edges listed in [`TET_EDGES`], in that order. Corner nodes must be
//! ordered so the element volume is positive. The other shapes follow the same
//! rule: [`ElementType`] has their nodes, edges and faces, [`solid`] their
//! shape functions.
//!
//! [`flat`] holds the mesh of a slice: a cut through a long body, or half the
//! section of a round one.

use element_type::face_key;
use std::collections::BTreeMap;
use vec3::{cross, dot, sub};

mod box_tree;
mod check;
pub mod edge;
mod element_type;
pub mod exchange;
pub mod flat;
pub mod follow;
mod gauss;
pub mod generate;
mod mapping;
pub mod mistakes;
mod nearest;
#[cfg(test)]
mod nearest_tests;
mod placed;
mod room_grid;
mod room_slopes;
pub mod scattered;
mod search;
mod sensitivity;
mod series;
mod shape;
mod skin_values;
pub mod solid;
mod streak;
pub mod tet;
mod two_results;
pub mod vec3;
mod wall;
#[cfg(test)]
mod wall_tests;

pub use check::{check_elements, check_node_order, check_shapes, MeshFault};
pub use element_type::ElementType;
pub use gauss::gauss;
pub use mapping::{
    FieldMap, LoadMap, MapError, MapOptions, MapReport, Mapped, Outside, PointReport, Totals,
};
pub use placed::PlacedHeat;
pub use room_grid::{RoomGrid, RoomLine, RoomPoint};
pub use search::{ElementSearch, Place};
pub use sensitivity::{Sensitivity, SensitivityMap};
pub use series::{FieldInfo, FieldSeries, Precision, SeriesError, Step, StepKind};
pub use shape::{element_volumes, local_slopes, node_volumes, shape_slopes, shape_values, Bary};
pub use skin_values::{NearSkin, SkinFault, SkinValues};
pub use streak::streak;
pub use two_results::Holding;
pub use wall::{WallLoad, WallMap, WallPiece, WallPoint, WallState, WallTriangle};

/// Corner-node pairs of the six mid-edge nodes `4..10` of a Tet10.
pub const TET_EDGES: [(usize, usize); 6] = [(0, 1), (1, 2), (2, 0), (0, 3), (1, 3), (2, 3)];

/// Corner triples of the four tet faces, ordered so the outward normal follows
/// the right-hand rule for a positively oriented element.
pub const TET_FACES: [[usize; 3]; 4] = [[1, 2, 3], [0, 3, 2], [0, 1, 3], [0, 2, 1]];

/// The larger of two numbers; NaN when one of them is none, which `f64::max`
/// would step over. For whatever a check is made of: a residual, a change
/// from round to round, a stress, a part that is used.
pub fn larger(a: f64, b: f64) -> f64 {
    if b > a || b.is_nan() {
        b
    } else {
        a
    }
}

/// The largest of `values`, at least 0; NaN when one of them is none: a check
/// made of the result then fails instead of passing.
pub fn largest(values: impl IntoIterator<Item = f64>) -> f64 {
    values.into_iter().fold(0.0, larger)
}

/// Index (`4..10`) of the mid-edge node between corners `a` and `b`.
///
/// # Panics
/// When `a` and `b` are not two different corners (`0..4`).
pub fn edge_node(a: usize, b: usize) -> usize {
    for (k, &(p, q)) in TET_EDGES.iter().enumerate() {
        if (p == a && q == b) || (p == b && q == a) {
            return 4 + k;
        }
    }
    panic!("corners {a} and {b} are not an edge");
}

/// A block of elements of one type; `conn` is flat, `node_count` per element.
#[derive(Clone, Debug)]
pub struct ElementBlock {
    pub ty: ElementType,
    pub conn: Vec<u32>,
}

impl ElementBlock {
    pub fn len(&self) -> usize {
        self.conn.len() / self.ty.node_count()
    }
    pub fn is_empty(&self) -> bool {
        self.conn.is_empty()
    }
    /// Node ids of element `e`.
    pub fn element(&self, e: usize) -> &[u32] {
        let n = self.ty.node_count();
        &self.conn[e * n..(e + 1) * n]
    }
}

/// Where a field lives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldLocation {
    /// One value per node.
    Node,
    /// One value per element, counted over all blocks.
    Element,
}

/// Field value shape; symmetric tensors use 6 Voigt components
/// `xx yy zz yz xz xy`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldKind {
    Scalar,
    Vector,
    Tensor,
}

impl FieldKind {
    pub fn components(self) -> usize {
        match self {
            FieldKind::Scalar => 1,
            FieldKind::Vector => 3,
            FieldKind::Tensor => 6,
        }
    }
}

/// A named array of values.
#[derive(Clone, Debug)]
pub struct Field {
    pub location: FieldLocation,
    pub kind: FieldKind,
    pub data: Vec<f64>,
}

/// A volume mesh with sets and fields. Node, element and side sets share
/// names when they describe the same geometry (a B-rep face's nodes, the
/// elements touching it and their faces on it).
#[derive(Clone, Debug, Default)]
pub struct Mesh {
    pub nodes: Vec<[f64; 3]>,
    pub blocks: Vec<ElementBlock>,
    pub node_sets: BTreeMap<String, Vec<u32>>,
    pub element_sets: BTreeMap<String, Vec<u32>>,
    /// Named sets of element faces `(element, local face)`: where face loads
    /// go. Elements count over all blocks, faces are numbered as in
    /// [`ElementType::faces`], which for tetrahedra is [`TET_FACES`].
    pub side_sets: BTreeMap<String, Vec<(u32, u8)>>,
    pub fields: BTreeMap<String, Field>,
}

/// Failure to store a field of the wrong size.
#[derive(Debug, PartialEq, Eq)]
pub struct FieldSizeError {
    pub expected: usize,
    pub got: usize,
}

impl Mesh {
    /// Total number of elements over all blocks.
    pub fn element_count(&self) -> usize {
        self.blocks.iter().map(|b| b.len()).sum()
    }

    /// Every element with its number, counted over all blocks, its type and
    /// its nodes.
    pub fn elements(&self) -> impl Iterator<Item = (usize, ElementType, &[u32])> {
        self.blocks
            .iter()
            .flat_map(|b| (0..b.len()).map(move |e| (b.ty, b.element(e))))
            .enumerate()
            .map(|(i, (ty, conn))| (i, ty, conn))
    }

    /// The type and the nodes of element `e`, counted over all blocks; `None`
    /// when there are not so many.
    pub fn find_element(&self, mut e: usize) -> Option<(ElementType, &[u32])> {
        for block in &self.blocks {
            if e < block.len() {
                return Some((block.ty, block.element(e)));
            }
            e -= block.len();
        }
        None
    }

    /// The nodes of element `e`, counted over all blocks.
    ///
    /// # Panics
    /// When there are not so many elements.
    pub fn element(&self, e: usize) -> &[u32] {
        self.find_element(e).expect("an element of the mesh").1
    }

    /// The type of element `e`, counted over all blocks.
    ///
    /// # Panics
    /// When there are not so many elements.
    pub fn element_type(&self, e: usize) -> ElementType {
        self.find_element(e).expect("an element of the mesh").0
    }

    /// The nodes of face `face` of element `e`: its corners, outward by the right
    /// hand, then the middles of its sides. `None` when there is no such face.
    pub fn face_nodes(&self, e: usize, face: usize) -> Option<Vec<u32>> {
        let (ty, conn) = self.find_element(e)?;
        (face < ty.faces().len())
            .then(|| ty.face_nodes(face).into_iter().map(|n| conn[n]).collect())
    }

    /// Face `face` of element `e` as flat triangles between its nodes, seen
    /// from outside; see [`ElementType::face_triangles`].
    pub fn face_triangles(&self, e: usize, face: usize) -> Vec<[u32; 3]> {
        let own = self.element(e);
        let cut = self.element_type(e).face_triangles(face).into_iter();
        cut.map(|t| t.map(|i| own[i])).collect()
    }

    /// The same between its corners alone.
    pub fn corner_triangles(&self, e: usize, face: usize) -> Vec<[u32; 3]> {
        let own = self.element(e);
        let cut = self.element_type(e).linear().face_triangles(face);
        cut.into_iter().map(|t| t.map(|i| own[i])).collect()
    }

    /// Store a field after checking its length against the mesh.
    pub fn set_field(
        &mut self,
        name: &str,
        location: FieldLocation,
        kind: FieldKind,
        data: Vec<f64>,
    ) -> Result<(), FieldSizeError> {
        let count = match location {
            FieldLocation::Node => self.nodes.len(),
            FieldLocation::Element => self.element_count(),
        };
        let expected = count * kind.components();
        if data.len() != expected {
            return Err(FieldSizeError {
                expected,
                got: data.len(),
            });
        }
        self.fields.insert(
            name.to_string(),
            Field {
                location,
                kind,
                data,
            },
        );
        Ok(())
    }

    /// Replace every node position by `f(position)`.
    pub fn map_nodes(&mut self, f: impl Fn([f64; 3]) -> [f64; 3]) {
        for p in &mut self.nodes {
            *p = f(*p);
        }
    }

    /// Signed volume of the straight-sided tet on corners `c`.
    pub fn tet_volume(&self, c: [u32; 4]) -> f64 {
        let p = |i: usize| self.nodes[c[i] as usize];
        let a = sub(p(1), p(0));
        let b = sub(p(2), p(0));
        let d = sub(p(3), p(0));
        dot(a, cross(b, d)) / 6.0
    }

    /// Faces owned by exactly one element of block `block`, as
    /// `(element, local face)` pairs. Faces follow [`ElementType::faces`]. Of
    /// a mesh of several blocks [`Mesh::outer_faces`] gives the skin.
    pub fn boundary_faces(&self, block: usize) -> Vec<(usize, usize)> {
        let b = &self.blocks[block];
        let mut map: BTreeMap<[u32; 4], Vec<(usize, usize)>> = BTreeMap::new();
        for e in 0..b.len() {
            let conn = b.element(e);
            for (f, corners) in b.ty.faces().iter().enumerate() {
                map.entry(face_key(conn, corners)).or_default().push((e, f));
            }
        }
        map.into_values()
            .filter(|v| v.len() == 1)
            .map(|v| v[0])
            .collect()
    }

    /// The faces that belong to one element only, over all blocks, as `(element,
    /// local face)` in rising order. Where a four-sided face lies on two
    /// triangles the shapes do not fit, and all three are among them.
    pub fn outer_faces(&self) -> Vec<(u32, u8)> {
        let mut faces = Vec::with_capacity(4 * self.element_count());
        for (element, ty, conn) in self.elements() {
            for (f, corners) in ty.faces().iter().enumerate() {
                faces.push((face_key(conn, corners), element as u32, f as u8));
            }
        }
        faces.sort_unstable();
        let mut out: Vec<(u32, u8)> = faces
            .chunk_by(|a, b| a.0 == b.0)
            .filter(|run| run.len() == 1)
            .map(|run| (run[0].1, run[0].2))
            .collect();
        out.sort_unstable();
        out
    }

    /// Convert a Tet4 block to Tet10: [`Mesh::to_parabolic`] of tetrahedra.
    ///
    /// # Panics
    /// When a block holds other elements than Tet4.
    pub fn to_tet10(&self) -> Mesh {
        let tets = self.blocks.iter().all(|b| b.ty == ElementType::Tet4);
        assert!(tets, "to_tet10 needs Tet4 blocks");
        self.to_parabolic()
    }

    /// The same elements with middle nodes, which neighbours of any shape
    /// share, at the middles of the edges. Node sets gain the middle nodes
    /// whose two ends are both in the set; fields are dropped because their
    /// size changes.
    ///
    /// # Panics
    /// When a block has middle nodes already.
    pub fn to_parabolic(&self) -> Mesh {
        let mut out = Mesh {
            nodes: self.nodes.clone(),
            node_sets: self.node_sets.clone(),
            element_sets: self.element_sets.clone(),
            side_sets: self.side_sets.clone(),
            ..Mesh::default()
        };
        let mut mids: BTreeMap<(u32, u32), u32> = BTreeMap::new();
        for blk in &self.blocks {
            assert!(!blk.ty.is_parabolic(), "to_parabolic needs linear blocks");
            let ty = blk.ty.parabolic();
            let mut conn = Vec::with_capacity(blk.len() * ty.node_count());
            for e in 0..blk.len() {
                let c = blk.element(e);
                conn.extend_from_slice(c);
                for &(a, b) in ty.edges() {
                    let (i, j) = (c[a], c[b]);
                    let key = (i.min(j), i.max(j));
                    let id = *mids.entry(key).or_insert_with(|| {
                        let (p, q) = (out.nodes[i as usize], out.nodes[j as usize]);
                        out.nodes.push([
                            0.5 * (p[0] + q[0]),
                            0.5 * (p[1] + q[1]),
                            0.5 * (p[2] + q[2]),
                        ]);
                        (out.nodes.len() - 1) as u32
                    });
                    conn.push(id);
                }
            }
            out.blocks.push(ElementBlock { ty, conn });
        }
        // A mid-edge node joins every node set that holds both edge ends, so
        // face sets (planes, boundary patches) stay complete.
        for set in out.node_sets.values_mut() {
            let members: std::collections::BTreeSet<u32> = set.iter().copied().collect();
            for (&(i, j), &mid) in &mids {
                if members.contains(&i) && members.contains(&j) {
                    set.push(mid);
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_largest_keeps_what_is_no_number() {
        assert_eq!(largest([1.0, 3.0, -7.0]), 3.0);
        assert_eq!(largest([-1.0]), 0.0);
        assert_eq!(largest([2.0, f64::INFINITY]), f64::INFINITY);
        for at in 0..3 {
            let mut all = [1.0, 2.0, 3.0];
            all[at] = f64::NAN;
            assert!(largest(all).is_nan(), "at {at}");
        }
        assert!(larger(f64::NAN, 1.0).is_nan() && larger(1.0, f64::NAN).is_nan());
    }

    #[test]
    fn box_volume_and_boundary() {
        let m = generate::box_tet4(&[0.0, 1.0, 3.0], &[0.0, 2.0], &[0.0, 1.0, 2.0]);
        let vol: f64 = (0..m.element_count())
            .map(|e| {
                let c = m.blocks[0].element(e);
                m.tet_volume([c[0], c[1], c[2], c[3]])
            })
            .sum();
        assert!((vol - 3.0 * 2.0 * 2.0).abs() < 1e-12);
        let mut min = f64::MAX;
        for e in 0..m.element_count() {
            let c = m.blocks[0].element(e);
            min = min.min(m.tet_volume([c[0], c[1], c[2], c[3]]));
        }
        assert!(min > 0.0);
        // 2x1x2 cells: boundary quads 2*(2*1)+2*(2*2)+2*(1*2)=16, 2 tris each.
        assert_eq!(m.boundary_faces(0).len(), 32);
    }

    #[test]
    fn tet10_shares_midnodes() {
        let m = generate::box_tet4(&[0.0, 1.0], &[0.0, 1.0], &[0.0, 1.0]).to_tet10();
        // 8 corners + 12 cube edges + 6 face diagonals + 1 body diagonal.
        assert_eq!(m.nodes.len(), 27);
        assert_eq!(m.blocks[0].ty, ElementType::Tet10);
    }

    #[test]
    fn field_size_checked() {
        let mut m = generate::box_tet4(&[0.0, 1.0], &[0.0, 1.0], &[0.0, 1.0]);
        assert!(m
            .set_field("u", FieldLocation::Node, FieldKind::Vector, vec![0.0; 24])
            .is_ok());
        assert!(m
            .set_field("u", FieldLocation::Node, FieldKind::Vector, vec![0.0; 5])
            .is_err());
    }
}
