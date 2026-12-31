// SPDX-License-Identifier: AGPL-3.0-or-later
//! A small static solution on meshes of several shapes, for the tests of the
//! elements.

use super::{face_forces, node_strains, stiffness, FaceValue};
use crate::Material;
use kangal_field::solid::Solid;
use kangal_field::vec3::V3;
use kangal_field::{ElementType, Mesh};
use kangal_linsolve::{Cholesky, Coo};
use std::collections::BTreeMap;

type Matrix = dyn Fn(&Solid, &[[f64; 6]; 6]) -> Option<Vec<f64>>;

pub struct Case<'a> {
    pub mesh: &'a Mesh,
    pub material: Material,
    /// The displacement of a direction of a node.
    pub held: BTreeMap<(u32, usize), f64>,
    pub force: Vec<V3>,
    pub matrix: &'a Matrix,
}

impl<'a> Case<'a> {
    pub fn new(mesh: &'a Mesh, material: Material) -> Case<'a> {
        Case {
            mesh,
            material,
            held: BTreeMap::new(),
            force: vec![[0.0; 3]; mesh.nodes.len()],
            matrix: &stiffness,
        }
    }

    /// `value` on the faces of the skin whose places all pass `on`.
    pub fn load(&mut self, value: FaceValue, on: impl Fn(V3) -> bool) {
        let elements: Vec<(usize, ElementType, &[u32])> = self.mesh.elements().collect();
        for (e, face) in self.mesh.outer_faces() {
            let (_, ty, conn) = elements[e as usize];
            let solid = Solid::of(self.mesh, ty, conn);
            let points = solid.face_points(face as usize);
            if !points.iter().all(|p| on(p.place)) {
                continue;
            }
            let forces = face_forces(&solid, face as usize, value).unwrap();
            for (n, f) in conn.iter().zip(forces) {
                (0..3).for_each(|k| self.force[*n as usize][k] += f[k]);
            }
        }
    }

    pub fn solve(&self) -> Vec<V3> {
        let d = self.material.d_matrix();
        let mut number = BTreeMap::new();
        for n in 0..self.mesh.nodes.len() as u32 {
            for k in 0..3 {
                if !self.held.contains_key(&(n, k)) {
                    let next = number.len();
                    number.insert((n, k), next);
                }
            }
        }
        let mut a = Coo::new(number.len(), number.len());
        let mut b = vec![0.0; number.len()];
        for (&(n, k), &row) in &number {
            b[row] += self.force[n as usize][k];
        }
        for (e, ty, conn) in self.mesh.elements() {
            let ke = (self.matrix)(&Solid::of(self.mesh, ty, conn), &d);
            let ke = ke.unwrap_or_else(|| panic!("element {e} is folded over"));
            let width = 3 * conn.len();
            for (i, row) in ke.chunks_exact(width).enumerate() {
                let Some(&r) = number.get(&(conn[i / 3], i % 3)) else {
                    continue;
                };
                for (j, v) in row.iter().enumerate() {
                    let other = (conn[j / 3], j % 3);
                    match number.get(&other) {
                        Some(&c) => a.push(r, c, *v),
                        None => b[r] -= v * self.held[&other],
                    }
                }
            }
        }
        let x = Cholesky::factor(&a.to_csr()).unwrap().solve(&b).unwrap();
        (0..self.mesh.nodes.len() as u32)
            .map(|n| {
                [0, 1, 2].map(|k| match number.get(&(n, k)) {
                    Some(&at) => x[at],
                    None => self.held[&(n, k)],
                })
            })
            .collect()
    }

    /// The strains at the nodes of every element.
    pub fn strains(&self, u: &[V3]) -> Vec<[f64; 6]> {
        let d = self.material.d_matrix();
        let of = |(_, ty, conn): (usize, ElementType, &[u32])| {
            let own: Vec<V3> = conn.iter().map(|n| u[*n as usize]).collect();
            node_strains(&Solid::of(self.mesh, ty, conn), &d, &own).unwrap()
        };
        self.mesh.elements().flat_map(of).collect()
    }
}
