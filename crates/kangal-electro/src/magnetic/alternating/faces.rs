// SPDX-License-Identifier: AGPL-3.0-or-later
//! Currents that keep to faces: the skin of metal that is thick beside it, so
//! that nothing has to be meshed inside, and coats far thinner than it
//! (docs/design/electro.md, "Metal by its skin, and coats").
//!
//! Along such a face `E = -jω (A - Σ u e)` drives `Y E` by width. In thick
//! metal `Y = σ δ / (1 + j)` (M. A. Leontovich, 1948): the field falls off
//! inwards as in a flat half space. In a coat of the thickness `d` it is
//! `Y = σ d`: the field is the same on both sides.

use super::model::AlternatingModel;
use super::result::Swing;
use super::skin_depth;
use crate::magnetic::equations::Equations;
use crate::magnetic::laws::Law;
use crate::ElectroError;
use kangal_field::edge::{triangle_functions, FlatTriangle, MOST_ON_FACE};
use kangal_field::tet::TRIANGLE;
use kangal_field::vec3::{add, dot, V3};
use kangal_field::TET_FACES;
use kangal_linsolve::{c64, Csr};
use std::collections::{BTreeMap, BTreeSet};

/// Metal so thin that its current is the same all through it.
#[derive(Clone, Debug, PartialEq)]
pub struct Coat {
    /// The region it lies on, which takes up its heat.
    pub region: u32,
    pub faces: Vec<[u32; 3]>,
    /// S: conductivity times thickness.
    pub sheet: f64,
}

/// A region whose faces stand for it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BySkin {
    pub region: u32,
    /// mm.
    pub depth: f64,
    /// Twice its volume over its faces, mm: the thickness of a plate, the
    /// radius of a wire.
    pub thickness: f64,
}

/// What the current behind a face does to that along it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Behind {
    Skin,
    Coat,
}

impl Behind {
    /// Times `strength` it is `Y`.
    pub fn factor(self) -> c64 {
        match self {
            // 1 / (1 + j).
            Behind::Skin => c64::new(0.5, -0.5),
            Behind::Coat => c64::new(1.0, 0.0),
        }
    }
}

/// A face that carries current.
#[derive(Clone, Copy, Debug)]
pub(super) struct Carrying {
    pub nodes: [u32; 3],
    /// The element of its metal or below its coat.
    pub tet: u32,
    /// S: `σ δ` or `σ d`.
    pub strength: f64,
    pub behind: Behind,
    pub flat: FlatTriangle,
}

fn rising(mut f: [u32; 3]) -> [u32; 3] {
    f.sort_unstable();
    f
}

fn flat(model: &AlternatingModel, nodes: [u32; 3]) -> Result<FlatTriangle, ElectroError> {
    FlatTriangle::of(nodes.map(|v| model.mesh.nodes[v as usize]))
        .ok_or_else(|| ElectroError::BadMesh("a face has no area".into()))
}

fn no_way<T>(why: &str) -> Result<T, ElectroError> {
    Err(ElectroError::NoWay(why.into()))
}

/// Elements, and regions.
type AtFace = (Vec<u32>, Vec<u32>);

/// Of each face of the elements for which `of` holds: those elements, and
/// the regions of the others at it.
fn sides(model: &AlternatingModel, of: &dyn Fn(usize) -> bool) -> BTreeMap<[u32; 3], AtFace> {
    let mesh = model.mesh;
    let mut out: BTreeMap<[u32; 3], AtFace> = BTreeMap::new();
    let each = |t: usize| TET_FACES.map(|f| rising(f.map(|k| mesh.tets[t][k])));
    for t in (0..mesh.tets.len()).filter(|t| of(*t)) {
        for f in each(t) {
            out.entry(f).or_default().0.push(t as u32);
        }
    }
    for t in (0..mesh.tets.len()).filter(|t| !of(*t)) {
        for f in each(t) {
            if let Some(own) = out.get_mut(&f) {
                own.1.push(mesh.region[t]);
            }
        }
    }
    out
}

/// The faces of `model` that carry currents, and what is known of each region
/// that goes by its skin.
pub(super) fn carrying(
    model: &AlternatingModel,
) -> Result<(Vec<Carrying>, Vec<BySkin>), ElectroError> {
    let (mut out, mut known) = (Vec::new(), Vec::new());
    let mesh = model.mesh;
    let ends: BTreeSet<[u32; 3]> = model.ends.iter().map(|f| rising(*f)).collect();
    for r in &model.by_skin {
        let Law::Straight(permeability) = model.materials[*r as usize].law else {
            return Err(ElectroError::BadValue(
                "a B-H curve in metal that goes by its skin".into(),
            ));
        };
        let conductivity = model.conductivity[*r as usize];
        let depth = skin_depth(model.frequency, permeability, conductivity);
        let mut area = 0.0;
        for (nodes, (inner, others)) in sides(model, &|t| mesh.region[t] == *r) {
            // Between two of its own, or on the outside of the room.
            let ([tet], [other]) = (inner.as_slice(), others.as_slice()) else {
                continue;
            };
            let flat = flat(model, nodes)?;
            area += flat.area;
            if ends.contains(&nodes) {
                continue;
            }
            if model.conductivity[*other as usize] > 0.0 {
                return no_way(
                    "metal that goes by its skin touches other metal: currents would cross there. \
                     Make them one body, or mesh the inside",
                );
            }
            out.push(Carrying {
                nodes,
                tet: *tet,
                strength: conductivity * depth,
                behind: Behind::Skin,
                flat,
            });
        }
        let own = (0..mesh.tets.len()).filter(|t| mesh.region[*t] == *r);
        let volume: f64 = own.map(|t| mesh.volume(t)).sum();
        known.push(BySkin {
            region: *r,
            depth,
            thickness: if area > 0.0 { 2.0 * volume / area } else { 0.0 },
        });
    }
    let mut coated = BTreeSet::new();
    for c in &model.coats {
        let at = sides(model, &|t| mesh.region[t] == c.region);
        for f in &c.faces {
            let nodes = rising(*f);
            let Some((inner, others)) = at.get(&nodes) else {
                return Err(ElectroError::BadMesh("a coat lies on no face".into()));
            };
            let metal = |r: &u32| model.conductivity[*r as usize] > 0.0;
            if metal(&c.region) || others.iter().any(metal) {
                return no_way("a thin coat of metal lies on solid metal, which it is part of");
            }
            if !coated.insert(nodes) {
                return no_way("two thin coats of metal lie on one face");
            }
            out.push(Carrying {
                nodes,
                tet: inner[0],
                strength: c.sheet,
                behind: Behind::Coat,
                flat: flat(model, nodes)?,
            });
        }
    }
    Ok((out, known))
}

/// `∫ strength v · v` over the faces of a sort, with the places of the other
/// matrices.
pub(super) fn matrix(
    faces: &[Carrying],
    behind: Behind,
    equations: &Equations,
    mut out: Csr,
) -> Result<Csr, ElectroError> {
    let order = equations.space.order;
    let count = order.on_face();
    for f in faces.iter().filter(|f| f.behind == behind) {
        let own = numbers(equations, f)?;
        let mut m = [[0.0; MOST_ON_FACE]; MOST_ON_FACE];
        for (l, w) in &TRIANGLE {
            let value = triangle_functions(order, f.nodes, &f.flat, l).value;
            for i in 0..count {
                for j in 0..count {
                    m[i][j] += w * f.flat.area * f.strength * dot(value[i], value[j]);
                }
            }
        }
        for i in 0..count {
            let Some(row) = equations.numbers.place[own[i]] else {
                continue;
            };
            for j in 0..count {
                let Some(column) = equations.numbers.place[own[j]] else {
                    continue;
                };
                if let Some(at) = out.position(row as usize, column as usize) {
                    out.vals[at] += m[i][j];
                }
            }
        }
    }
    Ok(out)
}

fn numbers(equations: &Equations, f: &Carrying) -> Result<[usize; MOST_ON_FACE], ElectroError> {
    let own = equations.space.of_face(f.nodes);
    own.ok_or_else(|| ElectroError::BadMesh("a face is not one of the mesh".into()))
}

/// The product of `strength e` on the faces of a skin with every function;
/// `field`: `e` by element.
pub(super) fn product(
    faces: &[Carrying],
    field: &dyn Fn(u32) -> Option<V3>,
    equations: &Equations,
) -> Result<Vec<f64>, ElectroError> {
    let order = equations.space.order;
    let mut out = vec![0.0; equations.space.size()];
    for f in faces.iter().filter(|f| f.behind == Behind::Skin) {
        let Some(e) = field(f.tet) else { continue };
        let own = numbers(equations, f)?;
        for (l, w) in &TRIANGLE {
            let value = triangle_functions(order, f.nodes, &f.flat, l).value;
            for (i, v) in own.iter().zip(&value).take(order.on_face()) {
                out[*i] += w * f.flat.area * f.strength * dot(*v, e);
            }
        }
    }
    Ok(out)
}

/// The part of `v` along a face.
pub(super) fn along(f: &Carrying, v: V3) -> V3 {
    let mut out = v;
    add(&mut out, -dot(v, f.flat.normal), f.flat.normal);
    out
}

/// W, the mean over time, that the current of a face makes behind it.
pub(super) fn heat(
    f: &Carrying,
    equations: &Equations,
    swing: &Swing,
    turning: f64,
) -> Result<f64, ElectroError> {
    let order = equations.space.order;
    let own = numbers(equations, f)?;
    let mut square = 0.0;
    for (l, w) in &TRIANGLE {
        let value = triangle_functions(order, f.nodes, &f.flat, l).value;
        for part in [0, 1] {
            let mut a = along(f, swing.level[f.tet as usize][part].map(|v| -v));
            for (i, v) in own.iter().zip(&value).take(order.on_face()) {
                add(&mut a, swing.potential[part][*i], *v);
            }
            square += w * dot(a, a);
        }
    }
    Ok(f.flat.area * f.strength * f.behind.factor().re * turning * turning * square)
}
