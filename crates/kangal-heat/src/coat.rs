// SPDX-License-Identifier: AGPL-3.0-or-later
//! Thin layers on faces without elements through them: paint, scale, a lining,
//! plates with insulation between. The inside has the temperature of the body,
//! the outside one of its own at every node; between them it follows the
//! resistance of the layers, so an even wall is exact. Each layer also conducts
//! along itself. Design: `docs/design/heat.md`, "Thin layers".

use crate::element::{Element, FACE_NODES};
use crate::model::{Face, HeatModel};
use crate::pattern::Clusters;
use crate::surface::{surface, SurfaceFace};
use crate::vec3::{add, dot, norm, V3};
use std::collections::BTreeMap;

/// One layer; the first of a list lies on the body.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layer {
    /// mm.
    pub thickness: f64,
    /// Through it and along it, mW/(mm·K).
    pub through: f64,
    pub along: f64,
    /// mJ/(mm³·K); 0: it stores nothing.
    pub capacity: f64,
}

/// Layers on faces.
#[derive(Clone, Debug, PartialEq)]
pub struct Coat {
    pub name: String,
    pub faces: Vec<Face>,
    pub layers: Vec<Layer>,
    /// The numbers of the conditions on these faces that act on the outside of
    /// the layers; the others act on the body below them.
    pub conditions: Vec<usize>,
}

/// What layers do in the plane, shared out between inside and outside: the
/// products of the two parts of the temperature, summed over the thickness.
fn shares(layers: &[Layer], of: impl Fn(&Layer) -> f64) -> [f64; 3] {
    let whole = resistance(layers);
    let (mut before, mut sums) = (0.0, [0.0; 3]);
    for l in layers {
        let p = before / whole;
        before += l.thickness / l.through;
        let q = before / whole;
        let own = of(l) * l.thickness;
        sums[0] += own;
        sums[1] += 0.5 * own * (p + q);
        sums[2] += own * (p * p + p * q + q * q) / 3.0;
    }
    let [a, b, c] = sums;
    [a - 2.0 * b + c, b - c, c]
}

/// mm²·K/mW.
pub(crate) fn resistance(layers: &[Layer]) -> f64 {
    layers.iter().map(|l| l.thickness / l.through).sum()
}

/// A coat on the mesh.
pub(crate) struct CoatPart {
    /// The freedom outside each node of the faces.
    outside: BTreeMap<u32, u32>,
    pieces: Vec<(usize, Vec<f64>)>,
    /// mJ/K that a freedom stores.
    pub stores: Vec<(u32, f64)>,
}

impl CoatPart {
    /// Its freedoms are numbered from `next` on.
    pub fn new(
        model: &HeatModel,
        offsets: &[usize],
        coat: &Coat,
        next: &mut usize,
        clusters: &mut Clusters,
    ) -> CoatPart {
        let faces = surface(&model.bodies, offsets, &coat.faces, None);
        let mut outside = BTreeMap::new();
        for n in faces.iter().flat_map(|f| f.nodes()) {
            outside.entry(*n).or_insert_with(|| {
                *next += 1;
                (*next - 1) as u32
            });
        }
        let across = 1.0 / resistance(&coat.layers);
        let along = shares(&coat.layers, |l| l.along);
        let [inner, both, far] = shares(&coat.layers, |l| l.capacity);
        let mut out = CoatPart {
            outside,
            pieces: Vec::with_capacity(faces.len()),
            stores: Vec::new(),
        };
        for f in &faces {
            let (body, element, side) = f.of;
            let own = Element::of(&model.bodies[body].mesh, element);
            let local = own.face_nodes(side);
            let n = local.len();
            let mut matrix = vec![0.0; 4 * n * n];
            let mut areas = [0.0; FACE_NODES];
            for (at, area) in own.face_points(side) {
                let l = own.on_face(side, at);
                let square = own.area(side, at);
                let size = norm(square);
                // An element without volume is refused where it conducts.
                let Some(p) = own.at(&l) else { continue };
                let slope = |i: usize| -> V3 {
                    let mut g = p.gradient[local[i]];
                    let off = dot(g, square) / (size * size);
                    add(&mut g, -off, square);
                    g
                };
                let slopes: Vec<V3> = (0..n).map(slope).collect();
                for i in 0..n {
                    areas[i] += area * p.n[local[i]];
                    for j in 0..n {
                        let flat = area * dot(slopes[i], slopes[j]);
                        let jump = area * across * p.n[local[i]] * p.n[local[j]];
                        let mut put = |a: usize, b: usize, v: f64| {
                            matrix[(a * n + i) * 2 * n + b * n + j] += v;
                        };
                        put(0, 0, along[0] * flat + jump);
                        put(0, 1, along[1] * flat - jump);
                        put(1, 0, along[1] * flat - jump);
                        put(1, 1, along[2] * flat + jump);
                    }
                }
            }
            let outer: Vec<u32> = f.nodes().iter().map(|n| out.outside[n]).collect();
            for (i, area) in areas.iter().enumerate().take(n) {
                out.stores.push((f.nodes()[i], area * (inner + both)));
                out.stores.push((outer[i], area * (both + far)));
            }
            let cluster = clusters.add(f.nodes().iter().copied().chain(outer));
            out.pieces.push((cluster, matrix));
        }
        out
    }

    /// Moves what acts on `face` from the body to the outside of the layers.
    pub fn move_out(&self, face: &mut SurfaceFace) {
        face.renumber(|n| self.outside.get(&n).copied().unwrap_or(n));
    }

    pub fn assemble(&self, clusters: &Clusters, values: &mut [f64]) {
        for (cluster, matrix) in &self.pieces {
            clusters.put(*cluster, matrix, values);
        }
    }

    /// The freedoms outside with the node of the body below each.
    pub fn pairs(&self) -> impl Iterator<Item = (u32, u32)> + '_ {
        self.outside
            .iter()
            .map(|(inside, outside)| (*outside, *inside))
    }

    /// The lowest and the highest temperature outside.
    pub fn range(&self, t: &[f64]) -> [f64; 2] {
        let all = self.outside.values().map(|o| t[*o as usize]);
        all.fold([f64::MAX, f64::MIN], |r, t| [r[0].min(t), r[1].max(t)])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 1 mm of steel below 10 mm of foam (methods, wave 2, answer C).
    #[test]
    fn the_shares_of_two_layers() {
        let layer = |thickness, k| Layer {
            thickness,
            through: k,
            along: k,
            capacity: 0.0,
        };
        let both = [layer(1.0, 50.0), layer(10.0, 0.04)];
        assert!((resistance(&both) - 250.02).abs() < 1e-9);
        let [a, b, c] = shares(&both, |l| l.along);
        assert!((a - 50.12931).abs() < 1e-5, "{a}");
        assert!((b - 0.06867).abs() < 1e-5, "{b}");
        assert!((c - 0.13334).abs() < 1e-5, "{c}");
        // One layer: a third, a sixth.
        let [a, b, c] = shares(&[layer(2.0, 30.0)], |l| l.along);
        assert!((a - 20.0).abs() < 1e-12 && (b - 10.0).abs() < 1e-12 && (c - 20.0).abs() < 1e-12);
    }
}
