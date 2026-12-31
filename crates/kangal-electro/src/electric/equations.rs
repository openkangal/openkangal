// SPDX-License-Identifier: AGPL-3.0-or-later
//! The equations of the potential, at the corners of the elements and, of
//! second order, at the middles of their edges.
//!
//! **The open room.** Outside a ball of radius `R` the potential is a sum of
//! parts that fall with `1/r^(l+1)`; each leaves the ball with the flux
//! `(l + 1)/R` times its value. The energy
//! `1/R ∫ φ² + R/2 ∫ |grad φ along the surface|²` has this for `l = 0` (a
//! charge) and `l = 1` (a dipole) exactly, and nearly for the finer parts,
//! which are weak where the room is large enough (the second condition of
//! Bayliss, Gunzburger and Turkel 1982, "Boundary conditions for the numerical
//! solution of elliptic equations in exterior regions", for the equation of
//! Laplace). Around a column the parts `cos(m θ)/r^m` ask for `m/R`;
//! `R ∫ |grad φ|²` has it for `m = 1`, and no charge is left over. Flat sides
//! take some parts out: the two factors are chosen for the lowest two that are
//! left ([`orders`]).

use super::model::{ChargeOn, ElectricModel};
use crate::beyond::{direction, Beyond, Place};
use crate::far::{middle, orders};
use crate::{ElectroError, OuterFace, RoundEdge, WallEdge, EPSILON_0, ROUND};
use kangal_field::edge::{EdgeOrder, EdgeSpace, FlatTriangle};
use kangal_field::tet::{Tet, TRIANGLE};
use kangal_field::vec3::{add, dot, V3};
use kangal_linsolve::{Coo, Csr};

/// The equations of a model. The unknowns are the nodes, then the edges.
pub(super) struct Equations<'a> {
    /// See [`held`].
    held: (f64, f64),
    pub model: &'a ElectricModel<'a>,
    pub edges: Option<EdgeSpace>,
    /// Is a region part of a conductor?
    pub conducting: Vec<bool>,
    pub size: usize,
}

/// The six functions of a triangle at a point and their gradients in its
/// plane; the first three when `second` is not wanted.
fn on_triangle(flat: &FlatTriangle, l: V3, second: bool) -> ([f64; 6], [V3; 6]) {
    let (mut n, mut g) = ([0.0; 6], [[0.0; 3]; 6]);
    for i in 0..3 {
        if !second {
            n[i] = l[i];
            g[i] = flat.gradient[i];
            continue;
        }
        n[i] = l[i] * (2.0 * l[i] - 1.0);
        add(&mut g[i], 4.0 * l[i] - 1.0, flat.gradient[i]);
        let j = (i + 1) % 3;
        n[3 + i] = 4.0 * l[i] * l[j];
        add(&mut g[3 + i], 4.0 * l[j], flat.gradient[i]);
        add(&mut g[3 + i], 4.0 * l[i], flat.gradient[j]);
    }
    (n, g)
}

/// What the potential and its slope along the round side count in the energy
/// beyond it: such that the two lowest parts of the field are exact.
fn held(model: &ElectricModel) -> (f64, f64) {
    let o = &model.outside;
    let [first, second] = orders(model.mesh, o).map(|k| k as f64);
    // Of a part of order k: `level + along k (k+1) / R² = (k+1) / R` beyond a
    // ball, `level + along k² / R² = k / R` beyond a column.
    if o.dimensions() == 3 {
        let along = 1.0 / (first + second + 1.0);
        let level = (first + 1.0) * (1.0 - along * first);
        return (level / o.radius, along * o.radius);
    }
    let along = 1.0 / (first + second);
    (first * (1.0 - along * first) / o.radius, along * o.radius)
}

impl<'a> Equations<'a> {
    pub fn new(model: &'a ElectricModel<'a>, second: bool) -> Equations<'a> {
        let edges = second.then(|| EdgeSpace::new(&model.mesh.tets, EdgeOrder::First));
        let nodes = model.mesh.nodes.len();
        Equations {
            held: held(model),
            conducting: model.conducting(),
            size: nodes + edges.as_ref().map_or(0, |e| e.edges.len()),
            model,
            edges,
        }
    }

    pub fn is_second(&self) -> bool {
        self.edges.is_some()
    }

    pub fn element(&self, t: usize) -> Tet {
        self.model.mesh.element(t, self.is_second())
    }

    /// The unknowns of an element, in the order of its functions.
    pub fn of_tet(&self, t: usize) -> ([usize; 10], usize) {
        let mut out = [0; 10];
        for (o, v) in out.iter_mut().zip(self.model.mesh.tets[t]) {
            *o = v as usize;
        }
        let Some(edges) = &self.edges else {
            return (out, 4);
        };
        let nodes = self.model.mesh.nodes.len();
        for (o, e) in out[4..].iter_mut().zip(edges.edges_of[t]) {
            *o = nodes + e as usize;
        }
        (out, 10)
    }

    /// The unknowns of a triangle of the mesh; an edge no element has is left
    /// out, which a triangle of the mesh never has.
    pub fn of_face(&self, f: [u32; 3]) -> Result<([usize; 6], usize), ElectroError> {
        let mut out = [0; 6];
        for (o, v) in out.iter_mut().zip(f) {
            *o = v as usize;
        }
        let Some(edges) = &self.edges else {
            return Ok((out, 3));
        };
        for i in 0..3 {
            let e = edges.edge(f[i], f[(i + 1) % 3]);
            let e =
                e.ok_or_else(|| ElectroError::BadMesh("a face is not one of an element".into()))?;
            out[3 + i] = self.model.mesh.nodes.len() + e as usize;
        }
        Ok((out, 6))
    }

    /// The potential of elements inside a conductor is not asked for.
    pub fn is_filled(&self, t: usize) -> bool {
        !self.conducting[self.model.mesh.region[t] as usize]
    }

    /// The matrix (C/V) for all unknowns.
    pub fn matrix(&self) -> Result<Csr, ElectroError> {
        let mut out = Coo::new(self.size, self.size);
        let mesh = self.model.mesh;
        for t in (0..mesh.tets.len()).filter(|t| self.is_filled(*t)) {
            let e = &self.model.permittivity[mesh.region[t] as usize];
            let tet = self.element(t);
            let (own, count) = self.of_tet(t);
            let mut k = [[0.0; 10]; 10];
            for (l, w) in tet.conduction_rule() {
                let Some(p) = tet.at(l) else { continue };
                for i in 0..count {
                    let d = e.times(p.gradient[i]);
                    for j in 0..=i {
                        k[i][j] += w * p.volume * EPSILON_0 * dot(d, p.gradient[j]);
                    }
                }
            }
            for i in 0..count {
                for j in 0..count {
                    out.push(own[i], own[j], k[i.max(j)][i.min(j)]);
                }
            }
        }
        for f in &mesh.outer {
            self.outside(f, &mut out)?;
        }
        Ok(out.to_csr())
    }

    /// What the endless space beyond the round side adds.
    fn outside(&self, f: &OuterFace, out: &mut Coo) -> Result<(), ElectroError> {
        let o = &self.model.outside;
        if f.side != ROUND || o.round != RoundEdge::Open {
            return Ok(());
        }
        let (level, along) = self.held;
        let Some(flat) = FlatTriangle::of(f.nodes.map(|v| self.model.mesh.nodes[v as usize]))
        else {
            return Ok(());
        };
        let (own, count) = self.of_face(f.nodes)?;
        // The room's own permittivity: bodies seldom reach its outside.
        let room = self.model.permittivity[0];
        for (l, w) in TRIANGLE {
            let (n, g) = on_triangle(&flat, l, self.is_second());
            for i in 0..count {
                let d = room.times(g[i]);
                let e = dot(room.times(flat.normal), flat.normal);
                for j in 0..count {
                    let value = level * e * n[i] * n[j] + along * dot(d, g[j]);
                    out.push(own[i], own[j], w * flat.area * EPSILON_0 * value);
                }
            }
        }
        Ok(())
    }

    /// What the next orders ask for less than the matrix has for them.
    pub fn beyond(&self) -> Result<Beyond, ElectroError> {
        let (mesh, o) = (self.model.mesh, &self.model.outside);
        let open = o.round == RoundEdge::Open;
        let Some(middle) = middle(mesh, o).filter(|_| open) else {
            return Ok(Beyond::default());
        };
        let mut places = Vec::new();
        for f in mesh.outer.iter().filter(|f| f.side == ROUND) {
            let corners = f.nodes.map(|v| mesh.nodes[v as usize]);
            let Some(flat) = FlatTriangle::of(corners) else {
                continue;
            };
            let (own, count) = self.of_face(f.nodes)?;
            for (l, w) in TRIANGLE {
                let mut p = [0.0; 3];
                l.iter().zip(corners).for_each(|(l, c)| add(&mut p, *l, c));
                let (n, _) = on_triangle(&flat, l, self.is_second());
                places.push(Place {
                    at: direction(o, middle, p),
                    weight: w * flat.area,
                    own: own.into_iter().zip(n).take(count).collect(),
                });
            }
        }
        let room = self.model.permittivity[0];
        let even = (0..3).map(|k| {
            let mut e = [0.0; 3];
            e[k] = 1.0;
            room.times(e)[k] / 3.0
        });
        let even = EPSILON_0 * even.sum::<f64>();
        let (level, along) = self.held;
        let [first, second] = orders(mesh, o);
        let more = |order: usize| {
            if order == first || order == second {
                return 0.0;
            }
            let k = order as f64;
            let (wanted, bent) = match o.dimensions() {
                3 => (k + 1.0, k * (k + 1.0)),
                _ => (k, k * k),
            };
            even * (wanted / o.radius - level - along * bent / o.radius.powi(2))
        };
        Ok(Beyond::of(mesh, o, &places, self.size, more))
    }

    /// The charges (C) that sit in insulators, at the unknowns.
    pub fn charges(&self) -> Result<Vec<f64>, ElectroError> {
        let mut out = vec![0.0; self.size];
        let mesh = self.model.mesh;
        for c in &self.model.charges {
            match &c.on {
                ChargeOn::Region { region, density } => {
                    let own = |t: &usize| mesh.region[*t] == *region;
                    for t in (0..mesh.tets.len()).filter(own) {
                        let tet = self.element(t);
                        let (own, count) = self.of_tet(t);
                        for (l, w) in tet.product_rule() {
                            let Some(p) = tet.at(l) else { continue };
                            for i in 0..count {
                                out[own[i]] += w * p.volume * density * p.n[i];
                            }
                        }
                    }
                }
                ChargeOn::Faces { faces, density } => {
                    for f in faces {
                        let places = f.map(|v| mesh.nodes[v as usize]);
                        let Some(flat) = FlatTriangle::of(places) else {
                            continue;
                        };
                        let (own, count) = self.of_face(*f)?;
                        for (l, w) in TRIANGLE {
                            let (n, _) = on_triangle(&flat, l, self.is_second());
                            for i in 0..count {
                                out[own[i]] += w * flat.area * density * n[i];
                            }
                        }
                    }
                }
            }
        }
        Ok(out)
    }

    /// The unknowns on the grounded sides of the room.
    pub fn grounded(&self) -> Result<Vec<bool>, ElectroError> {
        let mut out = vec![false; self.size];
        let o = &self.model.outside;
        for f in &self.model.mesh.outer {
            let is = match f.side {
                ROUND => o.round == RoundEdge::Across,
                w => o.walls[usize::from(w)] == WallEdge::Across,
            };
            if is {
                let (own, count) = self.of_face(f.nodes)?;
                own[..count].iter().for_each(|i| out[*i] = true);
            }
        }
        Ok(out)
    }

    /// The conductor each unknown belongs to.
    pub fn conductors(&self) -> Result<Vec<Option<u32>>, ElectroError> {
        let mut out: Vec<Option<u32>> = vec![None; self.size];
        let mesh = self.model.mesh;
        let mut take = |i: usize, c: u32| match out[i] {
            Some(other) if other != c => {
                let name = |c: u32| self.model.conductors[c as usize].name.clone();
                Err(ElectroError::Touching(name(other), name(c)))
            }
            _ => {
                out[i] = Some(c);
                Ok(())
            }
        };
        for (c, conductor) in self.model.conductors.iter().enumerate() {
            for t in 0..mesh.tets.len() {
                if conductor.on.regions.contains(&mesh.region[t]) {
                    let (own, count) = self.of_tet(t);
                    for i in &own[..count] {
                        take(*i, c as u32)?;
                    }
                }
            }
            for f in &conductor.on.faces {
                let (own, count) = self.of_face(*f)?;
                for i in &own[..count] {
                    take(*i, c as u32)?;
                }
            }
        }
        Ok(out)
    }
}
