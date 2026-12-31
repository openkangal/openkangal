// SPDX-License-Identifier: AGPL-3.0-or-later
//! The equations of the vector potential: what is left of them at a field,
//! how they change with it, and the energy whose lowest place they are.

use super::boundary::{beyond, factor, net_current, open_faces, round_side, OpenFace};
use super::gauge::{free, Metal};
use super::laws::{straight, times, Answer, Slope};
use super::model::{MagneticModel, Winding};
use super::potential::gradients;
use crate::beyond::{Beyond, Joined};
use crate::direct::Numbering;
use crate::ElectroError;
use kangal_field::edge::{edge_functions, EdgeFunctions, EdgeOrder, EdgeSpace, MOST};
use kangal_field::vec3::{add, dot, sub, V3};
use kangal_field::Bary;
use kangal_linsolve::Csr;

pub(super) struct Equations<'a> {
    pub model: &'a MagneticModel<'a>,
    pub space: EdgeSpace,
    pub numbers: Numbering,
    faces: Vec<OpenFace>,
    /// What the slope leaves out of the space beyond the room, for all
    /// unknowns and for the free ones.
    beyond: Beyond,
    pub beyond_free: Beyond,
    /// The rows and columns of the matrix between free unknowns.
    pattern: Csr,
    /// How each element answers, when that is not to follow from its material.
    pub frozen: Option<Vec<Slope>>,
    /// The flux density from outside, V·s/mm²: the potential holds only what
    /// is added to it.
    pub even: V3,
    /// What is left of the remanence of each element; empty: all of it.
    pub shares: Vec<f64>,
}

/// What is left at a potential, and the energy there.
pub(super) struct Left {
    pub side: Vec<f64>,
    pub energy: f64,
}

impl<'a> Equations<'a> {
    pub fn new(
        model: &'a MagneticModel<'a>,
        order: EdgeOrder,
        metal: Metal,
    ) -> Result<Equations<'a>, ElectroError> {
        let space = EdgeSpace::new(&model.mesh.tets, order);
        let free = free(model.mesh, &space, &model.outside, metal);
        let numbers = Numbering::of(free.into_iter());
        let faces = open_faces(model.mesh, &model.outside);
        let beyond = beyond(model.mesh, &model.outside, &space, &faces)?;
        Ok(Equations {
            pattern: pattern(model.mesh.tets.len(), &space, &numbers),
            faces,
            beyond_free: beyond.inner(&numbers),
            beyond,
            model,
            space,
            numbers,
            frozen: None,
            even: [0.0; 3],
            shares: Vec::new(),
        })
    }

    /// The remanence in element `t`.
    pub fn kept(&self, t: usize) -> V3 {
        let mesh = self.model.mesh;
        self.model.materials[mesh.region[t] as usize]
            .remanence
            .at(mesh.centre(t))
    }

    /// What the material of element `t` does at a flux density; `kept`: the
    /// remanence there.
    pub fn answer(&self, t: usize, b: V3, kept: V3) -> Answer {
        match &self.frozen {
            Some(all) => straight(&all[t], b),
            None => {
                let share = self.shares.get(t).copied().unwrap_or(1.0);
                self.model.materials[self.model.mesh.region[t] as usize].answer(b, kept, share)
            }
        }
    }

    pub fn functions(&self, t: usize, g: &[V3; 4], l: &Bary) -> EdgeFunctions {
        edge_functions(self.space.order, &self.model.mesh.tets[t], g, l)
    }

    /// Points and weights at which products of flux densities are exact.
    pub fn rule(&self) -> &'static [(Bary, f64)] {
        let second = self.space.order != EdgeOrder::First;
        self.model.mesh.element(0, second).conduction_rule()
    }

    /// How many unknowns are gradients along edges; they are the last ones.
    pub fn gradients(&self) -> usize {
        match self.space.order {
            EdgeOrder::SecondWithGradients => self.space.edges.len(),
            _ => 0,
        }
    }

    /// Is a free unknown that of an edge?
    pub fn are_edges(&self) -> impl Iterator<Item = bool> + '_ {
        let edges = self.space.edges.len();
        let free = self.numbers.place.iter().enumerate();
        free.filter_map(move |(i, p)| p.map(|_| i < edges))
    }

    /// What `a` adds to the flux density in element `t`: `curl` at some point.
    fn flux(&self, own: &[usize; MOST], a: &[f64], curl: &[V3; MOST]) -> V3 {
        let mut b = [0.0; 3];
        for (i, c) in own.iter().zip(curl).take(self.space.order.count()) {
            add(&mut b, a[*i], *c);
        }
        b
    }

    /// The flux density at a point of an element.
    pub fn flux_at(&self, t: usize, g: &[V3; 4], l: &Bary, a: &[f64]) -> V3 {
        let mut b = self.flux(&self.space.of_tet(t), a, &self.functions(t, g, l).curl);
        add(&mut b, 1.0, self.even);
        b
    }

    /// The change of the equations with the potential, at `a`, without
    /// [`Equations::beyond_free`].
    pub fn slope(&self, a: &[f64]) -> Result<Csr, ElectroError> {
        let mut out = self.pattern.clone();
        let count = self.space.order.count();
        let model = self.model;
        for t in 0..model.mesh.tets.len() {
            let (g, volume) = gradients(model.mesh, t)?;
            let own = self.space.of_tet(t);
            let kept = self.kept(t);
            let mut k = [[0.0; MOST]; MOST];
            for (l, w) in self.rule() {
                let curl = self.functions(t, &g, l).curl;
                let mut b = self.flux(&own, a, &curl);
                add(&mut b, 1.0, self.even);
                let slope = self.answer(t, b, kept).slope;
                let turned: [V3; MOST] = curl.map(|c| times(&slope, c));
                for i in 0..count {
                    for j in 0..=i {
                        k[i][j] += w * volume * dot(curl[i], turned[j]);
                    }
                }
            }
            self.scatter(&mut out, &own, &k);
        }
        let nu = factor(model.mesh, &model.outside);
        for f in &self.faces {
            let (g, _) = gradients(model.mesh, f.tet)?;
            let own = self.space.of_tet(f.tet);
            let mut k = [[0.0; MOST]; MOST];
            for l in &f.points {
                let through = self.functions(f.tet, &g, l).curl.map(|c| dot(c, f.normal));
                for i in 0..count {
                    for j in 0..=i {
                        k[i][j] += nu * f.area / 3.0 * through[i] * through[j];
                    }
                }
            }
            self.scatter(&mut out, &own, &k);
        }
        Ok(out)
    }

    /// `matrix`, a slope, with what it leaves out.
    pub fn joined<'b>(&'b self, matrix: &'b Csr) -> Joined<'b> {
        Joined {
            matrix,
            beyond: &self.beyond_free,
        }
    }

    /// A matrix of zeros with the places of [`Equations::slope`].
    pub fn empty(&self) -> Csr {
        self.pattern.clone()
    }

    pub fn scatter(&self, out: &mut Csr, own: &[usize; MOST], k: &[[f64; MOST]; MOST]) {
        let count = self.space.order.count();
        for i in 0..count {
            let Some(row) = self.numbers.place[own[i]] else {
                continue;
            };
            for j in 0..count {
                let Some(column) = self.numbers.place[own[j]] else {
                    continue;
                };
                if let Some(at) = out.position(row as usize, column as usize) {
                    out.vals[at] += k[i.max(j)][i.min(j)];
                }
            }
        }
    }

    /// `∫ σ N N` with the places of [`Equations::slope`]; `conductivity`: S/mm
    /// of a region.
    pub fn metal(&self, conductivity: &dyn Fn(u32) -> f64) -> Result<Csr, ElectroError> {
        let mesh = self.model.mesh;
        let mut out = self.empty();
        let count = self.space.order.count();
        let second = self.space.order != EdgeOrder::First;
        for t in 0..mesh.tets.len() {
            let conductivity = conductivity(mesh.region[t]);
            if conductivity == 0.0 {
                continue;
            }
            let (g, volume) = gradients(mesh, t)?;
            let mut m = [[0.0; MOST]; MOST];
            for (l, w) in mesh.element(t, second).product_rule() {
                let value = self.functions(t, &g, l).value;
                for i in 0..count {
                    for j in 0..=i {
                        m[i][j] += w * volume * conductivity * dot(value[i], value[j]);
                    }
                }
            }
            self.scatter(&mut out, &self.space.of_tet(t), &m);
        }
        Ok(out)
    }

    /// The product of every function with a field that is even in elements.
    pub fn product(&self, density: &[(u32, V3)]) -> Result<Vec<f64>, ElectroError> {
        let mut out = vec![0.0; self.space.size()];
        for (t, j) in density {
            let t = *t as usize;
            let (g, volume) = gradients(self.model.mesh, t)?;
            let own = self.space.of_tet(t);
            for (l, w) in self.rule() {
                let value = self.functions(t, &g, l).value;
                for (i, n) in own.iter().zip(&value).take(self.space.order.count()) {
                    out[*i] += w * volume * dot(*n, *j);
                }
            }
        }
        Ok(out)
    }

    /// The right side of 1 A in all turns of a winding, at every unknown.
    pub fn current(&self, w: &Winding) -> Result<Vec<f64>, ElectroError> {
        let mut out = self.product(&w.density)?;
        let net = net_current(self.model.mesh, &self.model.outside, &w.density)?;
        self.around(net, &mut out)?;
        Ok(out)
    }

    /// Adds what a net current along a column does at its round side.
    pub fn around(&self, net: f64, side: &mut [f64]) -> Result<(), ElectroError> {
        let model = self.model;
        round_side(
            model.mesh,
            &self.space,
            &model.outside,
            &self.faces,
            net,
            side,
        )
    }

    /// `side`: that of all currents. Gives the side less what the field of
    /// `a` does, and the energy less the work of the currents.
    pub fn left(&self, a: &[f64], side: &[f64]) -> Result<Left, ElectroError> {
        let mut out = side.to_vec();
        let mut energy = -a.iter().zip(side).map(|(a, s)| a * s).sum::<f64>();
        let model = self.model;
        let count = self.space.order.count();
        // Of the field from outside: what holds it up lies beyond the room.
        let around = self.even.map(|b| b / crate::MU_0);
        for t in 0..model.mesh.tets.len() {
            let (g, volume) = gradients(model.mesh, t)?;
            let own = self.space.of_tet(t);
            let kept = self.kept(t);
            for (l, w) in self.rule() {
                let curl = self.functions(t, &g, l).curl;
                let added = self.flux(&own, a, &curl);
                let mut b = added;
                add(&mut b, 1.0, self.even);
                let answer = self.answer(t, b, kept);
                energy += w * volume * (answer.energy - dot(around, added));
                let h = sub(answer.h, around);
                for (i, c) in own.iter().zip(&curl).take(count) {
                    out[*i] -= w * volume * dot(h, *c);
                }
            }
        }
        let nu = factor(model.mesh, &model.outside);
        for f in &self.faces {
            let (g, _) = gradients(model.mesh, f.tet)?;
            let own = self.space.of_tet(f.tet);
            for l in &f.points {
                let curl = self.functions(f.tet, &g, l).curl;
                let through = dot(self.flux(&own, a, &curl), f.normal);
                let weight = nu * f.area / 3.0 * through;
                energy += 0.5 * weight * through;
                for (i, c) in own.iter().zip(&curl).take(count) {
                    out[*i] -= weight * dot(*c, f.normal);
                }
            }
        }
        energy += 0.5 * self.beyond.add(-1.0, a, &mut out);
        Ok(Left { side: out, energy })
    }
}

/// The places of the matrix that can hold something.
fn pattern(tets: usize, space: &EdgeSpace, numbers: &Numbering) -> Csr {
    let count = space.order.count();
    let free = |t: usize| {
        let own = space.of_tet(t);
        own.into_iter()
            .take(count)
            .filter_map(|i| numbers.place[i])
            .collect::<Vec<u32>>()
    };
    // The elements of each unknown, one list after the other.
    let mut start = vec![0usize; numbers.count + 1];
    for t in 0..tets {
        free(t).iter().for_each(|i| start[*i as usize + 1] += 1);
    }
    for i in 0..numbers.count {
        start[i + 1] += start[i];
    }
    let mut next = start.clone();
    let mut of = vec![0u32; start[numbers.count]];
    for t in 0..tets {
        for i in free(t) {
            of[next[i as usize]] = t as u32;
            next[i as usize] += 1;
        }
    }
    let mut out = Csr {
        nrows: numbers.count,
        ncols: numbers.count,
        indptr: vec![0],
        indices: Vec::new(),
        vals: Vec::new(),
    };
    let mut row: Vec<u32> = Vec::new();
    for i in 0..numbers.count {
        row.clear();
        for t in &of[start[i]..start[i + 1]] {
            row.extend(free(*t as usize));
        }
        row.sort_unstable();
        row.dedup();
        out.indices.extend(&row);
        out.indptr.push(out.indices.len());
    }
    out.vals = vec![0.0; out.indices.len()];
    out
}
