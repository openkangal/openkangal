// SPDX-License-Identifier: AGPL-3.0-or-later
//! The shapes an element can have and how its nodes, edges and faces are
//! numbered. Design: `docs/design/element-shapes.md`.

use crate::TET_EDGES;

/// Element types a block may hold. Corners come first, then, in the parabolic
/// types, a middle node for each edge in the order of [`ElementType::edges`].
/// Which engine computes which type is the engine's to say; one that does not
/// know a type refuses it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ElementType {
    Tet4,
    Tet10,
    /// A brick: the corners of its lower side, then those of the upper one
    /// above them, both anticlockwise seen from above.
    Hex8,
    Hex20,
    /// A wedge: a triangle, anticlockwise seen from above, then the one above.
    Wedge6,
    Wedge15,
    /// A pyramid: its base, anticlockwise seen from above, then its top.
    Pyramid5,
    Pyramid13,
}

const BRICK_EDGES: [(usize, usize); 12] = [
    (0, 1),
    (1, 2),
    (2, 3),
    (3, 0),
    (4, 5),
    (5, 6),
    (6, 7),
    (7, 4),
    (0, 4),
    (1, 5),
    (2, 6),
    (3, 7),
];
const WEDGE_EDGES: [(usize, usize); 9] = [
    (0, 1),
    (1, 2),
    (2, 0),
    (3, 4),
    (4, 5),
    (5, 3),
    (0, 3),
    (1, 4),
    (2, 5),
];
const PYRAMID_EDGES: [(usize, usize); 8] = [
    (0, 1),
    (1, 2),
    (2, 3),
    (3, 0),
    (0, 4),
    (1, 4),
    (2, 4),
    (3, 4),
];

/// The faces of [`crate::TET_FACES`].
const TET: [&[usize]; 4] = [&[1, 2, 3], &[0, 3, 2], &[0, 1, 3], &[0, 2, 1]];
const BRICK: [&[usize]; 6] = [
    &[0, 3, 2, 1],
    &[4, 5, 6, 7],
    &[0, 1, 5, 4],
    &[1, 2, 6, 5],
    &[2, 3, 7, 6],
    &[3, 0, 4, 7],
];
const WEDGE: [&[usize]; 5] = [
    &[0, 2, 1],
    &[3, 4, 5],
    &[0, 1, 4, 3],
    &[1, 2, 5, 4],
    &[2, 0, 3, 5],
];
const PYRAMID: [&[usize]; 5] = [
    &[0, 3, 2, 1],
    &[0, 1, 4],
    &[1, 2, 4],
    &[2, 3, 4],
    &[3, 0, 4],
];

impl ElementType {
    pub const ALL: [ElementType; 8] = [
        ElementType::Tet4,
        ElementType::Tet10,
        ElementType::Hex8,
        ElementType::Hex20,
        ElementType::Wedge6,
        ElementType::Wedge15,
        ElementType::Pyramid5,
        ElementType::Pyramid13,
    ];

    /// Number of nodes of one element.
    pub fn node_count(self) -> usize {
        match self {
            ElementType::Tet4 => 4,
            ElementType::Tet10 => 10,
            ElementType::Hex8 => 8,
            ElementType::Hex20 => 20,
            ElementType::Wedge6 => 6,
            ElementType::Wedge15 => 15,
            ElementType::Pyramid5 => 5,
            ElementType::Pyramid13 => 13,
        }
    }

    pub fn corner_count(self) -> usize {
        self.linear().node_count()
    }

    pub fn is_tet(self) -> bool {
        matches!(self, ElementType::Tet4 | ElementType::Tet10)
    }

    /// Does it have middle nodes?
    pub fn is_parabolic(self) -> bool {
        self != self.linear()
    }

    /// The same shape without middle nodes.
    pub fn linear(self) -> ElementType {
        match self {
            ElementType::Tet4 | ElementType::Tet10 => ElementType::Tet4,
            ElementType::Hex8 | ElementType::Hex20 => ElementType::Hex8,
            ElementType::Wedge6 | ElementType::Wedge15 => ElementType::Wedge6,
            ElementType::Pyramid5 | ElementType::Pyramid13 => ElementType::Pyramid5,
        }
    }

    /// The same shape with middle nodes.
    pub fn parabolic(self) -> ElementType {
        match self {
            ElementType::Tet4 | ElementType::Tet10 => ElementType::Tet10,
            ElementType::Hex8 | ElementType::Hex20 => ElementType::Hex20,
            ElementType::Wedge6 | ElementType::Wedge15 => ElementType::Wedge15,
            ElementType::Pyramid5 | ElementType::Pyramid13 => ElementType::Pyramid13,
        }
    }

    /// The corners at the two ends of each edge.
    pub fn edges(self) -> &'static [(usize, usize)] {
        match self.linear() {
            ElementType::Hex8 => &BRICK_EDGES,
            ElementType::Wedge6 => &WEDGE_EDGES,
            ElementType::Pyramid5 => &PYRAMID_EDGES,
            _ => &TET_EDGES,
        }
    }

    /// The three or four corners of each face, anticlockwise seen from
    /// outside.
    pub fn faces(self) -> &'static [&'static [usize]] {
        match self.linear() {
            ElementType::Hex8 => &BRICK,
            ElementType::Wedge6 => &WEDGE,
            ElementType::Pyramid5 => &PYRAMID,
            _ => &TET,
        }
    }

    /// The middle node between the corners `a` and `b`; `None` when they share
    /// no edge or the type has no middle nodes.
    pub fn middle(self, a: usize, b: usize) -> Option<usize> {
        let edges = self.is_parabolic().then(|| self.edges())?;
        let at = edges.iter().position(|e| *e == (a, b) || *e == (b, a))?;
        Some(self.corner_count() + at)
    }

    /// The nodes of face `face`: its corners, then the middles of its edges,
    /// the first after the first corner.
    pub fn face_nodes(self, face: usize) -> Vec<usize> {
        let corners = self.faces()[face];
        let after = corners.iter().cycle().skip(1);
        let middles = corners.iter().zip(after);
        let middles = middles.filter_map(|(a, b)| self.middle(*a, *b));
        corners.iter().copied().chain(middles).collect()
    }

    /// Face `face` as flat triangles between its nodes, seen from outside: one
    /// of three corners, two of four, and more through the middle nodes.
    pub fn face_triangles(self, face: usize) -> Vec<[usize; 3]> {
        match self.face_nodes(face)[..] {
            [a, b, c, ab, bc, ca] => vec![[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]],
            [a, b, c, d] => vec![[a, b, c], [a, c, d]],
            [a, b, c, d, ab, bc, cd, da] => vec![
                [a, ab, da],
                [ab, b, bc],
                [bc, c, cd],
                [cd, d, da],
                [ab, bc, cd],
                [ab, cd, da],
            ],
            ref own => vec![[own[0], own[1], own[2]]],
        }
    }

    /// What it is called in messages.
    pub fn words(self) -> &'static str {
        match self {
            ElementType::Tet4 => "tetrahedra with 4 nodes",
            ElementType::Tet10 => "tetrahedra with 10 nodes",
            ElementType::Hex8 => "bricks with 8 nodes",
            ElementType::Hex20 => "bricks with 20 nodes",
            ElementType::Wedge6 => "wedges with 6 nodes",
            ElementType::Wedge15 => "wedges with 15 nodes",
            ElementType::Pyramid5 => "pyramids with 5 nodes",
            ElementType::Pyramid13 => "pyramids with 13 nodes",
        }
    }
}

/// The corners of a face as one key, the same from both sides. The last place
/// of a triangle is empty.
pub(crate) fn face_key(conn: &[u32], corners: &[usize]) -> [u32; 4] {
    let mut key = [u32::MAX; 4];
    for (k, c) in key.iter_mut().zip(corners) {
        *k = conn[*c];
    }
    key.sort_unstable();
    key
}
