// SPDX-License-Identifier: AGPL-3.0-or-later
//! The equations of the electric field (docs/design/waves.md, "The
//! equations"):
//!
//! `∫ 1/μ curl E · curl v - k² ∫ ε E · v + j k ∫ (Z0/Zs) E · v = 0`,
//!
//! the last one over faces with a surface impedance `Zs` and over bodies that
//! carry a current. Each part is one matrix that does not follow the
//! frequency, times a number that does, so a sweep needs them only once.

use crate::faces::{Roughness, Sheet};
use crate::model::{Medium, Metal, WaveModel, WaveOptions};
use crate::pattern::pattern;
use crate::surfaces::{Skin, Surfaces};
use crate::vector::{dot, J, NOTHING, ONE};
use crate::{WaveError, Z0};
use faer::c64;
use kangal_field::edge::{
    edge_functions, triangle_functions, EdgeOrder, EdgeSpace, FlatTriangle, MOST, MOST_ON_FACE,
};
use kangal_field::tet::{Tet, TRIANGLE};
use kangal_field::vec3;
use kangal_field::{Bary, ElementType};
use kangal_linsolve::Csr;

/// How the number before a matrix follows the wave number.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Law {
    /// Not at all: the curls.
    Curls,
    /// `-k²`: the field itself.
    Field,
    /// `j k`: currents through bodies, and faces that take waves in.
    Current,
    /// `(1 + j)/2 √k`: metal with a skin.
    Skin,
    /// `-k² ε(k)`: a material that follows the frequency.
    Of(Medium),
    /// `j k Z0 / Zs(k)`: metal that is rough or has a coat.
    Metal(Metal),
    /// `j k Z0 Y(k)`: a sheet, both of its sides together.
    Sheet(Sheet),
}

impl Law {
    pub fn factor(self, k: f64) -> c64 {
        match self {
            Law::Curls => ONE,
            Law::Field => ONE * (-k * k),
            Law::Current => J * k,
            Law::Skin => (ONE + J) * (0.5 * k.sqrt()),
            // Its current through the body has a term of its own.
            Law::Of(m) => {
                let steady = Medium {
                    resistivity: None,
                    ..m
                };
                steady.permittivity_at(k) * (-k * k)
            }
            Law::Metal(m) => J * (k * Z0) / m.surface_impedance(k),
            Law::Sheet(s) => J * (k * Z0) * s.admittance(k),
        }
    }
}

pub(crate) struct Term {
    pub law: Law,
    /// In the order of the values of [`System::pattern`].
    pub values: Vec<c64>,
}

/// An unknown that is not there: 0 in metal.
pub(crate) const GONE: u32 = u32::MAX;

/// The matrices of a model and the numbers of its unknowns: first those that
/// are free, then those of ports.
pub(crate) struct System {
    pub space: EdgeSpace,
    /// Of each function of `space` its unknown, or [`GONE`].
    pub place: Vec<u32>,
    pub inner: usize,
    pub count: usize,
    pub pattern: Csr,
    pub terms: Vec<Term>,
    /// The part between free unknowns, and where its values stand in the
    /// whole.
    pub inner_pattern: Csr,
    inner_from: Vec<usize>,
}

/// The matrices of one element.
pub(crate) struct Element {
    pub curls: [[c64; MOST]; MOST],
    pub field: [[c64; MOST]; MOST],
    /// `field` with the factors of the permittivity along X, Y and Z.
    swings: [[c64; MOST]; MOST],
}

/// The matrix of `law` among `all`, made when it is new.
fn own_place(all: &mut Vec<(Law, Vec<c64>)>, law: Law, size: usize) -> &mut Vec<c64> {
    let at = all.iter().position(|(l, _)| *l == law).unwrap_or_else(|| {
        all.push((law, vec![NOTHING; size]));
        all.len() - 1
    });
    &mut all[at].1
}

/// The unknowns of an element that are there.
fn there(place: &[u32], ids: &[usize]) -> Vec<u32> {
    let all = ids.iter().map(|i| place[*i]);
    all.filter(|p| *p != GONE).collect()
}

impl System {
    /// `closed`: for resonances; every metal is a perfect one, and what is
    /// lost is found afterwards.
    pub fn new(
        model: &WaveModel,
        surfaces: &Surfaces,
        options: &WaveOptions,
        closed: bool,
    ) -> Result<System, WaveError> {
        let order = match options.second_order {
            true => EdgeOrder::SecondWithGradients,
            false => EdgeOrder::First,
        };
        let space = EdgeSpace::new(&surfaces.tets, order);
        let (place, inner, count) = numbers(&space, surfaces, closed);
        let n = order.count();
        let of = |t: usize| there(&place, &space.of_tet(t)[..n]);
        let pattern = pattern(count, surfaces.tets.len(), of);
        let (inner_pattern, inner_from) = inner_part(&pattern, inner);
        let mut out = System {
            space,
            place,
            inner,
            count,
            pattern,
            terms: Vec::new(),
            inner_pattern,
            inner_from,
        };
        out.fill(model, surfaces, options)?;
        Ok(out)
    }

    fn fill(
        &mut self,
        model: &WaveModel,
        surfaces: &Surfaces,
        options: &WaveOptions,
    ) -> Result<(), WaveError> {
        let nothing = || vec![NOTHING; self.pattern.nnz()];
        let (mut curls, mut field) = (nothing(), nothing());
        let (mut current, mut skin) = (nothing(), nothing());
        // Of what follows the frequency each its own way.
        let mut others: Vec<(Law, Vec<c64>)> = Vec::new();
        let n = self.space.order.count();
        for (t, own) in surfaces.of_mesh.iter().enumerate() {
            if t % 1024 == 0 && (options.stopped)() {
                return Err(WaveError::Stopped);
            }
            let own = *own as usize;
            let region = model.mesh.region[own];
            let Some(medium) = model.medium(region) else {
                continue;
            };
            let e = self.element(model, own, medium.along)?;
            let ids = &self.space.of_tet(t)[..n];
            let over = ONE / medium.permeability;
            let carried = medium.resistivity.map(|r| ONE * (Z0 / r));
            self.spread(ids, &mut curls, |i, j| over * e.curls[i][j]);
            match medium.spread {
                None => self.spread(ids, &mut field, |i, j| medium.swinging() * e.swings[i][j]),
                // Its directions are in the matrix.
                Some(_) => {
                    let law = Law::Of(Medium {
                        along: [1.0; 3],
                        permeability: 1.0,
                        ..*medium
                    });
                    let into = own_place(&mut others, law, self.pattern.nnz());
                    self.spread(ids, into, |i, j| e.swings[i][j]);
                }
            }
            if let Some(c) = carried {
                self.spread(ids, &mut current, |i, j| c * e.field[i][j]);
            }
        }
        for s in &surfaces.skins {
            let sides = s.sides.len() as f64;
            let own = surfaces.of_mesh[s.sides[0].tet] as usize;
            let Some(medium) = model.medium(model.mesh.region[own]) else {
                continue;
            };
            if let Some(sheet) = s.sheet {
                let into = own_place(&mut others, Law::Sheet(sheet), self.pattern.nnz());
                self.add_face(model, s, 1.0, into)?;
                continue;
            }
            match s.metal {
                Some(Metal::Perfect) => {}
                Some(Metal::Lossy {
                    of,
                    roughness: Roughness::Times(rough),
                    coat: None,
                }) => {
                    let by = sides * (2.0 * Z0 / (of.permeability * of.resistivity)).sqrt() / rough;
                    self.add_face(model, s, by, &mut skin)?;
                }
                Some(metal) => {
                    let into = own_place(&mut others, Law::Metal(metal), self.pattern.nnz());
                    self.add_face(model, s, sides, into)?;
                }
                None => {
                    if medium.spread.is_some() || !medium.is_even() {
                        let what = "a material by frequency or direction at an open end";
                        return Err(WaveError::BadValue(what.into()));
                    }
                    let by = (medium.permittivity / medium.permeability).sqrt();
                    self.add_face(model, s, by, &mut current)?;
                }
            }
        }
        let all = [
            (Law::Curls, curls),
            (Law::Field, field),
            (Law::Current, current),
            (Law::Skin, skin),
        ];
        let needed = |t: &(Law, Vec<c64>)| t.1.iter().any(|v| *v != NOTHING);
        let all = all.into_iter().chain(others).filter(needed);
        self.terms = all.map(|(law, values)| Term { law, values }).collect();
        Ok(())
    }

    /// The integrals of element `own` of the mesh, stretched where it lies in
    /// the layer.
    pub fn element(
        &self,
        model: &WaveModel,
        own: usize,
        along: [f64; 3],
    ) -> Result<Element, WaveError> {
        let order = self.space.order;
        let n = order.count();
        let nodes = model.mesh.tets[own];
        let tet = straight(model.mesh.corners(own));
        let bad = || WaveError::BadMesh("an element has no volume".into());
        let (g, volume) = tet.corner_gradients(&[0.25; 4]).ok_or_else(bad)?;
        let mut out = Element {
            curls: [[NOTHING; MOST]; MOST],
            field: [[NOTHING; MOST]; MOST],
            swings: [[NOTHING; MOST]; MOST],
        };
        let is_even = along == [1.0; 3];
        let open = model.open.as_ref();
        let layered = open.is_some_and(|o| {
            let corners = model.mesh.corners(own);
            corners.iter().any(|p| o.at(*p).is_some())
        });
        if layered && !is_even {
            let what = "a material by direction in the layer waves die out in";
            return Err(WaveError::BadValue(what.into()));
        }
        let rule = rule(order != EdgeOrder::First || layered);
        let (mut curls, mut field) = ([[0.0; MOST]; MOST], [[0.0; MOST]; MOST]);
        let mut swings = [[0.0; MOST]; MOST];
        for (l, w) in rule {
            let f = edge_functions(order, &nodes, &g, l);
            let w = w * volume;
            if let Some(s) = open.filter(|_| layered).and_then(|o| o.at(tet.place(l))) {
                for j in 0..n {
                    let (c, v) = (s.over(f.curl[j]), s.times(f.value[j]));
                    for i in 0..=j {
                        out.curls[i][j] += dot(f.curl[i], c) * w;
                        out.field[i][j] += dot(f.value[i], v) * w;
                    }
                }
                continue;
            }
            for j in 0..n {
                for i in 0..=j {
                    curls[i][j] += w * vec3::dot(f.curl[i], f.curl[j]);
                    field[i][j] += w * vec3::dot(f.value[i], f.value[j]);
                }
            }
            if is_even {
                continue;
            }
            for j in 0..n {
                let v = f.value[j];
                let v = [0, 1, 2].map(|a| along[a] * v[a]);
                for i in 0..=j {
                    swings[i][j] += w * vec3::dot(f.value[i], v);
                }
            }
        }
        for j in 0..n {
            for i in 0..=j {
                out.curls[i][j] += ONE * curls[i][j];
                out.field[i][j] += ONE * field[i][j];
                out.swings[i][j] = match is_even {
                    true => out.field[i][j],
                    false => ONE * swings[i][j],
                };
                out.curls[j][i] = out.curls[i][j];
                out.field[j][i] = out.field[i][j];
                out.swings[j][i] = out.swings[i][j];
            }
        }
        Ok(out)
    }

    /// Adds the entries of an element with the functions `ids`.
    fn spread(&self, ids: &[usize], into: &mut [c64], of: impl Fn(usize, usize) -> c64) {
        for (i, a) in ids.iter().enumerate() {
            let row = self.place[*a];
            if row == GONE {
                continue;
            }
            for (j, b) in ids.iter().enumerate() {
                let column = self.place[*b];
                if column == GONE {
                    continue;
                }
                let at = self.pattern.position(row as usize, column as usize);
                into[at.expect("an entry of the pattern")] += of(i, j);
            }
        }
    }

    /// Adds `by ∫ E · v` over a face, for the parts along it.
    fn add_face(
        &self,
        model: &WaveModel,
        skin: &Skin,
        by: f64,
        into: &mut [c64],
    ) -> Result<(), WaveError> {
        let order = self.space.order;
        let bad = || WaveError::BadMesh("a face has no area".into());
        let flat = flat_of(model, skin.nodes).ok_or_else(bad)?;
        let ids = self.space.of_face(skin.nodes).ok_or_else(bad)?;
        let n = order.on_face();
        let mut m = [[0.0; MOST_ON_FACE]; MOST_ON_FACE];
        for (l, w) in &TRIANGLE {
            let f = triangle_functions(order, skin.nodes, &flat, l);
            for i in 0..n {
                for j in 0..n {
                    m[i][j] += w * flat.area * vec3::dot(f.value[i], f.value[j]);
                }
            }
        }
        self.spread(&ids[..n], into, |i, j| ONE * (by * m[i][j]));
        Ok(())
    }

    /// The values of the whole matrix at a wave number.
    pub fn values(&self, k: f64) -> Vec<c64> {
        let mut out = vec![NOTHING; self.pattern.nnz()];
        for t in &self.terms {
            let f = t.law.factor(k);
            for (o, v) in out.iter_mut().zip(&t.values) {
                *o += f * *v;
            }
        }
        out
    }

    /// Of `values` of the whole those between free unknowns.
    pub fn inside(&self, values: &[c64]) -> Vec<c64> {
        self.inner_from.iter().map(|i| values[*i]).collect()
    }

    /// `y = A x` with `values` of the whole; `x` is mostly 0.
    pub fn times_sparse(&self, values: &[c64], x: &[(u32, c64)]) -> Vec<c64> {
        let mut y = vec![NOTHING; self.count];
        for (r, x) in x {
            // The matrix is symmetric: a row is a column.
            for at in self.pattern.indptr[*r as usize]..self.pattern.indptr[*r as usize + 1] {
                y[self.pattern.indices[at] as usize] += values[at] * *x;
            }
        }
        y
    }

    /// Of a solution the value of every function of an element.
    pub fn of_tet(&self, x: &[c64], t: usize) -> [c64; MOST] {
        let ids = self.space.of_tet(t);
        let n = self.space.order.count();
        let mut out = [NOTHING; MOST];
        for (o, i) in out.iter_mut().zip(ids).take(n) {
            let p = self.place[i];
            if p != GONE {
                *o = x[p as usize];
            }
        }
        out
    }
}

/// Which functions are free, which belong to ports, which are 0.
fn numbers(space: &EdgeSpace, surfaces: &Surfaces, closed: bool) -> (Vec<u32>, usize, usize) {
    #[derive(Clone, Copy, PartialEq)]
    enum Is {
        Free,
        OfPort,
        Gone,
    }
    let n = space.order.on_face();
    let mut is = vec![Is::Free; space.size()];
    let ids = |s: &Skin| space.of_face(s.nodes).expect("a face of the mesh");
    for s in surfaces.ports.iter().flatten() {
        ids(s)[..n].iter().for_each(|i| is[*i] = Is::OfPort);
    }
    for s in surfaces.skins.iter().filter(|s| s.metal.is_some()) {
        let perfect = closed || s.metal == Some(Metal::Perfect);
        for i in &ids(s)[..n] {
            // The mode of a port ends at metal, also at one that loses.
            if perfect || is[*i] == Is::OfPort {
                is[*i] = Is::Gone;
            }
        }
    }
    let mut place = vec![GONE; space.size()];
    let mut next = 0u32;
    for kind in [Is::Free, Is::OfPort] {
        for (p, is) in place.iter_mut().zip(&is) {
            if *is == kind {
                *p = next;
                next += 1;
            }
        }
    }
    let inner = is.iter().filter(|i| **i == Is::Free).count();
    (place, inner, next as usize)
}

fn inner_part(whole: &Csr, inner: usize) -> (Csr, Vec<usize>) {
    let mut out = Csr {
        nrows: inner,
        ncols: inner,
        indptr: vec![0],
        indices: Vec::new(),
        vals: Vec::new(),
    };
    let mut from = Vec::new();
    for r in 0..inner {
        for at in whole.indptr[r]..whole.indptr[r + 1] {
            if (whole.indices[at] as usize) < inner {
                out.indices.push(whole.indices[at]);
                from.push(at);
            }
        }
        out.indptr.push(out.indices.len());
    }
    out.vals = vec![0.0; from.len()];
    (out, from)
}

/// An element with straight edges.
pub(crate) fn straight(corners: [vec3::V3; 4]) -> Tet {
    let mut x = [[0.0; 3]; 10];
    x[..4].copy_from_slice(&corners);
    Tet {
        ty: ElementType::Tet4,
        x,
    }
}

/// Integration points of a product of two functions.
pub(crate) fn rule(fine: bool) -> &'static [(Bary, f64)] {
    let ty = match fine {
        true => ElementType::Tet10,
        false => ElementType::Tet4,
    };
    let x = [[0.0; 3]; 10];
    Tet { ty, x }.product_rule()
}

pub(crate) fn flat_of(model: &WaveModel, nodes: [u32; 3]) -> Option<FlatTriangle> {
    FlatTriangle::of(nodes.map(|v| model.mesh.nodes[v as usize]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faces::Conducts;

    /// `j k Z0 / Zs` with `Zs = (1 + j) R`.
    #[test]
    fn the_law_of_the_skin_is_that_of_its_impedance() {
        let (rho, mu, k) = (1.7e-5, 2.0, 0.21);
        let metal = Metal::Lossy {
            of: Conducts {
                resistivity: rho,
                permeability: mu,
            },
            roughness: Roughness::Times(1.0),
            coat: None,
        };
        let zs = (ONE + J) * metal.surface_resistance(k);
        let wanted = J * (k * Z0) / zs;
        let found = Law::Skin.factor(k) * (2.0 * Z0 / (mu * rho)).sqrt();
        assert!((found - wanted).norm() < 1e-9 * wanted.norm());
        let same = Law::Metal(metal).factor(k);
        assert!((same - wanted).norm() < 1e-9 * wanted.norm());
    }
}
