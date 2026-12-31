// SPDX-License-Identifier: AGPL-3.0-or-later
//! The electric and the magnetic field of a solution: at any place of an
//! element, at its corners, and as a mean at the nodes of a region.

use crate::matrices::straight;
use crate::vector::{add, add_c, C3, J, NOTHING, ONE};
use crate::waves::Waves;
use crate::Z0;
use faer::c64;
use kangal_field::edge::{edge_functions, MOST};
use kangal_field::vec3::V3;
use kangal_field::Bary;

/// The fields at the corners of an element: V/mm and A/mm, amplitudes with
/// their phases.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CornerFields {
    pub e: [C3; 4],
    pub h: [C3; 4],
}

/// The fields at the nodes of the mesh, seen from one region.
#[derive(Clone, Debug, PartialEq)]
pub struct NodeFields {
    pub e: Vec<C3>,
    pub h: Vec<C3>,
    /// Does the region reach this node?
    pub there: Vec<bool>,
}

/// An element with what is needed to look into it.
pub(crate) struct Inside {
    nodes: [u32; 4],
    gradient: [V3; 4],
    pub volume: f64,
    pub corners: [V3; 4],
    value: [c64; MOST],
    /// What the curl is multiplied with to be the magnetic field.
    turn: c64,
}

impl Waves<'_> {
    /// Element `t` of those waves are in, with the solution `x` at `k`.
    pub(crate) fn inside(&self, x: &[c64], k: f64, t: usize) -> Inside {
        let own = self.surfaces.of_mesh[t] as usize;
        let corners = self.model.mesh.corners(own);
        let (gradient, volume) = straight(corners)
            .corner_gradients(&[0.25; 4])
            .expect("checked before");
        let medium = self.model.medium(self.model.mesh.region[own]);
        let permeability = medium.map_or(1.0, |m| m.permeability);
        Inside {
            nodes: self.surfaces.tets[t],
            gradient,
            volume,
            corners,
            value: self.system.of_tet(x, t),
            turn: J / (k * Z0 * permeability),
        }
    }

    /// Both fields at a place of an element.
    pub(crate) fn fields_at(&self, inside: &Inside, l: &Bary) -> (C3, C3) {
        let order = self.system.space.order;
        let f = edge_functions(order, &inside.nodes, &inside.gradient, l);
        let (mut e, mut h) = ([NOTHING; 3], [NOTHING; 3]);
        for i in 0..order.count() {
            add(&mut e, inside.value[i], f.value[i]);
            add(&mut h, inside.value[i] * inside.turn, f.curl[i]);
        }
        (e, h)
    }

    /// Which element of the mesh each of those waves are in is.
    pub fn elements_of_mesh(&self) -> &[u32] {
        &self.surfaces.of_mesh
    }

    /// The fields at the corners of element `t` of those waves are in.
    pub fn corner_fields(&self, x: &[c64], k: f64, t: usize) -> CornerFields {
        let inside = self.inside(x, k, t);
        let at = |i: usize| {
            let l = std::array::from_fn(|j| if i == j { 1.0 } else { 0.0 });
            self.fields_at(&inside, &l)
        };
        let all = [at(0), at(1), at(2), at(3)];
        CornerFields {
            e: all.map(|a| a.0),
            h: all.map(|a| a.1),
        }
    }

    /// The means at the nodes by the volume of the elements of `region`.
    pub fn node_fields(&self, x: &[c64], k: f64, region: u32) -> NodeFields {
        let mesh = self.model.mesh;
        let count = mesh.nodes.len();
        let mut out = NodeFields {
            e: vec![[NOTHING; 3]; count],
            h: vec![[NOTHING; 3]; count],
            there: vec![false; count],
        };
        let mut volume = vec![0.0; count];
        for (t, own) in self.surfaces.of_mesh.iter().enumerate() {
            if mesh.region[*own as usize] != region {
                continue;
            }
            let (f, v) = (self.corner_fields(x, k, t), mesh.volume(*own as usize));
            for (i, node) in self.surfaces.tets[t].into_iter().enumerate() {
                let node = node as usize;
                add_c(&mut out.e[node], ONE * v, f.e[i]);
                add_c(&mut out.h[node], ONE * v, f.h[i]);
                volume[node] += v;
                out.there[node] = true;
            }
        }
        for (i, v) in volume.iter().enumerate().filter(|v| *v.1 > 0.0) {
            out.e[i] = out.e[i].map(|e| e / *v);
            out.h[i] = out.h[i].map(|h| h / *v);
        }
        out
    }
}
