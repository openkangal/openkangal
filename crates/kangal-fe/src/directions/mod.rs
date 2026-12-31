// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies whose elastic constants change from element to element: their axes
//! turn with the shape, or the temperature is not the same everywhere. With
//! the strain such a body wants to take without stress, which may differ by
//! direction. Design: `docs/design/directions.md`.

mod inside;
mod law;
mod quality;
#[cfg(test)]
mod tests;
mod turn;

pub use inside::{Coat, Inside, InsideError, Rod};
pub(crate) use law::{even_growth, isotropic_part, ElementLaw, Laws};
pub use turn::{stress_along, turned_stiffness, turned_strain};

use crate::conditions::fitted::{corner_weights, AtCorners};
use crate::element::{gathered_with, gradients};
use crate::elements::{solids, Points};
use crate::volume::Shared;
use crate::{FeError, Problem};
use kangal_field::solid::MOST_NODES;
use kangal_field::Mesh;
use law::factor;
use std::sync::Arc;

/// The upper half of a symmetric 6x6 matrix, row after row.
type Packed = [f64; 21];

/// An integration point: the nodes of its element, the gradients of their shape
/// functions, the law, the weights of the corners there and the volume.
struct Point<'a> {
    conn: &'a [u32],
    slopes: &'a [[f64; 3]; MOST_NODES],
    law: &'a ElementLaw,
    shared: Option<&'a Shared>,
    at: &'a AtCorners,
    volume: f64,
}

/// What a body is made of, element by element, on one mesh. In the axes of the
/// part and the order `xx yy zz yz xz xy`, shear strains engineering ones.
#[derive(Clone, Debug)]
pub struct Placed {
    stiffness: Arc<Vec<Packed>>,
    /// The strain without stress at the nodes, one list for each component.
    free: Option<Arc<[Vec<f64>; 6]>>,
    /// The same as one value in each element, beside that at the nodes: it may
    /// jump from one element to the next, as between plies.
    jumps: Option<Arc<Vec<[f64; 6]>>>,
    inside: Option<Arc<Inside>>,
}

impl Placed {
    /// `stiffness`: stress for a unit strain, of each element;
    /// refused where one is not positive definite. `free`: the strain the body
    /// takes without stress, at each node.
    pub fn new(
        mesh: &Mesh,
        stiffness: &[[[f64; 6]; 6]],
        free: Option<&[[f64; 6]]>,
    ) -> Result<Placed, FeError> {
        let mut packed = Vec::with_capacity(stiffness.len());
        for d in stiffness {
            factor(d).ok_or(FeError::BadMaterial)?;
            packed.push(pack(d));
        }
        let out = Placed {
            stiffness: Arc::new(packed),
            free: free.map(|all| {
                let one = |k: usize| -> Vec<f64> { all.iter().map(|e| e[k]).collect() };
                Arc::new(std::array::from_fn(one))
            }),
            jumps: None,
            inside: None,
        };
        let finite = |list: &Vec<f64>| list.iter().all(|e| e.is_finite());
        if !out.free.iter().flat_map(|f| f.iter()).all(finite) {
            return Err(FeError::BadMaterial);
        }
        out.check(mesh)?;
        Ok(out)
    }

    /// The same body, each element of which takes a strain of its own without stress
    /// too.
    pub fn with_jumps(mut self, strains: Vec<[f64; 6]>) -> Result<Placed, FeError> {
        if strains.len() != self.stiffness.len() {
            return Err(FeError::BadReference);
        }
        if !strains.iter().flatten().all(|e| e.is_finite()) {
            return Err(FeError::BadMaterial);
        }
        self.jumps = Some(Arc::new(strains));
        Ok(self)
    }

    /// The same body without the strain it takes by itself: for motions about
    /// a state, which carry only what they add.
    #[must_use]
    pub fn unstrained(&self) -> Placed {
        Placed {
            stiffness: self.stiffness.clone(),
            free: None,
            jumps: None,
            inside: self.inside.clone(),
        }
    }

    /// Does it want to take a strain by itself?
    pub fn is_strained(&self) -> bool {
        self.free.is_some() || self.jumps.is_some()
    }

    /// Refuses a mesh it was not made for.
    fn check(&self, mesh: &Mesh) -> Result<(), FeError> {
        let block = solids(mesh)?;
        let nodes = |f: &Arc<[Vec<f64>; 6]>| f.iter().all(|l| l.len() == mesh.nodes.len());
        match self.stiffness.len() == block.len() && self.free.as_ref().is_none_or(nodes) {
            true => Ok(()),
            false => Err(FeError::BadReference),
        }
    }

    /// Stress for a unit strain in element `e`.
    fn stiffness(&self, e: usize) -> [[f64; 6]; 6] {
        unpack(&self.stiffness[e])
    }

    /// The nodal forces that press the free strain into the body, three per
    /// node. Their resultant is zero.
    pub fn free_load(&self, mesh: &Mesh) -> Result<Vec<f64>, FeError> {
        let mut out = vec![0.0; 3 * mesh.nodes.len()];
        self.at_points(mesh, &mut |p| {
            let stress = p.law.times(p.law.free(p.at)).map(|s| s * p.volume);
            for (a, (&node, g)) in p.conn.iter().zip(p.slopes).enumerate() {
                let at = 3 * node as usize;
                let force = gathered_with(p.shared, a, g, &stress);
                (0..3).for_each(|i| out[at + i] += force[i]);
            }
        })?;
        Ok(out)
    }

    /// The energy it would take to press the free strain out of the body. With
    /// it the energy under displacements `u` is `u·K u / 2 - u·f` plus this,
    /// `f` being [`Self::free_load`].
    pub fn free_energy(&self, mesh: &Mesh) -> Result<f64, FeError> {
        let mut out = 0.0;
        self.at_points(mesh, &mut |p| {
            let free = p.law.free(p.at);
            let both = p.law.times(free).into_iter().zip(free);
            out += 0.5 * p.volume * both.map(|(s, e)| s * e).sum::<f64>();
        })?;
        Ok(out)
    }

    /// Calls `each` at the integration points of every element; not at all
    /// without a free strain.
    fn at_points(&self, mesh: &Mesh, each: &mut dyn FnMut(Point)) -> Result<(), FeError> {
        self.check(mesh)?;
        if !self.is_strained() {
            return Ok(());
        }
        let (laws, points) = (Laws::Placed(self), Points::of(mesh));
        for (e, ty, conn) in mesh.elements() {
            let own = laws.of(mesh, e);
            let shared = Shared::of(ty, &mesh.nodes, conn, &own.d);
            for (p, w) in points.rule(e, ty) {
                let (n, g, det) =
                    gradients(ty, &mesh.nodes, conn, p).ok_or(FeError::BadElement(e))?;
                each(Point {
                    conn,
                    slopes: &g,
                    law: &own,
                    shared: shared.as_ref(),
                    at: &corner_weights(ty, &n),
                    volume: w * det,
                });
            }
        }
        Ok(())
    }
}

impl Problem {
    /// The elastic law of each element of `mesh`.
    pub(crate) fn laws(&self, mesh: &Mesh) -> Result<Laws<'_>, FeError> {
        let even = self.material.elastic()?;
        match &self.placed {
            Some(placed) => {
                placed.check(mesh)?;
                Ok(Laws::Placed(placed))
            }
            None => Ok(Laws::Even(even)),
        }
    }
}

fn pack(d: &[[f64; 6]; 6]) -> Packed {
    let mut out = [0.0; 21];
    let mut at = 0;
    for i in 0..6 {
        for j in i..6 {
            // Turned axes leave the two halves apart by rounding.
            out[at] = 0.5 * (d[i][j] + d[j][i]);
            at += 1;
        }
    }
    out
}

fn unpack(p: &Packed) -> [[f64; 6]; 6] {
    let mut out = [[0.0; 6]; 6];
    let mut at = 0;
    for i in 0..6 {
        for j in i..6 {
            out[i][j] = p[at];
            out[j][i] = p[at];
            at += 1;
        }
    }
    out
}
