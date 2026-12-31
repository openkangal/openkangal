// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bars inside a body and thin coats on its faces, without elements of their own
//! (docs/design/directions.md, "Bars inside"). They move with the body: the strain
//! along a bar is that of the element it lies in, and its stiffness goes to the
//! nodes of that element (Phillips and Zienkiewicz 1976).

use super::law::{dual, factor};
use super::Placed;
use crate::element::{gradients, shape};
use crate::FeError;
use kangal_field::solid::face_place;
use kangal_field::{ElementSearch, ElementType, Mesh};
use std::collections::BTreeMap;

type V3 = [f64; 3];

/// A bar along a line of points.
#[derive(Clone, Debug, PartialEq)]
pub struct Rod {
    pub line: Vec<V3>,
    /// mm².
    pub area: f64,
    /// MPa.
    pub young: f64,
}

/// A thin layer on faces of the mesh, the same in every direction.
#[derive(Clone, Debug, PartialEq)]
pub struct Coat {
    /// Element and its local face.
    pub faces: Vec<(u32, u8)>,
    /// mm.
    pub thickness: f64,
    pub young: f64,
    pub poisson: f64,
}

/// A piece of a bar in one element.
#[derive(Clone, Debug)]
struct Bit {
    /// From the start of the bar to its middle, mm.
    along: f64,
    at: V3,
    nodes: Vec<u32>,
    /// The strain for unit motions of the nodes.
    strain: Vec<V3>,
}

#[derive(Debug, PartialEq)]
pub enum InsideError {
    /// This bar leaves the body here.
    Outside {
        rod: usize,
        at: V3,
    },
    Fe(FeError),
}

impl From<FeError> for InsideError {
    fn from(e: FeError) -> InsideError {
        InsideError::Fe(e)
    }
}

/// What is inside a body, on one mesh.
#[derive(Clone, Debug, Default)]
pub struct Inside {
    /// What it adds to the stiffness of an element, row by row.
    more: BTreeMap<usize, Vec<f64>>,
    rods: Vec<Vec<Bit>>,
}

/// A piece of a bar is no longer than this part of its element.
const PIECE: f64 = 1.0 / 8.0;
/// A bar may lie this part of an element off the mesh, whose faces are not as
/// round as those of the body.
const OFF: f64 = 0.05;

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn over(a: V3, by: f64) -> V3 {
    a.map(|v| v / by)
}

/// The modulus of a body with the constants `d` along `t`, pulled that way alone.
fn modulus(d: &[[f64; 6]; 6], t: V3) -> Option<f64> {
    let [x, y, z] = t;
    let pull = [x * x, y * y, z * z, y * z, x * z, x * y];
    let soft = dual(&factor(d)?, &pull);
    (soft > 0.0).then(|| 1.0 / soft)
}

/// Adds `by` times the product of two rows of strains.
fn add(out: &mut [f64], [a, b]: [&[V3]; 2], by: f64) {
    let width = 3 * a.len();
    for (r, left) in a.iter().flatten().enumerate() {
        for (c, right) in b.iter().flatten().enumerate() {
            out[r * width + c] += by * left * right;
        }
    }
}

impl Inside {
    /// `law`: stress for a unit strain of each element. A bar takes the place of
    /// the body it lies in, a coat lies on it.
    pub fn new(
        mesh: &Mesh,
        law: &dyn Fn(usize) -> [[f64; 6]; 6],
        rods: &[Rod],
        coats: &[Coat],
    ) -> Result<Inside, InsideError> {
        let good = |v: f64| v > 0.0 && v.is_finite();
        let sound = rods.iter().all(|r| good(r.area) && good(r.young))
            && coats
                .iter()
                .all(|c| good(c.thickness) && good(c.young) && c.poisson > -1.0 && c.poisson < 0.5);
        if !sound {
            return Err(FeError::BadMaterial.into());
        }
        let mut out = Inside::default();
        if !rods.is_empty() {
            let search = ElementSearch::new(mesh).map_err(|_| FeError::BadReference)?;
            for (n, rod) in rods.iter().enumerate() {
                let bits = out.lay(mesh, &search, law, n, rod)?;
                out.rods.push(bits);
            }
        }
        for coat in coats {
            for (e, face) in &coat.faces {
                out.cover(mesh, *e as usize, usize::from(*face), coat)?;
            }
        }
        Ok(out)
    }

    fn of(&mut self, e: usize, nodes: usize) -> &mut Vec<f64> {
        let size = (3 * nodes).pow(2);
        self.more.entry(e).or_insert_with(|| vec![0.0; size])
    }

    fn lay(
        &mut self,
        mesh: &Mesh,
        search: &ElementSearch,
        law: &dyn Fn(usize) -> [[f64; 6]; 6],
        number: usize,
        rod: &Rod,
    ) -> Result<Vec<Bit>, InsideError> {
        let (mut bits, mut before) = (Vec::new(), 0.0);
        for ends in rod.line.windows(2) {
            let way: V3 = std::array::from_fn(|k| ends[1][k] - ends[0][k]);
            let long = dot(way, way).sqrt();
            if long <= 0.0 {
                continue;
            }
            let t = over(way, long);
            let on = |s: f64| -> V3 { std::array::from_fn(|k| ends[0][k] + s * t[k]) };
            let find = |p: V3| {
                let outside = || InsideError::Outside { rod: number, at: p };
                let place = search.locate(p).ok_or_else(outside)?;
                let (_, conn) = search.element(place.element);
                let corner = |k: usize| mesh.nodes[conn[k] as usize];
                let (a, b) = (corner(0), corner(1));
                let side: V3 = std::array::from_fn(|k| b[k] - a[k]);
                let side = dot(side, side).sqrt();
                match place.distance <= OFF * side {
                    true => Ok((place, side)),
                    false => Err(outside()),
                }
            };
            let mut s = 0.0;
            while s < long {
                let (_, side) = find(on(s))?;
                // The last piece takes a rest too short for one.
                let step = PIECE * side;
                let step = if long - s < 1.5 * step {
                    long - s
                } else {
                    step
                };
                let at = on(s + 0.5 * step);
                let (place, _) = find(at)?;
                let e = place.element;
                let (ty, conn) = search.element(e);
                let [a, b, c, d] = place.at;
                let local = if ty.is_tet() { [b, c, d] } else { [a, b, c] };
                let (_, g, _) =
                    gradients(ty, &mesh.nodes, conn, local).ok_or(FeError::BadElement(e))?;
                let strain: Vec<V3> = (g[..conn.len()].iter())
                    .map(|g| t.map(|v| v * dot(*g, t)))
                    .collect();
                let own = modulus(&law(e), t).ok_or(FeError::BadMaterial)?;
                let by = (rod.young - own) * rod.area * step;
                add(self.of(e, conn.len()), [&strain, &strain], by);
                bits.push(Bit {
                    along: before + s + 0.5 * step,
                    at,
                    nodes: conn.to_vec(),
                    strain,
                });
                s += step;
            }
            before += long;
        }
        Ok(bits)
    }

    fn cover(
        &mut self,
        mesh: &Mesh,
        e: usize,
        face: usize,
        coat: &Coat,
    ) -> Result<(), InsideError> {
        if e >= mesh.element_count() || face >= mesh.element_type(e).faces().len() {
            return Err(FeError::BadReference.into());
        }
        let (ty, conn) = (mesh.element_type(e), mesh.element(e));
        let (young, nu) = (coat.young, coat.poisson);
        let q = coat.thickness * young / (1.0 - nu * nu);
        for (on, w) in face_rule(ty, face) {
            let (local, along) = face_place(ty, face, on);
            let (_, slopes) = shape(ty, local);
            // The ways over the face there.
            let [u, v] = along.map(|l| {
                let mut out = [0.0; 3];
                for (n, slope) in conn.iter().zip(&slopes) {
                    let (x, by) = (mesh.nodes[*n as usize], dot(*slope, l));
                    (0..3).for_each(|k| out[k] += by * x[k]);
                }
                out
            });
            let normal = cross(u, v);
            let area = dot(normal, normal).sqrt();
            if area.is_nan() || area <= 0.0 {
                return Err(FeError::BadElement(e).into());
            }
            let first = over(u, dot(u, u).sqrt());
            let second = cross(over(normal, area), first);
            let (_, g, _) =
                gradients(ty, &mesh.nodes, conn, local).ok_or(FeError::BadElement(e))?;
            let rows =
                |f: &dyn Fn(&V3) -> V3| -> Vec<V3> { g[..conn.len()].iter().map(f).collect() };
            let one = rows(&|g| first.map(|v| v * dot(*g, first)));
            let two = rows(&|g| second.map(|v| v * dot(*g, second)));
            let shear = rows(&|g| {
                let [a, b] = [dot(*g, first), dot(*g, second)];
                std::array::from_fn(|k| b * first[k] + a * second[k])
            });
            let by = w * area * q;
            let out = self.of(e, conn.len());
            add(out, [&one, &one], by);
            add(out, [&two, &two], by);
            add(out, [&one, &two], nu * by);
            add(out, [&two, &one], nu * by);
            add(out, [&shear, &shear], 0.5 * (1.0 - nu) * by);
        }
        Ok(())
    }

    /// Adds what lies in element `e` to its stiffness.
    pub(super) fn add_to(&self, e: usize, ke: &mut [f64]) {
        if let Some(more) = self.more.get(&e) {
            ke.iter_mut().zip(more).for_each(|(k, m)| *k += m);
        }
    }

    /// The strain energy it has beyond that of the body, under `u`.
    pub(super) fn energy(&self, mesh: &Mesh, u: &[f64]) -> f64 {
        let mut out = 0.0;
        for (e, more) in &self.more {
            let own: Vec<f64> = (mesh.element(*e).iter())
                .flat_map(|n| [0, 1, 2].map(|k| u[3 * *n as usize + k]))
                .collect();
            for (row, a) in more.chunks_exact(own.len()).zip(&own) {
                out += 0.5 * a * row.iter().zip(&own).map(|(k, b)| k * b).sum::<f64>();
            }
        }
        out
    }

    /// The strain along bar `rod` under `u`, three per node: how far from its
    /// start, where, and the strain. Each is the mean over the pieces of one
    /// element, since a strain jumps from one to the next.
    pub fn strains(&self, rod: usize, u: &[f64]) -> Vec<(f64, V3, f64)> {
        let mut out: Vec<(f64, V3, f64)> = Vec::new();
        let all = self.rods.get(rod).map_or(&[][..], Vec::as_slice);
        for own in all.chunk_by(|a, b| a.nodes == b.nodes) {
            let count = own.len() as f64;
            let strain = |b: &Bit| -> f64 {
                let pairs = b.nodes.iter().zip(&b.strain);
                let one = |(n, g): (&u32, &V3)| {
                    let at = 3 * *n as usize;
                    dot(*g, [u[at], u[at + 1], u[at + 2]])
                };
                pairs.map(one).sum()
            };
            let middle = &own[own.len() / 2];
            out.push((
                own.iter().map(|b| b.along).sum::<f64>() / count,
                middle.at,
                own.iter().map(strain).sum::<f64>() / count,
            ));
        }
        out
    }
}

/// Points on a face with their weights; on a triangle these sum to a half.
fn face_rule(ty: ElementType, face: usize) -> Vec<([f64; 2], f64)> {
    if ty.faces()[face].len() == 3 {
        let (a, b) = (1.0 / 6.0, 2.0 / 3.0);
        return [[a, a], [b, a], [a, b]].map(|p| (p, 1.0 / 6.0)).to_vec();
    }
    let g = 1.0 / 3f64.sqrt();
    [[-g, -g], [g, -g], [g, g], [-g, g]]
        .map(|p| (p, 1.0))
        .to_vec()
}

impl Placed {
    /// The same body with bars inside and coats on it, made for the same mesh.
    #[must_use]
    pub fn with_inside(mut self, inside: std::sync::Arc<Inside>) -> Placed {
        self.inside = Some(inside);
        self
    }

    pub fn inside(&self) -> Option<&Inside> {
        self.inside.as_deref()
    }
}

#[cfg(test)]
#[path = "inside_tests.rs"]
mod tests;
