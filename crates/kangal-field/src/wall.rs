// SPDX-License-Identifier: AGPL-3.0-or-later
//! Values on the skin of solids, as one engine hands them to another: a flow
//! gives pressure, friction and heat exchange to the statics and the heat of
//! a part, the heat gives the temperature of the wall back
//! (docs/design/flow-core.md, Hand-over).
//!
//! Units: mm, MPa, mW, K. Temperatures are absolute.

use crate::box_tree::BoxTree;
use crate::shape::Aabb;
use crate::{cross, dot, sub};

/// A small flat piece of the skin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WallPiece {
    /// Number of the body in its structure.
    pub body: u32,
    /// Number of the face of that body.
    pub face: u32,
    pub centre: [f64; 3],
    /// Out of the solid, as long as the area.
    pub area: [f64; 3],
}

/// What is known on the pieces. A list that is not known is empty; the others
/// have one value for each piece.
///
/// Where a film is known, `flux = film * (around - temperature)`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WallState {
    pub pieces: Vec<WallPiece>,
    /// Against the solid, MPa.
    pub pressure: Vec<f64>,
    /// Pull along the wall, MPa.
    pub shear: Vec<[f64; 3]>,
    /// Of the wall, K.
    pub temperature: Vec<f64>,
    /// Heat into the solid, mW/mm².
    pub flux: Vec<f64>,
    /// Exchange with the fluid beside the wall, mW/(mm² K). Positive also
    /// where no heat passed in the state it was computed in.
    pub film: Vec<f64>,
    /// The temperature the film is counted from, K.
    pub around: Vec<f64>,
}

/// The values of a [`WallState`] at one point. Zero where nothing is known.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WallPoint {
    pub pressure: f64,
    pub shear: [f64; 3],
    pub temperature: f64,
    pub flux: f64,
    pub film: f64,
    pub around: f64,
}

/// A triangle of another mesh of the same skin, corners anticlockwise seen from
/// outside the solid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WallTriangle {
    pub body: u32,
    pub face: u32,
    pub corners: [[f64; 3]; 3],
}

/// Forces for the triangles of another mesh.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WallLoad {
    /// Pressure and friction on each triangle: force over area, MPa.
    pub traction: Vec<[f64; 3]>,
    /// What they add up to, N, and what the pieces add up to. The two skins
    /// are not the same, so neither are the sums.
    pub handed: [f64; 3],
    pub wanted: [f64; 3],
}

impl WallState {
    /// Every list is empty or complete, and every number is one.
    pub fn is_sound(&self) -> bool {
        let n = self.pieces.len();
        let fits = |v: &[f64]| (v.is_empty() || v.len() == n) && v.iter().all(|x| x.is_finite());
        let finite = |v: &[f64; 3]| v.iter().all(|x| x.is_finite());
        let lists = [
            &self.pressure,
            &self.temperature,
            &self.flux,
            &self.film,
            &self.around,
        ];
        (self.shear.is_empty() || self.shear.len() == n)
            && self.shear.iter().all(finite)
            && self
                .pieces
                .iter()
                .all(|p| finite(&p.centre) && finite(&p.area))
            && lists.iter().all(|v| fits(v))
    }

    /// Force of pressure and friction on the whole skin, N.
    pub fn force(&self) -> [f64; 3] {
        let mut out = [0.0; 3];
        for (i, p) in self.pieces.iter().enumerate() {
            let size = dot(p.area, p.area).sqrt();
            for (k, o) in out.iter_mut().enumerate() {
                *o -= p.area[k] * self.pressure.get(i).unwrap_or(&0.0);
                *o += size * self.shear.get(i).map_or(0.0, |s| s[k]);
            }
        }
        out
    }

    /// Heat into the solid through the whole skin, mW.
    pub fn heat(&self) -> f64 {
        (self.pieces.iter().zip(&self.flux))
            .map(|(p, q)| dot(p.area, p.area).sqrt() * q)
            .sum()
    }
}

/// Finds the values near points of the skin; keeps its own copy of them.
pub struct WallMap {
    state: WallState,
    /// In the order of body and face.
    faces: Vec<FacePieces>,
}

struct FacePieces {
    key: (u32, u32),
    /// Their numbers in the state.
    own: Vec<u32>,
    tree: BoxTree,
}

/// A mean is taken over this many pieces.
const FEW: usize = 6;

impl WallMap {
    pub fn new(state: &WallState) -> WallMap {
        let key = |i: &u32| {
            let p = &state.pieces[*i as usize];
            (p.body, p.face)
        };
        let mut order: Vec<u32> = (0..state.pieces.len() as u32).collect();
        order.sort_by_key(key);
        let faces = (order.chunk_by(|a, b| key(a) == key(b)))
            .map(|own| {
                let boxes = (own.iter())
                    .map(|i| {
                        let mut b = Aabb::EMPTY;
                        b.add(state.pieces[*i as usize].centre);
                        b
                    })
                    .collect();
                FacePieces {
                    key: key(&own[0]),
                    own: own.to_vec(),
                    tree: BoxTree::new(boxes),
                }
            })
            .collect();
        WallMap {
            state: state.clone(),
            faces,
        }
    }

    /// The mean of the pieces of a face nearest to `p`, the nearer the more.
    /// `None`: the state has no piece of this face.
    pub fn at(&self, body: u32, face: u32, p: [f64; 3]) -> Option<WallPoint> {
        let found = (self.faces).binary_search_by_key(&(body, face), |f| f.key);
        let near = self.near(&self.faces[found.ok()?], p);
        let mean = |of: &dyn Fn(usize) -> f64| near.iter().map(|(i, w)| w * of(*i)).sum::<f64>();
        let list = |v: &[f64]| mean(&|i| v.get(i).copied().unwrap_or(0.0));
        let s = &self.state;
        let film = list(&s.film);
        // The heat is what counts: a weak film has little say in the mean.
        let around = if film > 0.0 && !s.around.is_empty() {
            mean(&|i| s.film[i] * s.around[i]) / film
        } else {
            list(&s.around)
        };
        Some(WallPoint {
            pressure: list(&s.pressure),
            shear: [0, 1, 2].map(|k| mean(&|i| s.shear.get(i).map_or(0.0, |t| t[k]))),
            temperature: list(&s.temperature),
            flux: list(&s.flux),
            film,
            around,
        })
    }

    /// The nearest pieces with their weights, which add up to one.
    fn near(&self, f: &FacePieces, p: [f64; 3]) -> Vec<(usize, f64)> {
        let mut few: Vec<(f64, u32)> = Vec::with_capacity(FEW + 1);
        // The farthest of the few so far is what a further piece has to beat.
        f.tree.nearest(p, |k| {
            let i = f.own[k as usize];
            let d = sub(self.state.pieces[i as usize].centre, p);
            let d = dot(d, d);
            let at = few.partition_point(|o| (o.0, o.1) < (d, i));
            few.insert(at, (d, i));
            few.truncate(FEW);
            few.get(FEW - 1).map_or(f64::INFINITY, |n| n.0.sqrt())
        });
        // On a centre its own value alone counts.
        let least = 1e-12 * few.last().map_or(0.0, |n| n.0) + f64::MIN_POSITIVE;
        let sum: f64 = few.iter().map(|n| 1.0 / (n.0 + least)).sum();
        (few.iter())
            .map(|n| (n.1 as usize, 1.0 / (n.0 + least) / sum))
            .collect()
    }

    /// The load on triangles of the skin. A triangle of a face without pieces
    /// gets none.
    pub fn load(&self, triangles: &[WallTriangle]) -> WallLoad {
        let mut out = WallLoad {
            wanted: self.state.force(),
            ..WallLoad::default()
        };
        for t in triangles {
            let [a, b, c] = t.corners;
            let area = cross(sub(b, a), sub(c, a)).map(|v| 0.5 * v);
            let size = dot(area, area).sqrt();
            let middle = [0, 1, 2].map(|k| (a[k] + b[k] + c[k]) / 3.0);
            let v = self.at(t.body, t.face, middle).unwrap_or_default();
            let mut traction = [0.0; 3];
            if size > 0.0 {
                let n = area.map(|v| v / size);
                let across = dot(v.shear, n);
                traction = [0, 1, 2].map(|k| v.shear[k] - n[k] * (across + v.pressure));
            }
            (0..3).for_each(|k| out.handed[k] += traction[k] * size);
            out.traction.push(traction);
        }
        out
    }
}
