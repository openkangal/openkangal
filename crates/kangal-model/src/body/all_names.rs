// SPDX-License-Identifier: AGPL-3.0-or-later
//! The names of every edge and vertex of a body at once. One name asked for
//! alone ([`Named::name_of`]) goes over the whole body to find its
//! neighbours; asked for one by one, the names of a bladed wheel took a
//! minute.

use super::{geometric_order, Named};
use crate::naming::{Meet, SubName, SubRef};
use glam::DVec3;
use std::collections::HashMap;

/// The names of all faces, edges and vertices of a body, by index.
#[derive(Clone, Debug)]
pub struct AllNames {
    pub faces: Vec<SubName>,
    pub edges: Vec<SubName>,
    pub vertices: Vec<SubName>,
}

impl AllNames {
    /// The name of `sub`, as [`Named::name_of`] gives it.
    pub fn of(&self, sub: SubRef) -> &SubName {
        match sub {
            SubRef::Face(f) => &self.faces[f],
            SubRef::Edge(e) => &self.edges[e],
            SubRef::Vertex(v) => &self.vertices[v],
        }
    }
}

impl Named<'_> {
    /// The names of all faces, edges and vertices, in a few passes over the
    /// body.
    pub fn all_names(&self) -> AllNames {
        let at = self.vertex_faces();
        let around = self.around_all(true);
        let edges = (self.numbers(&around, SubRef::Edge).into_iter().enumerate())
            .map(|(e, k)| {
                let meet = Meet::nth(self.around_related(&around[e], &around[e]), k);
                SubName::Edge(meet.with_ends(self.ends_among(e, &around[e], &at)))
            })
            .collect();
        let around = self.around_all(false);
        let vertices = (self
            .numbers(&around, SubRef::Vertex)
            .into_iter()
            .enumerate())
        .map(|(v, k)| SubName::Vertex(Meet::nth(self.around_related(&around[v], &around[v]), k)))
        .collect();
        AllNames {
            faces: self.faces.iter().map(|f| SubName::Face(*f)).collect(),
            edges,
            vertices,
        }
    }

    /// The number of each edge (vertex) among those between the same faces:
    /// 0 for one alone, else 1, 2, ... in geometric order.
    fn numbers(&self, around: &[Vec<usize>], sub: fn(usize) -> SubRef) -> Vec<u32> {
        let mut twins: HashMap<&[usize], Vec<usize>> = HashMap::new();
        for (i, faces) in around.iter().enumerate() {
            twins.entry(faces).or_default().push(i);
        }
        let mut numbers = vec![0; around.len()];
        for group in twins.values().filter(|g| g.len() > 1) {
            let spots: Vec<DVec3> = group.iter().map(|&i| self.spot(sub(i))).collect();
            for (k, at) in (1..).zip(geometric_order(&spots)) {
                numbers[group[at]] = k;
            }
        }
        numbers
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::Body;
    use crate::doc::FeatureId;
    use crate::naming::{FaceName, Role};
    use crate::sketch::ElementId;
    use kangal_kernel::boolean::intersect;
    use kangal_kernel::geom::Frame;
    use kangal_kernel::primitive::{make_box, make_cylinder};

    /// Every name is the one asked for alone, those numbered among edges
    /// between the same faces included.
    #[test]
    fn all_names_at_once_are_the_names_one_by_one() {
        let block = make_box(&Frame::WORLD, 3.0, 4.0, 5.0).unwrap();
        // A rod with a flat: two edges lie between the round and the flat.
        let rod = make_cylinder(&Frame::WORLD, 2.0, 5.0).unwrap();
        let from = Frame {
            origin: DVec3::new(-1.0, -9.0, -9.0),
            ..Frame::WORLD
        };
        let keep = make_box(&from, 18.0, 18.0, 18.0).unwrap();
        let flat = intersect(&rod, &keep).unwrap().solid().unwrap().clone();
        let mut numbered = 0;
        for solid in [block, rod, flat] {
            let names = (0..solid.faces.len() as u32)
                .map(|f| FaceName::new(FeatureId(1), Role::Side, ElementId(f), 0))
                .collect();
            let body = Body::new(solid, names);
            let (named, all) = (body.named(), body.named().all_names());
            assert_eq!(all.edges.len(), body.solid.edges.len());
            assert_eq!(all.vertices.len(), body.solid.vertices.len());
            let subs = (0..body.solid.faces.len())
                .map(SubRef::Face)
                .chain((0..body.solid.edges.len()).map(SubRef::Edge))
                .chain((0..body.solid.vertices.len()).map(SubRef::Vertex));
            numbered += (all.edges.iter())
                .filter(|n| matches!(n, SubName::Edge(m) if m.k > 0))
                .count();
            for sub in subs {
                let alone = named.name_of(sub);
                assert_eq!(*all.of(sub), alone, "{sub:?}");
                // Names compare without their ends.
                if let (SubName::Edge(a), SubName::Edge(b)) = (all.of(sub), &alone) {
                    assert_eq!(a.ends, b.ends, "{sub:?}");
                }
            }
        }
        assert!(numbered >= 2, "edges between the same faces: {numbered}");
    }
}
