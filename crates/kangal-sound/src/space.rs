// SPDX-License-Identifier: AGPL-3.0-or-later
//! The space the sound is in: a mesh of the fluid with its two matrices,
//! `K` of the products of the gradients of the shape functions and `M` of
//! the products of the functions themselves, so that a wave of angular
//! frequency `w` meets `K p - (w/c)² M p` = what moves the walls.
//! Design: `docs/design/sound.md`.

use crate::{Fineness, Medium, SoundError};
use kangal_field::tet::{on_face, Tet, TRIANGLE};
use kangal_field::vec3::{dot, norm, V3};
use kangal_field::{shape_values, ElementType, Mesh};
use kangal_linsolve::{Coo, Csr};

/// How often `stopped` is asked while the elements are gone through.
const ASK: usize = 4096;

#[derive(Debug)]
pub struct Space<'m> {
    pub mesh: &'m Mesh,
    pub medium: Medium,
    pub fineness: Fineness,
    pub volume: f64,
    /// Both have the same structure.
    pub(crate) stiffness: Csr,
    pub(crate) mass: Csr,
}

impl<'m> Space<'m> {
    pub fn of(
        mesh: &'m Mesh,
        medium: Medium,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Space<'m>, SoundError> {
        medium.check()?;
        let [block] = &mesh.blocks[..] else {
            return Err(SoundError::BadMesh);
        };
        if !matches!(block.ty, ElementType::Tet4 | ElementType::Tet10) || block.is_empty() {
            return Err(SoundError::BadMesh);
        }
        let size = mesh.nodes.len();
        // Entries in the same order, so the matrices get one structure.
        let mut stiffness = Coo::new(size, size);
        let mut mass = Coo::new(size, size);
        for e in 0..block.len() {
            if e % ASK == 0 && stopped() {
                return Err(SoundError::Stopped);
            }
            let (k, m) = element(&Tet::of(mesh, e)).ok_or(SoundError::BadElement(e))?;
            let nodes = block.element(e);
            for (i, r) in nodes.iter().enumerate() {
                for (j, c) in nodes.iter().enumerate() {
                    stiffness.push(*r as usize, *c as usize, k[i][j]);
                    mass.push(*r as usize, *c as usize, m[i][j]);
                }
            }
        }
        let mass = mass.to_csr();
        Ok(Space {
            mesh,
            medium,
            fineness: Fineness::of(mesh),
            volume: mass.vals.iter().sum(),
            stiffness: stiffness.to_csr(),
            mass,
        })
    }

    /// The element faces of a named face of the space.
    pub fn faces(&self, name: &str) -> Result<&'m [(u32, u8)], SoundError> {
        match self.mesh.side_sets.get(name) {
            Some(f) if !f.is_empty() => Ok(f),
            _ => Err(SoundError::BadReference(name.into())),
        }
    }

    /// The nodes on `faces`, rising.
    pub fn nodes_on(&self, faces: &[(u32, u8)]) -> Vec<u32> {
        let mut out = Vec::new();
        self.each_face(faces, |tet, face, nodes| {
            let (own, count) = tet.face_nodes(face);
            out.extend(own[..count].iter().map(|i| nodes[*i]));
        });
        out.sort_unstable();
        out.dedup();
        out
    }

    /// For every node the integral of its shape function over `faces`; they
    /// add up to the area.
    pub fn weights(&self, faces: &[(u32, u8)]) -> Vec<f64> {
        let mut out = vec![0.0; self.mesh.nodes.len()];
        self.at_points(faces, |n, area, _, nodes| {
            for (n, node) in n.iter().zip(nodes) {
                out[*node as usize] += norm(area) * n;
            }
        });
        out
    }

    /// The products of the shape functions over `faces`, on the structure of
    /// the matrices of the space.
    pub(crate) fn skin(&self, faces: &[(u32, u8)]) -> Csr {
        let mut out = self.mass.clone();
        out.vals.fill(0.0);
        self.at_points(faces, |n, area, _, nodes| {
            let size = norm(area);
            for (a, r) in n.iter().zip(nodes) {
                for (b, c) in n.iter().zip(nodes) {
                    if a * b != 0.0 {
                        let at = out.position(*r as usize, *c as usize);
                        out.vals[at.expect("nodes of one element")] += size * a * b;
                    }
                }
            }
        });
        out
    }

    /// Calls `each` with the shape functions, the outward area belonging to
    /// the point, the point and the nodes of the element, for every
    /// integration point of `faces`.
    pub(crate) fn at_points(
        &self,
        faces: &[(u32, u8)],
        mut each: impl FnMut(&[f64], V3, V3, &[u32]),
    ) {
        self.each_face(faces, |tet, face, nodes| {
            for (at, w) in TRIANGLE {
                let l = on_face(face, at);
                let n = shape_values(tet.ty, &l);
                let area = tet.area(face, &l).map(|v| w * v);
                each(&n[..tet.count()], area, tet.place(&l), nodes);
            }
        });
    }

    fn each_face(&self, faces: &[(u32, u8)], mut each: impl FnMut(&Tet, usize, &[u32])) {
        for (e, face) in faces {
            let e = *e as usize;
            let tet = Tet::of(self.mesh, e);
            each(&tet, *face as usize, self.mesh.blocks[0].element(e));
        }
    }

    /// For every node the number of the connected part of the space it is in.
    pub(crate) fn parts(&self) -> Vec<usize> {
        let mut part = vec![usize::MAX; self.mesh.nodes.len()];
        let mut count = 0;
        let mut open = Vec::new();
        for first in 0..part.len() {
            if part[first] != usize::MAX {
                continue;
            }
            part[first] = count;
            open.push(first);
            while let Some(r) = open.pop() {
                for c in &self.mass.indices[self.mass.indptr[r]..self.mass.indptr[r + 1]] {
                    let c = *c as usize;
                    if part[c] == usize::MAX {
                        part[c] = count;
                        open.push(c);
                    }
                }
            }
            count += 1;
        }
        part
    }
}

type Small = [[f64; 10]; 10];

/// The two matrices of an element; `None` where it is degenerate.
fn element(tet: &Tet) -> Option<(Small, Small)> {
    let count = tet.count();
    let (mut k, mut m) = ([[0.0; 10]; 10], [[0.0; 10]; 10]);
    for (l, w) in tet.conduction_rule() {
        let p = tet.at(l)?;
        for (k, a) in k.iter_mut().zip(&p.gradient).take(count) {
            for (k, b) in k.iter_mut().zip(&p.gradient).take(count) {
                *k += w * p.volume * dot(*a, *b);
            }
        }
    }
    for (l, w) in tet.product_rule() {
        let p = tet.at(l)?;
        for (m, a) in m.iter_mut().zip(&p.n).take(count) {
            for (m, b) in m.iter_mut().zip(&p.n).take(count) {
                *m += w * p.volume * a * b;
            }
        }
    }
    Some((k, m))
}

#[cfg(test)]
#[path = "space_tests.rs"]
mod tests;
