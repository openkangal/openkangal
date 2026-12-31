// SPDX-License-Identifier: AGPL-3.0-or-later
//! New places for the nodes inside a body: each goes towards the middle of
//! the elements around it as long as the worst of them gets better. The skin
//! stays, so no volume is lost and faces, loads and contacts stay as they
//! are. Design: `docs/design/nonlinear.md`, "Elements put right".

use super::shapes::Corners;
use kangal_field::{ElementType, Mesh};

type V3 = [f64; 3];

/// Rounds over all nodes at the most.
const ROUNDS: usize = 40;
/// Parts of the way that are tried, the longest first.
const TRIES: [f64; 4] = [1.0, 0.5, 0.25, 0.1];
/// A gain of the worst element below this is none.
const GAIN: f64 = 1e-4;

pub(super) struct Shapes {
    all: Vec<Corners>,
}

impl Shapes {
    pub fn of(mesh: &Mesh) -> Shapes {
        let mut all: Vec<Corners> = Vec::new();
        for b in &mesh.blocks {
            if all.iter().all(|c| c.ty != b.ty) {
                all.push(Corners::of(b.ty));
            }
        }
        Shapes { all }
    }

    fn least(&self, ty: ElementType, conn: &[u32], places: &[V3]) -> f64 {
        let own = self.all.iter().find(|c| c.ty == ty);
        own.expect("every type of the mesh is known")
            .least(conn, places)
    }

    /// The worst element of the mesh with its nodes at `places`.
    pub fn worst(&self, mesh: &Mesh, places: &[V3]) -> f64 {
        let each = mesh.elements().map(|(_, ty, c)| self.least(ty, c, places));
        each.fold(f64::INFINITY, f64::min)
    }
}

/// The nodes on the skin of the mesh.
fn on_skin(mesh: &Mesh) -> Vec<bool> {
    let mut out = vec![false; mesh.nodes.len()];
    for (e, f) in mesh.outer_faces() {
        let nodes = mesh.face_nodes(e as usize, usize::from(f));
        for n in nodes.into_iter().flatten() {
            out[n as usize] = true;
        }
    }
    out
}

/// The places of `mesh`, whose nodes are where they have come to, with the
/// inner ones moved; those of `stays` keep theirs. `None`: nothing gets better.
pub(super) fn put_right(mesh: &Mesh, stays: &[bool]) -> Option<Vec<V3>> {
    let shapes = Shapes::of(mesh);
    let skin = on_skin(mesh);
    let count = mesh.nodes.len();
    let mut around: Vec<Vec<u32>> = vec![Vec::new(); count];
    let mut corner = vec![false; count];
    for (e, ty, conn) in mesh.elements() {
        for &n in &conn[..ty.corner_count()] {
            around[n as usize].push(e as u32);
            corner[n as usize] = true;
        }
    }
    let free: Vec<usize> = (0..count)
        .filter(|&n| corner[n] && !skin[n] && !stays[n])
        .collect();
    let mut places = mesh.nodes.clone();
    let mut moved = vec![false; count];
    for _ in 0..ROUNDS {
        let mut any = false;
        for &n in &free {
            let worst = |places: &[V3]| {
                let own = around[n].iter().map(|&e| {
                    let e = e as usize;
                    shapes.least(mesh.element_type(e), mesh.element(e), places)
                });
                own.fold(f64::INFINITY, f64::min)
            };
            let was = (places[n], worst(&places));
            let aim = middle_around(mesh, &around[n], &places);
            let better = TRIES.iter().any(|part| {
                places[n] = std::array::from_fn(|k| was.0[k] + part * (aim[k] - was.0[k]));
                worst(&places) > was.1 + GAIN
            });
            if better {
                (moved[n], any) = (true, true);
            } else {
                places[n] = was.0;
            }
        }
        if !any {
            break;
        }
    }
    if !moved.contains(&true) {
        return None;
    }
    middles(mesh, &moved, (&skin, stays), &mut places);
    Some(places)
}

/// The mean of the middles of the elements `around` a node.
fn middle_around(mesh: &Mesh, around: &[u32], places: &[V3]) -> V3 {
    let mut out = [0.0; 3];
    for &e in around {
        let e = e as usize;
        let corners = &mesh.element(e)[..mesh.element_type(e).corner_count()];
        let share = 1.0 / (corners.len() * around.len()) as f64;
        for &n in corners {
            (0..3).for_each(|k| out[k] += share * places[n as usize][k]);
        }
    }
    out
}

/// Puts the middle nodes of edges with an end that moved between their ends.
fn middles(mesh: &Mesh, moved: &[bool], (skin, stays): (&[bool], &[bool]), places: &mut [V3]) {
    for (_, ty, conn) in mesh.elements() {
        for &(a, b) in ty.edges() {
            let Some(middle) = ty.middle(a, b) else {
                break;
            };
            let [a, b, m] = [a, b, middle].map(|n| conn[n] as usize);
            if (moved[a] || moved[b]) && !skin[m] && !stays[m] {
                let (p, q) = (places[a], places[b]);
                places[m] = std::array::from_fn(|k| 0.5 * (p[k] + q[k]));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::test_parts::{of_cells, straight};
    use super::*;
    use kangal_field::generate::Cell;

    /// An inner node pushed next to a wall comes back, and the skin stays.
    #[test]
    fn a_node_out_of_place_comes_back() {
        for parabolic in [false, true] {
            for cell in [Cell::Brick, Cell::Wedges, Cell::Tets] {
                let mut mesh = of_cells([2.0; 3], [2; 3], parabolic, |_| cell, straight);
                let middle = (mesh.nodes.iter())
                    .position(|p| p.iter().all(|x| (x - 1.0).abs() < 1e-9))
                    .expect("a node in the middle");
                mesh.nodes[middle] = [1.7, 1.6, 1.0];
                let shapes = Shapes::of(&mesh);
                let before = shapes.worst(&mesh, &mesh.nodes);
                let none = vec![false; mesh.nodes.len()];
                let places = put_right(&mesh, &none).expect("it gets better");
                assert!(shapes.worst(&mesh, &places) > before + 0.1);
                for ((skin, a), b) in on_skin(&mesh).iter().zip(&mesh.nodes).zip(&places) {
                    assert!(!skin || a == b);
                }
                let all = vec![true; mesh.nodes.len()];
                assert_eq!(put_right(&mesh, &all), None);
            }
        }
    }
}
