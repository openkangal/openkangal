// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bricks, wedges and pyramids cut into tetrahedra, for a crack that is to be
//! opened between them (docs/design/cracks.md, "In the mesh"). Every face with
//! four sides is cut from the corner with the lowest number, so both elements
//! at it cut it the same way, and each element is filled from its own lowest
//! corner to the triangles of the faces that do not touch it (J. Dompierre,
//! P. Labbé, M.-G. Vallet and R. Camarero, "How to subdivide pyramids, prisms
//! and hexahedra into tetrahedra", 1999). No corner is added.

use super::net::{edge, triangle, Edge, Triangle};
use crate::error::CrackError;
use glam::DVec3;
use kangal_field::solid::{centre, functions};
use kangal_field::{ElementBlock, ElementType, Mesh, TET_EDGES, TET_FACES};
use std::borrow::Cow;
use std::collections::BTreeMap;

/// `mesh` as one block of tetrahedra, with its side sets; itself when it is
/// one.
pub(super) fn into_tetrahedra(mesh: &Mesh) -> Result<Cow<'_, Mesh>, CrackError> {
    let refuse = |why: &str| Err(CrackError::Mesh(why.into()));
    match mesh.blocks.as_slice() {
        [] => return refuse("the body has no elements to put a crack into"),
        [one] if one.ty.is_tet() => return Ok(Cow::Borrowed(mesh)),
        _ => {}
    }
    let parabolic = mesh.blocks[0].ty.is_parabolic();
    if mesh.blocks.iter().any(|b| b.ty.is_parabolic() != parabolic) {
        return refuse("elements with and without middle nodes cannot be cut for one crack");
    }
    let ty = match parabolic {
        true => ElementType::Tet10,
        false => ElementType::Tet4,
    };
    let mut cut = Cut {
        mesh,
        nodes: mesh.nodes.clone(),
        middles: BTreeMap::new(),
    };
    let mut conn: Vec<u32> = Vec::new();
    // The sides of tetrahedra that each side of an element became.
    let mut became: BTreeMap<(u32, u8), Vec<(u32, u8)>> = BTreeMap::new();
    for (e, own, nodes) in mesh.elements() {
        let mut of: BTreeMap<Triangle, u8> = BTreeMap::new();
        for (side, face) in own.faces().iter().enumerate() {
            for t in triangles(nodes, face) {
                of.insert(triangle(t.map(|i| nodes[i])), side as u8);
            }
        }
        for tet in tetrahedra(own, nodes) {
            let numbers = tet.map(|i| nodes[i]);
            let [a, b, c, d] = numbers.map(|n| DVec3::from(mesh.nodes[n as usize]));
            if !((b - a).cross(c - a).dot(d - a) > 0.0) {
                return refuse(
                    "an element of this mesh is too skew to be cut into tetrahedra for the \
                     crack: mesh the body with tetrahedra",
                );
            }
            let new = (conn.len() / ty.node_count()) as u32;
            conn.extend(numbers);
            if parabolic {
                for (i, j) in TET_EDGES {
                    conn.push(cut.middle(own, nodes, (tet[i], tet[j])));
                }
            }
            for (side, f) in TET_FACES.iter().enumerate() {
                if let Some(old) = of.get(&triangle(f.map(|i| numbers[i]))) {
                    let all = became.entry((e as u32, *old)).or_default();
                    all.push((new, side as u8));
                }
            }
        }
    }
    let sets = mesh.side_sets.iter().map(|(name, sides)| {
        let all = sides.iter().filter_map(|s| became.get(s)).flatten();
        (name.clone(), all.copied().collect())
    });
    Ok(Cow::Owned(Mesh {
        side_sets: sets.collect(),
        nodes: cut.nodes,
        blocks: vec![ElementBlock { ty, conn }],
        ..Mesh::default()
    }))
}

/// A face cut from its corner with the lowest number, the triangles turned
/// like the face. Corners by their place in the element.
fn triangles(nodes: &[u32], face: &[usize]) -> Vec<[usize; 3]> {
    let count = face.len();
    let lowest = (0..count).min_by_key(|i| nodes[face[*i]]).unwrap_or(0);
    let at = |i: usize| face[(lowest + i) % count];
    (1..count - 1).map(|i| [at(0), at(i), at(i + 1)]).collect()
}

fn tetrahedra(ty: ElementType, nodes: &[u32]) -> Vec<[usize; 4]> {
    let corners = 0..ty.corner_count();
    let top = corners.min_by_key(|i| nodes[*i]).unwrap_or(0);
    let away = ty.faces().iter().filter(|f| !f.contains(&top));
    away.flat_map(|f| triangles(nodes, f))
        .map(|[a, b, c]| [top, a, b, c])
        .collect()
}

struct Cut<'a> {
    mesh: &'a Mesh,
    nodes: Vec<[f64; 3]>,
    /// Of the new edges, across a face or through an element.
    middles: BTreeMap<Edge, u32>,
}

impl Cut<'_> {
    /// The middle node between two corners of an element: its own at an edge,
    /// else a new one in the middle of the face or of the element.
    fn middle(&mut self, ty: ElementType, conn: &[u32], (a, b): (usize, usize)) -> u32 {
        if let Some(own) = ty.middle(a, b) {
            return conn[own];
        }
        let key = edge(conn[a], conn[b]);
        if let Some(known) = self.middles.get(&key) {
            return *known;
        }
        let place = |i: usize| DVec3::from(self.mesh.nodes[conn[i] as usize]);
        let across = |f: &&[usize]| f.contains(&a) && f.contains(&b);
        let at = match ty.faces().iter().position(across) {
            // The functions of a face with eight nodes in its middle.
            Some(face) => {
                let own = ty.face_nodes(face);
                let sum = |own: &[usize]| own.iter().map(|i| place(*i)).sum::<DVec3>();
                0.5 * sum(&own[4..]) - 0.25 * sum(&own[..4])
            }
            None => {
                let n = functions(ty, centre(ty)).n;
                (0..conn.len()).map(|i| n[i] * place(i)).sum()
            }
        };
        let new = self.nodes.len() as u32;
        self.nodes.push(at.to_array());
        self.middles.insert(key, new);
        new
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_field::generate::{box_mixed, linspace, Cell};

    /// A row of all shapes, with every outer side in one set.
    fn row(parabolic: bool) -> Mesh {
        let across = linspace(0.0, 2.0, 2);
        let cells = [Cell::Wedges, Cell::Brick, Cell::Joint, Cell::Tets];
        let mut mesh = box_mixed(&linspace(0.0, 4.0, 4), &across, &across, |[i, _, _]| {
            cells[i]
        });
        if parabolic {
            mesh = mesh.to_parabolic();
        }
        mesh.side_sets.insert("skin".into(), mesh.outer_faces());
        mesh
    }

    fn volume(mesh: &Mesh) -> f64 {
        let of =
            |(_, _, c): (usize, ElementType, &[u32])| mesh.tet_volume([c[0], c[1], c[2], c[3]]);
        mesh.elements().map(of).sum()
    }

    /// Nothing is lost and no gap opens: the volume is that of the box, and
    /// the free sides are those of the skin, in its set.
    #[test]
    fn all_shapes_become_tetrahedra_that_fit() {
        for parabolic in [false, true] {
            let whole = row(parabolic);
            let cut = into_tetrahedra(&whole).unwrap();
            assert_eq!(cut.blocks.len(), 1);
            assert!((volume(&cut) - 16.0).abs() < 1e-12, "{}", volume(&cut));
            let mut set = cut.side_sets["skin"].clone();
            set.sort_unstable();
            assert_eq!(set, cut.outer_faces());
            let area: f64 = set.iter().map(|&(e, f)| size(&cut, e, f)).sum();
            assert!((area - 40.0).abs() < 1e-12, "{area}");
            // Straight elements stay straight.
            for (_, ty, c) in cut.elements().filter(|e| e.1.is_parabolic()) {
                for &(a, b) in ty.edges() {
                    let at = |i: usize| DVec3::from(cut.nodes[c[i] as usize]);
                    let middle = at(ty.middle(a, b).unwrap());
                    assert!(middle.distance(0.5 * (at(a) + at(b))) < 1e-12);
                }
            }
        }
    }

    fn size(mesh: &Mesh, e: u32, side: u8) -> f64 {
        let own = mesh.element(e as usize);
        let place = |i: usize| DVec3::from(mesh.nodes[own[i] as usize]);
        let [a, b, c] = TET_FACES[side as usize].map(place);
        0.5 * (b - a).cross(c - a).length()
    }

    #[test]
    fn each_shape_has_its_number_of_tetrahedra() {
        for (ty, want) in [
            (ElementType::Tet4, 1),
            (ElementType::Pyramid5, 2),
            (ElementType::Wedge6, 3),
            (ElementType::Hex8, 6),
        ] {
            let count = ty.corner_count() as u32;
            // Whichever corner is the lowest.
            for turn in 0..count {
                let nodes: Vec<u32> = (0..count).map(|i| (i + turn) % count).collect();
                assert_eq!(tetrahedra(ty, &nodes).len(), want, "{ty:?} {turn}");
            }
        }
    }

    #[test]
    fn a_mesh_of_tetrahedra_is_left_as_it_is() {
        let line = linspace(0.0, 1.0, 1);
        let mesh = kangal_field::generate::box_tet4(&line, &line, &line);
        assert!(matches!(into_tetrahedra(&mesh), Ok(Cow::Borrowed(_))));
        assert!(into_tetrahedra(&Mesh::default()).is_err());
    }
}
