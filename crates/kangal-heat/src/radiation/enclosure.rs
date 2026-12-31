// SPDX-License-Identifier: AGPL-3.0-or-later
//! An enclosure in the equations. What a face sends out follows its own
//! temperature and stands in the sparse matrix; what arrives follows the
//! temperatures of all patches and is a full coupling beside it.

use super::exchange::Exchange;
use super::facets::{group, skins};
use super::mirrors::images;
use super::model::Enclosure;
use super::rays::Obstacles;
use super::view::{make_whole, Scene};
use crate::curve::Moment;
use crate::element::FACE_NODES;
use crate::error::HeatError;
use crate::model::{Face, HeatModel};
use crate::pattern::Clusters;
use crate::result::EnclosureFlow;
use crate::surface::{surface, FacePoint, SurfaceFace};
use crate::vec3::{norm, sub};
use crate::STEFAN_BOLTZMANN;
use std::rc::Rc;

const PATCHES: usize = 1000;
/// A closed space may lose this part of its views by the numbers alone.
const LEAK: f64 = 0.1;
/// Emissivities nearer than this use the exchange that is there.
const SAME: f64 = 1e-9;

pub(crate) struct EnclosurePart {
    pub faces: Vec<SurfaceFace>,
    /// Of each face.
    radiator: Vec<usize>,
    patch: Vec<usize>,
    areas: Rc<Vec<f64>>,
    own: Rc<Vec<f64>>,
    /// The exchange area of each patch with the surroundings.
    outside: Vec<f64>,
    /// The mean part of the views the numbers missed.
    pub missed: f64,
}

/// The coupling at the last temperatures.
pub(crate) struct Coupling {
    exchange: Exchange,
    /// How the heat sent out by each patch follows the temperatures: the
    /// patch, the freedom, mW/K.
    slopes: Vec<(u32, u32, f64)>,
    /// How the heat that arrives is shared out, mW for each mW.
    shares: Vec<(u32, u32, f64)>,
}

/// The heat (mW/mm²) a black surface sends out at `t`, and its slope. Rising
/// also below zero, where no solution ends but one may pass.
fn sent(t: f64) -> (f64, f64) {
    let cube = STEFAN_BOLTZMANN * t.abs().powi(3);
    (cube * t, 4.0 * cube)
}

impl EnclosurePart {
    pub fn new(
        model: &HeatModel,
        offsets: &[usize],
        enclosure: &Enclosure,
        clusters: &mut Clusters,
        stopped: &dyn Fn() -> bool,
    ) -> Result<EnclosurePart, HeatError> {
        let all: Vec<Face> = (enclosure.faces.iter().flat_map(|r| &r.faces).cloned()).collect();
        let radiator_of: Vec<usize> = (enclosure.faces.iter().enumerate())
            .flat_map(|(k, r)| r.faces.iter().map(move |_| k))
            .collect();
        let mut faces = surface(&model.bodies, offsets, &all, None);
        for f in &mut faces {
            f.cluster = clusters.add(f.nodes().iter().copied());
        }
        let radiator: Vec<usize> = faces.iter().map(|f| radiator_of[f.face]).collect();
        let most = enclosure.patches.unwrap_or(PATCHES).max(1);
        // By face, not only by radiator: two faces rarely share a patch well.
        let listed: Vec<usize> = faces.iter().map(|f| f.face).collect();
        let (patch, patches) = group(model, &faces, &listed, most);

        let things = skins(model);
        let corners = || things.iter().flatten();
        let (mut low, mut high) = ([f64::MAX; 3], [f64::MIN; 3]);
        for p in corners() {
            for k in 0..3 {
                low[k] = low[k].min(p[k]);
                high[k] = high[k].max(p[k]);
            }
        }
        let size = norm(sub(high, low));
        for m in &enclosure.mirrors {
            let behind = |p: &[f64; 3]| {
                let d = sub(*p, m.point);
                d.iter().zip(m.normal).map(|(a, b)| a * b).sum::<f64>() < -1e-6 * size
            };
            if corners().any(behind) {
                return Err(HeatError::BehindMirror(enclosure.name.clone()));
            }
        }
        let middle = [0, 1, 2].map(|k| 0.5 * (low[k] + high[k]));
        let images = images(&enclosure.mirrors, middle, size);
        let scene = Scene::new(&patches, &enclosure.mirrors, images, Obstacles::new(things));
        let mut areas = scene.areas(stopped).ok_or(HeatError::Stopped)?;
        // The flat triangles are a little smaller than the curved faces.
        let n = patches.len();
        let own: Vec<f64> = patches.iter().map(|p| p.area).collect();
        let grown: Vec<f64> = (patches.iter())
            .map(|p| (p.area / p.flat_area()).sqrt())
            .collect();
        for i in 0..n {
            for j in 0..n {
                areas[i * n + j] *= grown[i] * grown[j];
            }
        }
        let closed = enclosure.surroundings.is_none();
        let (missed, outside) = make_whole(&mut areas, &own, closed);
        if closed && missed.mean > LEAK {
            return Err(HeatError::NotClosed {
                enclosure: enclosure.name.clone(),
                part: missed.mean,
            });
        }
        Ok(EnclosurePart {
            faces,
            radiator,
            patch,
            areas: Rc::new(areas),
            own: Rc::new(own),
            outside,
            missed: missed.mean,
        })
    }

    /// Pairs of faces whose patches see each other, enough to join all that
    /// do.
    pub fn meetings(&self) -> Vec<(usize, usize)> {
        let n = self.own.len();
        let mut first = vec![usize::MAX; n];
        let mut out = Vec::new();
        for (i, p) in self.patch.iter().enumerate() {
            if first[*p] == usize::MAX {
                first[*p] = i;
            }
            out.push((first[*p], i));
        }
        for i in 0..n {
            for j in i + 1..n {
                if self.areas[i * n + j] > 0.0 {
                    out.push((first[i], first[j]));
                }
            }
        }
        out
    }

    /// Does this face see the surroundings?
    pub fn sees_outside(&self, face: usize) -> bool {
        let p = self.patch[face];
        self.outside[p] > 1e-9 * self.own[p]
    }

    fn each_point<'a>(
        &'a self,
        t: &'a [f64],
    ) -> impl Iterator<Item = (usize, &'a SurfaceFace, &'a FacePoint, f64)> + 'a {
        self.faces.iter().enumerate().flat_map(move |(k, f)| {
            let warm = f.pick(t);
            f.points.iter().map(move |p| (k, f, p, p.value(&warm)))
        })
    }

    /// The emissivities of the patches at `t`.
    fn emissivities(&self, of: &Enclosure, moment: Moment, t: &[f64]) -> Vec<f64> {
        let mut mean = vec![0.0; self.own.len()];
        for (k, _, p, warm) in self.each_point(t) {
            mean[self.patch[k]] += p.area * warm / self.own[self.patch[k]];
        }
        let mut out = vec![1.0; self.own.len()];
        for (k, p) in self.patch.iter().enumerate() {
            out[*p] = of.faces[self.radiator[k]].emissivity.at(moment, mean[*p]);
        }
        out
    }

    /// The heat (mW) that arrives at each patch, and what the patches send
    /// out as black bodies.
    fn heats(
        &self,
        of: &Enclosure,
        exchange: &Exchange,
        moment: Moment,
        t: &[f64],
    ) -> (Vec<f64>, Vec<f64>) {
        let mut black = vec![0.0; self.own.len()];
        for (k, _, p, warm) in self.each_point(t) {
            black[self.patch[k]] += p.area * sent(warm).0;
        }
        let grey = black.iter().zip(&exchange.emissivity).map(|(b, e)| b * e);
        let grey: Vec<f64> = grey.collect();
        let around = of
            .surroundings
            .as_ref()
            .map_or(0.0, |a| sent(a.at(moment)).0);
        let outside: Vec<f64> = self.outside.iter().map(|a| a * around).collect();
        (exchange.arriving(&grey, &outside), black)
    }

    /// Adds the enclosure to the equations at the temperatures `t` and gives
    /// its coupling; `before` is that of the last round.
    #[allow(clippy::too_many_arguments)]
    pub fn act(
        &self,
        of: &Enclosure,
        clusters: &Clusters,
        moment: Moment,
        t: &[f64],
        before: Option<Coupling>,
        stopped: &dyn Fn() -> bool,
        matrix: &mut [f64],
        load: &mut [f64],
    ) -> Result<Coupling, HeatError> {
        let now = self.emissivities(of, moment, t);
        let same = |c: &Coupling| {
            let pairs = c.exchange.emissivity.iter().zip(&now);
            pairs.into_iter().all(|(a, b)| (a - b).abs() < SAME)
        };
        let exchange = match before {
            Some(c) if same(&c) => c.exchange,
            _ => Exchange::new(&self.areas, &self.own, now, stopped)?,
        };
        let (arriving, _) = self.heats(of, &exchange, moment, t);
        let mut slopes = Vec::new();
        let mut shares = Vec::new();
        for (k, f) in self.faces.iter().enumerate() {
            let p = self.patch[k];
            let e = exchange.emissivity[p];
            let warm = f.pick(t);
            let n = f.nodes().len();
            let mut local = [0.0; FACE_NODES * FACE_NODES];
            let (mut slope, mut share) = ([0.0; FACE_NODES], [0.0; FACE_NODES]);
            for q in &f.points {
                let here = q.value(&warm);
                let (black, rise) = sent(here);
                for (i, node) in f.nodes().iter().enumerate() {
                    let own = q.area * q.n[i];
                    load[*node as usize] += own * e * (rise * here - black);
                    slope[i] += own * e * rise;
                    share[i] += own * e / self.own[p];
                    for j in 0..n {
                        local[i * n + j] += own * e * rise * q.n[j];
                    }
                }
            }
            clusters.put(f.cluster, &local[..n * n], matrix);
            for (i, node) in f.nodes().iter().enumerate() {
                load[*node as usize] += share[i] * arriving[p];
                slopes.push((p as u32, *node, slope[i]));
                shares.push((p as u32, *node, share[i]));
            }
        }
        Ok(Coupling {
            exchange,
            slopes,
            shares,
        })
    }

    /// What passes at the temperatures `t`.
    pub fn flow(
        &self,
        of: &Enclosure,
        coupling: &Coupling,
        moment: Moment,
        t: &[f64],
    ) -> EnclosureFlow {
        let (arriving, black) = self.heats(of, &coupling.exchange, moment, t);
        let mut owner = vec![0; self.own.len()];
        for (k, p) in self.patch.iter().enumerate() {
            owner[*p] = self.radiator[k];
        }
        let around = of
            .surroundings
            .as_ref()
            .map_or(0.0, |a| sent(a.at(moment)).0);
        let mut out = EnclosureFlow {
            faces: vec![0.0; of.faces.len()],
            surroundings: 0.0,
        };
        for p in 0..self.own.len() {
            let e = coupling.exchange.emissivity[p];
            out.faces[owner[p]] += e * (arriving[p] - black[p]);
            // Against what the patch sends out and throws back.
            let leaves = (e * black[p] + (1.0 - e) * arriving[p]) / self.own[p];
            out.surroundings += self.outside[p] * (around - leaves);
        }
        out
    }
}

impl Coupling {
    /// Takes from `out` what the changes `t` of the temperatures bring.
    pub fn take(&self, t: &[f64], out: &mut [f64]) {
        let mut sent = vec![0.0; self.exchange.emissivity.len()];
        for (p, i, v) in &self.slopes {
            sent[*p as usize] += v * t[*i as usize];
        }
        let arriving = self.exchange.arriving(&sent, &vec![0.0; sent.len()]);
        for (p, i, v) in &self.shares {
            out[*i as usize] -= v * arriving[*p as usize];
        }
    }
}
