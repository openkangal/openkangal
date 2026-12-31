// SPDX-License-Identifier: AGPL-3.0-or-later
//! The outer faces of the whole elements as flat triangles: where bodies meet.

use crate::bodies::{Bodies, Solid, State};
use crate::vec3::{add_to, doubled, length, V3};

/// A triangle of the skin of a body, outwards, by nodes over all bodies.
pub(crate) type Facet = [u32; 3];

pub(crate) struct Skin {
    /// Per body.
    pub facets: Vec<Vec<Facet>>,
    /// Per body the nodes on them, rising.
    pub nodes: Vec<Vec<u32>>,
}

/// The triangles of side `side` of an element, between its corners and the
/// middles of its edges.
pub(crate) fn of_side(solid: &Solid, e: usize, side: usize) -> Vec<Facet> {
    let c = solid.particles.element(e);
    let cut = solid.particles.element_type(e).face_triangles(side);
    let place = |t: [usize; 3]| t.map(|i| solid.first as u32 + c[i]);
    cut.into_iter().map(place).collect()
}

impl Solid {
    /// Is there such a side: the number of an element and of its side?
    pub fn has_side(&self, (e, side): (u32, u8)) -> bool {
        let there = (e as usize) < self.particles.elements();
        there && (side as usize) < self.particles.element_type(e as usize).faces().len()
    }
}

/// The triangles of the element faces of a body, or those of a wall, whose two
/// sides are 0 and 1; `None` for one that is not in its mesh.
pub(crate) fn of_faces(
    bodies: &Bodies,
    (body, faces): &(usize, Vec<(u32, u8)>),
) -> Option<Vec<Facet>> {
    if let Some(wall) = body.checked_sub(bodies.solids.len()) {
        let own = &bodies.sheets.get(wall)?.triangles;
        return (faces.iter().filter(|f| f.1 < 2))
            .map(|f| own.get(f.0 as usize).copied())
            .collect();
    }
    let solid = bodies.solids.get(*body)?;
    let of = |f: &(u32, u8)| of_side(solid, f.0 as usize, f.1 as usize);
    (faces.iter().all(|f| solid.has_side(*f))).then(|| faces.iter().flat_map(of).collect())
}

impl Skin {
    pub fn new(bodies: &Bodies, state: &State) -> Skin {
        Skin::of(bodies, |b, e| state.cells[b][e].whole)
    }

    /// `whole`: is this element of this body there?
    pub fn of(bodies: &Bodies, whole: impl Fn(usize, usize) -> bool) -> Skin {
        let mut out = Skin {
            facets: Vec::new(),
            nodes: Vec::new(),
        };
        for (b, solid) in bodies.solids.iter().enumerate() {
            let mut sides: Vec<([u32; 4], u32, u8)> = Vec::new();
            for e in (0..solid.particles.elements()).filter(|&e| whole(b, e)) {
                let c = solid.particles.element(e);
                let faces = solid.particles.element_type(e).faces();
                for (side, face) in faces.iter().enumerate() {
                    // Of three corners the last place stays what no node is.
                    let mut key = [u32::MAX; 4];
                    key.iter_mut().zip(*face).for_each(|(k, &i)| *k = c[i]);
                    key.sort_unstable();
                    sides.push((key, e as u32, side as u8));
                }
            }
            sides.sort_unstable();
            let alone = sides.chunk_by(|a, b| a.0 == b.0).filter(|s| s.len() == 1);
            let facets: Vec<Facet> = alone
                .flat_map(|s| of_side(solid, s[0].1 as usize, s[0].2 as usize))
                .collect();
            let mut nodes: Vec<u32> = facets.iter().flatten().copied().collect();
            nodes.sort_unstable();
            nodes.dedup();
            out.facets.push(facets);
            out.nodes.push(nodes);
        }
        out
    }

    /// The mean side of the facets of each body, with the nodes at `places`.
    pub fn sizes(&self, places: &[V3]) -> Vec<f64> {
        let side = |facets: &Vec<Facet>| {
            let areas = facets
                .iter()
                .map(|f| 0.5 * length(doubled(f.map(|n| places[n as usize]))));
            (2.3 * areas.sum::<f64>() / facets.len().max(1) as f64).sqrt()
        };
        self.facets.iter().map(side).collect()
    }

    /// The outward direction at every node of body `b` as the sum of twice
    /// the areas around it, by the number of the node over all bodies.
    pub fn outwards(&self, b: usize, x: &dyn Fn(u32) -> V3, out: &mut [V3]) {
        self.nodes[b]
            .iter()
            .for_each(|&n| out[n as usize] = [0.0; 3]);
        for f in &self.facets[b] {
            let area = doubled(f.map(x));
            f.iter()
                .for_each(|&n| add_to(&mut out[n as usize], area, 1.0));
        }
    }
}
