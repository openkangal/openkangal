// SPDX-License-Identifier: AGPL-3.0-or-later
//! A mesh taken apart: what of it lies beyond a plane, and a part of its
//! elements as a mesh of its own (docs/design/impact-cases.md, "A piece that
//! breaks off"). The break follows the sides of the elements, so both parts
//! together are the whole and results on the whole hold on the parts.

use crate::Meshed;
use glam::DVec3;
use kangal_field::{ElementBlock, ElementType, Mesh};
use std::collections::BTreeMap;

/// Some of the elements of a mesh with the nodes they need.
#[derive(Clone, Debug)]
pub struct Part {
    pub meshed: Meshed,
    /// The number each of its nodes has in the whole.
    pub nodes: Vec<u32>,
}

/// The element that stands for the group of `e`.
fn root(groups: &mut [usize], mut e: usize) -> usize {
    while groups[e] != e {
        groups[e] = groups[groups[e]];
        e = groups[e];
    }
    e
}

/// For each of the elements `taken` the one that stands for all it hangs
/// together with by common nodes.
pub(crate) fn lumps(mesh: &Mesh, taken: &[bool]) -> Vec<Option<usize>> {
    let count = mesh.element_count();
    let mut groups: Vec<usize> = (0..count).collect();
    let mut first: Vec<Option<usize>> = vec![None; mesh.nodes.len()];
    let own = || mesh.elements().filter(move |(e, _, _)| taken[*e]);
    for (e, _, conn) in own() {
        for &n in conn {
            match first[n as usize] {
                None => first[n as usize] = Some(e),
                Some(other) => {
                    let [a, b] = [e, other].map(|e| root(&mut groups, e));
                    groups[a] = b;
                }
            }
        }
    }
    let mut out = vec![None; count];
    for (e, _, _) in own() {
        out[e] = Some(root(&mut groups, e));
    }
    out
}

/// The middle of the corners of each element.
pub(crate) fn middles(mesh: &Mesh) -> Vec<DVec3> {
    let of = |(_, ty, conn): (usize, ElementType, &[u32])| {
        let own = conn[..ty.corner_count()].iter();
        let sum: DVec3 = own.map(|n| DVec3::from(mesh.nodes[*n as usize])).sum();
        sum / ty.corner_count() as f64
    };
    mesh.elements().map(of).collect()
}

/// The elements `taken` with the same nodes; blocks without any are left out.
pub(crate) fn only(mesh: &Mesh, taken: &[bool]) -> Vec<ElementBlock> {
    let mut rest = taken;
    let mut out = Vec::with_capacity(mesh.blocks.len());
    for block in &mesh.blocks {
        let (own, after) = rest.split_at(block.len());
        rest = after;
        let kept = (0..block.len()).filter(|e| own[*e]);
        let conn: Vec<u32> = kept.flat_map(|e| block.element(e)).copied().collect();
        if !conn.is_empty() {
            out.push(ElementBlock { ty: block.ty, conn });
        }
    }
    out
}

impl Meshed {
    /// Which elements lie with their middle beyond the plane through `at`
    /// square to `toward`; with `of` only those that hang together with the
    /// one there nearest to that place.
    pub fn beyond(&self, at: DVec3, toward: DVec3, of: Option<DVec3>) -> Vec<bool> {
        let mesh = &*self.mesh;
        let middles = middles(mesh);
        let all: Vec<bool> = middles
            .iter()
            .map(|m| (*m - at).dot(toward) > 0.0)
            .collect();
        let Some(of) = of else { return all };
        let there = (0..all.len()).filter(|e| all[*e]);
        let far = |e: &usize| middles[*e].distance_squared(of);
        let nearest = there.min_by(|a, b| far(a).total_cmp(&far(b)));
        let Some(nearest) = nearest else { return all };
        let lumps = lumps(mesh, &all);
        lumps
            .iter()
            .map(|l| l.is_some() && *l == lumps[nearest])
            .collect()
    }

    /// The elements `taken` as a mesh of their own; `None` without any. It
    /// knows the faces of the solid as the whole does, those it has nothing
    /// of as empty ones.
    pub fn part(&self, taken: &[bool]) -> Option<Part> {
        let whole = &*self.mesh;
        let mut blocks = only(whole, taken);
        if blocks.is_empty() {
            return None;
        }
        let elements = (0..taken.len()).filter(|e| taken[*e]);
        let mut there = vec![false; whole.nodes.len()];
        for n in blocks.iter().flat_map(|b| &b.conn) {
            there[*n as usize] = true;
        }
        let nodes: Vec<u32> = (0..whole.nodes.len() as u32)
            .filter(|n| there[*n as usize])
            .collect();
        let node: BTreeMap<u32, u32> = nodes.iter().copied().zip(0..).collect();
        let element: BTreeMap<u32, u32> = elements.map(|e| e as u32).zip(0..).collect();
        let known = |own: &BTreeMap<u32, u32>, set: &[u32]| -> Vec<u32> {
            set.iter().filter_map(|i| own.get(i).copied()).collect()
        };
        let sides = |set: &[(u32, u8)]| -> Vec<(u32, u8)> {
            let own = set.iter().filter_map(|(e, s)| Some((*element.get(e)?, *s)));
            own.collect()
        };
        for n in blocks.iter_mut().flat_map(|b| &mut b.conn) {
            *n = node[n];
        }
        let mesh = Mesh {
            nodes: nodes.iter().map(|n| whole.nodes[*n as usize]).collect(),
            blocks,
            node_sets: (whole.node_sets.iter())
                .map(|(name, set)| (name.clone(), known(&node, set)))
                .collect(),
            element_sets: (whole.element_sets.iter())
                .map(|(name, set)| (name.clone(), known(&element, set)))
                .collect(),
            side_sets: (whole.side_sets.iter())
                .map(|(name, set)| (name.clone(), sides(set)))
                .collect(),
            fields: BTreeMap::new(),
        };
        let mut stats = self.stats().clone();
        (stats.nodes, stats.tets) = (mesh.nodes.len(), mesh.element_count());
        stats.boundary_triangles = mesh.outer_faces().len();
        Some(Part {
            meshed: Meshed::from_parts(mesh, stats, Vec::new()),
            nodes,
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The six tetrahedra around one diagonal of a brick.
    const SIX: [[usize; 4]; 6] = [
        [0, 1, 3, 7],
        [0, 3, 2, 7],
        [0, 2, 6, 7],
        [0, 6, 4, 7],
        [0, 4, 5, 7],
        [0, 5, 1, 7],
    ];

    /// Bricks of `size`, so many along X, Y and Z, those `there` says.
    pub(crate) fn bricks(
        count: [usize; 3],
        size: [f64; 3],
        there: impl Fn([usize; 3]) -> bool,
    ) -> Meshed {
        let [nx, ny, nz] = count;
        let node = |i: usize, j: usize, k: usize| i + (nx + 1) * (j + (ny + 1) * k);
        let mut mesh = Mesh::default();
        for k in 0..=nz {
            for j in 0..=ny {
                for i in 0..=nx {
                    let at = [i, j, k].map(|v| v as f64);
                    mesh.nodes
                        .push([at[0] * size[0], at[1] * size[1], at[2] * size[2]]);
                }
            }
        }
        let mut conn = Vec::new();
        for k in 0..nz {
            for j in 0..ny {
                for i in (0..nx).filter(|i| there([*i, j, k])) {
                    let corner = |c: usize| node(i + (c & 1), j + (c >> 1 & 1), k + (c >> 2));
                    conn.extend(SIX.iter().flatten().map(|c| corner(*c) as u32));
                }
            }
        }
        mesh.blocks.push(ElementBlock {
            ty: ElementType::Tet4,
            conn,
        });
        Meshed::from_parts(mesh, Default::default(), Vec::new())
    }

    #[test]
    fn both_parts_are_the_whole() {
        let mut whole = bricks([4, 2, 1], [1.0; 3], |_| true);
        assert!((whole.volume() - 8.0).abs() < 1e-12, "{}", whole.volume());
        let sides = whole.mesh.boundary_faces(0);
        let named = sides.iter().map(|(e, s)| (*e as u32, *s as u8)).collect();
        let mesh = std::sync::Arc::make_mut(&mut whole.mesh);
        mesh.side_sets.insert("face:3".into(), named);
        let beyond = whole.beyond(DVec3::new(3.0, 0.0, 0.0), DVec3::X, None);
        let piece = whole.part(&beyond).unwrap();
        let left: Vec<bool> = beyond.iter().map(|b| !b).collect();
        let rest = whole.part(&left).unwrap();
        assert!((piece.meshed.volume() - 2.0).abs() < 1e-12);
        assert!((rest.meshed.volume() - 6.0).abs() < 1e-12);
        let of = |p: &Part| p.meshed.mesh.side_sets["face:3"].len();
        assert_eq!(of(&piece) + of(&rest), sides.len());
        // What came up at the break lies on no face.
        assert!(piece.meshed.stats().boundary_triangles > of(&piece));
        for (own, n) in piece.meshed.places().iter().zip(&piece.nodes) {
            assert_eq!(*own, whole.places()[*n as usize]);
        }
        assert!(whole.part(&vec![false; whole.elements()]).is_none());
    }

    /// Two teeth on a bar: beyond the plane over it lie both.
    #[test]
    fn only_the_lump_at_the_place_breaks_off() {
        let comb = bricks([3, 1, 3], [1.0; 3], |[i, _, k]| k == 0 || i != 1);
        let of = |place| {
            let beyond = comb.beyond(DVec3::Z, DVec3::Z, place);
            comb.part(&beyond).unwrap().meshed
        };
        assert!((of(None).volume() - 4.0).abs() < 1e-12);
        let one = of(Some(DVec3::new(2.5, 0.5, 3.0)));
        assert!((one.volume() - 2.0).abs() < 1e-12);
        assert!(one.places().iter().all(|p| p.x >= 2.0));
    }
}
