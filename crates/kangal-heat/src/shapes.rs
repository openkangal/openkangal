// SPDX-License-Identifier: AGPL-3.0-or-later
//! Heat in one element of any shape: brick, wedge, pyramid or tetrahedron. The
//! studies sum the same at the same points in `element.rs`; this is for others
//! that need one element. Heat stored follows from
//! [`Solid::products`]. Design: `docs/design/element-shapes.md`.

use crate::vec3::{dot, norm, times, V3};
use kangal_field::solid::{stiffness_rule, Solid};

/// The heat conducted from node to node for a kelvin between them, row by row.
/// `conductivity` turns the temperature gradient into (minus) the flux, at a
/// place of the element. `None` for an element that is flat or folded over.
pub fn conduction(solid: &Solid, conductivity: impl Fn(V3) -> [V3; 3]) -> Option<Vec<f64>> {
    let count = solid.count();
    let mut out = vec![0.0; count * count];
    for (p, w) in stiffness_rule(solid.ty) {
        let at = solid.at(p)?;
        let k = conductivity(solid.place(p));
        let g = &at.gradient[..count];
        for (row, a) in out.chunks_exact_mut(count).zip(g) {
            for (sum, b) in row.iter_mut().zip(g) {
                *sum += w * at.det * dot(*a, times(&k, *b));
            }
        }
    }
    Some(out)
}

/// A film on face `face`: the matrix of the heat that leaves for a kelvin at
/// each node, row by row, for a film coefficient of 1. The sum of a row is the
/// share of its node in the area. `None` when there is no such face.
pub fn film(solid: &Solid, face: usize) -> Option<Vec<f64>> {
    if face >= solid.ty.faces().len() {
        return None;
    }
    let count = solid.count();
    let mut out = vec![0.0; count * count];
    for p in solid.face_points(face) {
        let (n, area) = (&p.n[..count], norm(p.area));
        for (row, a) in out.chunks_exact_mut(count).zip(n) {
            for (sum, b) in row.iter_mut().zip(n) {
                *sum += area * a * b;
            }
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_field::generate::{box_mixed, linspace, Cell};
    use kangal_field::ElementType;

    /// An even flux through a block of all shapes, its inside pushed out of
    /// place: what each inner node gets has to add up to nothing.
    #[test]
    fn an_even_flux_balances_at_every_inner_node() {
        let half = linspace(0.0, 2.0, 2);
        let mesh = box_mixed(&linspace(0.0, 4.0, 4), &half, &half, |[i, _, _]| {
            [Cell::Brick, Cell::Wedges, Cell::Joint, Cell::Tets][i]
        });
        let k = [[3.0, 0.5, 0.0], [0.5, 2.0, 0.2], [0.0, 0.2, 1.0]];
        for mut mesh in [mesh.clone(), mesh.to_parabolic()] {
            mesh.map_nodes(|[x, y, z]| {
                let bow = x * (4.0 - x) * y * (2.0 - y) * z * (2.0 - z) / 4.0;
                [x + 0.15 * bow, y - 0.12 * bow, z + 0.1 * bow]
            });
            let mut heat = vec![0.0; mesh.nodes.len()];
            for (_, ty, conn) in mesh.elements() {
                let own = conduction(&Solid::of(&mesh, ty, conn), |_| k).unwrap();
                for (row, a) in own.chunks_exact(conn.len()).zip(conn) {
                    for (k, b) in row.iter().zip(conn) {
                        let [x, y, z] = mesh.nodes[*b as usize];
                        heat[*a as usize] += k * (7.0 + 2.0 * x - y + 3.0 * z);
                    }
                }
            }
            for (q, [x, y, z]) in heat.iter().zip(&mesh.nodes) {
                let inside = |v: f64, end: f64| v > 1e-9 && v < end - 1e-9;
                if inside(*x, 4.0) && inside(*y, 2.0) && inside(*z, 2.0) {
                    assert!(q.abs() < 1e-12, "{q}");
                }
            }
        }
    }

    #[test]
    fn a_film_knows_its_area() {
        // The lower side of a pyramid with its corners at -1 and 1.
        let ty = ElementType::Pyramid13;
        let nodes = (0..13).map(|n| kangal_field::solid::node_place(ty, n));
        let solid = Solid::new(ty, nodes);
        let sum: f64 = film(&solid, 0).unwrap().iter().sum();
        assert!((sum - 4.0).abs() < 1e-13);
        assert!(film(&solid, 5).is_none());
    }
}
