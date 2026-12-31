// SPDX-License-Identifier: AGPL-3.0-or-later
//! The equations of a slice at given temperatures: what heat is missing at each
//! node, and how that follows the temperatures.

use super::points::{edges, inner, Cut, Edge, Inner};
use super::SliceModel;
use crate::curve::Moment;
use crate::{Amount, FaceAction, HeatError, Note, Strength, STEFAN_BOLTZMANN};
use kangal_linsolve::Coo;
use std::collections::BTreeMap;

pub(super) struct System<'a> {
    pub model: &'a SliceModel<'a>,
    inner: Vec<Inner>,
    /// The points of each condition; empty where it gives a temperature.
    lines: Vec<Vec<Edge>>,
    /// The area of each condition, mm².
    areas: Vec<f64>,
    /// The volume of each body, mm³.
    pub volumes: Vec<f64>,
    /// The condition that gives a node its temperature.
    pub holds: Vec<Option<u32>>,
    /// The unknown of each node that is free.
    pub row: Vec<Option<u32>>,
    pub free: usize,
    /// The volume of each node in each body, for the heat stored.
    pub lumps: Vec<(u32, u32, f64)>,
    pub notes: Vec<Note>,
}

/// The equations at some temperatures.
pub(super) struct Assembled {
    /// Of the free nodes: the heat that leaves for a kelvin. The same places
    /// are filled every time.
    pub matrix: Coo,
    /// mW that come to each node and do not go on.
    pub net: Vec<f64>,
    /// mW through each condition that gives no temperature, and of each source.
    pub conditions: Vec<f64>,
    pub sources: Vec<f64>,
    /// What rounding alone can leave in a sum, mW.
    pub rounding: f64,
}

impl<'a> System<'a> {
    pub fn new(model: &'a SliceModel<'a>, cut: Cut) -> Result<System<'a>, HeatError> {
        let mesh = model.mesh;
        let inner = inner(mesh, &model.extent, cut)
            .map_err(|fault| HeatError::BadValue(format!("the slice: {fault}; so it")))?;
        let mut volumes = vec![0.0; model.bodies.len()];
        let mut lumps: BTreeMap<(u32, u32), f64> = BTreeMap::new();
        for p in &inner {
            volumes[p.body as usize] += p.volume;
            for (node, n) in p.nodes.iter().zip(p.n).take(p.count) {
                *lumps.entry((*node, p.body)).or_default() += n * p.volume;
            }
        }
        let mut holds = vec![None; mesh.nodes.len()];
        let mut notes = Vec::new();
        let (mut lines, mut areas) = (Vec::new(), Vec::new());
        for (i, c) in model.conditions.iter().enumerate() {
            let points = |l: &String| edges(mesh, &model.extent, cut, l);
            let mut own: Vec<Edge> = c.lines.iter().flat_map(points).collect();
            areas.push(own.iter().map(|p| p.area).sum());
            if let FaceAction::Temperature(t) = &c.action {
                let nodes = c.lines.iter().filter_map(|l| mesh.line_nodes(l));
                for node in nodes.flatten() {
                    let before = holds[node as usize].replace(i as u32);
                    let Some(other) = before.filter(|o| *o != i as u32) else {
                        continue;
                    };
                    let other = &model.conditions[other as usize];
                    let note = Note::TwoTemperatures {
                        first: other.name.clone(),
                        second: c.name.clone(),
                    };
                    let same = matches!(&other.action, FaceAction::Temperature(o) if o == t);
                    if !same && !notes.contains(&note) {
                        notes.push(note);
                    }
                }
                own.clear();
            }
            lines.push(own);
        }
        let mut free = 0u32;
        let row = (holds.iter())
            .map(|h| {
                h.is_none().then(|| {
                    free += 1;
                    free - 1
                })
            })
            .collect();
        Ok(System {
            model,
            inner,
            lines,
            areas,
            volumes,
            holds,
            row,
            free: free as usize,
            lumps: lumps.into_iter().map(|((n, b), v)| (n, b, v)).collect(),
            notes,
        })
    }

    /// The temperature a node is given.
    pub fn held(&self, node: usize, moment: Moment) -> Option<f64> {
        let c = self.holds[node]?;
        match &self.model.conditions[c as usize].action {
            FaceAction::Temperature(t) => Some(t.at(moment)),
            _ => None,
        }
    }

    /// Do the equations stay the same whatever the temperatures are?
    pub fn is_linear(&self) -> bool {
        let bodies = self.model.bodies.iter().all(|b| {
            let capacity = b.material.capacity.as_ref();
            b.material.conductivity.is_constant() && capacity.is_none_or(|c| c.is_constant())
        });
        bodies
            && self.model.conditions.iter().all(|c| match &c.action {
                FaceAction::Radiation { .. } => false,
                FaceAction::Convection { film, .. } => !film.follows_temperature(),
                _ => true,
            })
    }

    /// Refuses pieces whose temperature nothing sets.
    pub fn need_level(&self, moment: Moment, guess: f64) -> Result<(), HeatError> {
        let (piece, count) = self.model.mesh.pieces();
        let mut firm = vec![false; count];
        for (n, _) in self.holds.iter().enumerate().filter(|h| h.1.is_some()) {
            firm[piece[n] as usize] = true;
        }
        for (c, points) in self.model.conditions.iter().zip(&self.lines) {
            let passes = match &c.action {
                FaceAction::Convection { film: by, .. }
                | FaceAction::Radiation { emissivity: by, .. } => by.at(moment, guess) > 0.0,
                _ => false,
            };
            for p in points.iter().filter(|p| passes && p.area > 0.0) {
                firm[piece[p.nodes[0] as usize] as usize] = true;
            }
        }
        let mut loose = vec![false; self.model.bodies.len()];
        for (t, own) in self.model.mesh.triangles.iter().enumerate() {
            if !firm[piece[own[0] as usize] as usize] {
                loose[self.model.mesh.bodies[t] as usize] = true;
            }
        }
        let names = self.model.bodies.iter().zip(loose).filter(|b| b.1);
        let names: Vec<String> = names.map(|(b, _)| b.name.clone()).collect();
        match names.is_empty() {
            true => Ok(()),
            false => Err(HeatError::NoLevel(names)),
        }
    }

    /// The equations with the bodies at `t`.
    pub fn assemble(&self, moment: Moment, t: &[f64]) -> Result<Assembled, HeatError> {
        let mut out = Assembled {
            matrix: Coo::new(self.free, self.free),
            net: vec![0.0; t.len()],
            conditions: vec![0.0; self.lines.len()],
            sources: vec![0.0; self.model.sources.len()],
            rounding: 0.0,
        };
        self.conduct(t, &mut out);
        self.sources(moment, &mut out);
        for i in 0..self.lines.len() {
            self.line(i, moment, t, &mut out)?;
        }
        Ok(out)
    }

    fn conduct(&self, t: &[f64], out: &mut Assembled) {
        for p in &self.inner {
            let own = || p.nodes.iter().map(|n| t[*n as usize]).take(p.count);
            let here: f64 = own().zip(p.n).map(|(t, n)| t * n).sum();
            let law = &self.model.bodies[p.body as usize].material.conductivity;
            let k = law.tensor(here, [p.place[0], p.place[1], 0.0]);
            let slope =
                [0, 1].map(|i| -> f64 { own().zip(&p.gradient).map(|(t, g)| t * g[i]).sum() });
            let flow = [0, 1].map(|i| p.volume * (k[i][0] * slope[0] + k[i][1] * slope[1]));
            let steep = |g: &[f64; 2]| g[0].abs() + g[1].abs();
            let size: f64 = own()
                .zip(&p.gradient)
                .map(|(t, g)| t.abs() * steep(g))
                .sum();
            for a in 0..p.count {
                let g = p.gradient[a];
                out.net[p.nodes[a] as usize] -= g[0] * flow[0] + g[1] * flow[1];
                out.rounding += f64::EPSILON * p.volume * (k[0][0] + k[1][1]) * steep(&g) * size;
                let Some(r) = self.row[p.nodes[a] as usize] else {
                    continue;
                };
                for b in 0..p.count {
                    if let Some(c) = self.row[p.nodes[b] as usize] {
                        let h = p.gradient[b];
                        let one = |i: usize| g[i] * (k[i][0] * h[0] + k[i][1] * h[1]);
                        let sum = p.volume * (one(0) + one(1));
                        out.matrix.push(r as usize, c as usize, sum);
                    }
                }
            }
        }
    }

    fn sources(&self, moment: Moment, out: &mut Assembled) {
        for (s, made) in self.model.sources.iter().zip(&mut out.sources) {
            let per_volume = match &s.strength {
                Strength::PerVolume(q) => q.at(moment),
                Strength::Total(q) => {
                    q.at(moment) / s.bodies.iter().map(|b| self.volumes[*b]).sum::<f64>()
                }
                // Refused before.
                Strength::ByTemperature(_) => continue,
                Strength::AtNodes(all) => {
                    for (net, q) in out.net.iter_mut().zip(all.iter().flatten()) {
                        *net += q;
                        *made += q;
                    }
                    continue;
                }
            };
            for (node, body, volume) in &self.lumps {
                if s.bodies.contains(&(*body as usize)) {
                    out.net[*node as usize] += per_volume * volume;
                    *made += per_volume * volume;
                }
            }
        }
    }

    fn line(
        &self,
        i: usize,
        moment: Moment,
        t: &[f64],
        out: &mut Assembled,
    ) -> Result<(), HeatError> {
        let c = &self.model.conditions[i];
        let even = |q: &Amount| match self.areas[i] > 0.0 {
            true => Ok(q.at(moment) / self.areas[i]),
            false => Err(HeatError::BadValue(format!(
                "{}: a line on the axis, which has no area,",
                c.name
            ))),
        };
        let flow = match &c.action {
            FaceAction::Flow(q) => even(q)?,
            _ => 0.0,
        };
        for p in &self.lines[i] {
            let own = p.nodes.iter().zip(p.n).take(p.count);
            let here: f64 = own.map(|(n, w)| w * t[*n as usize]).sum();
            // mW/mm² that come in, and how much less for a kelvin more.
            let (heat, less) = match &c.action {
                FaceAction::Flow(_) => (flow, 0.0),
                FaceAction::Flux(q) => (q.at(moment), 0.0),
                FaceAction::Convection { film, around } => {
                    let film = film.at(moment, here);
                    (film * (around.at(moment) - here), film)
                }
                FaceAction::Radiation { emissivity, around } => {
                    let part = STEFAN_BOLTZMANN * emissivity.at(moment, here);
                    let far = around.at(moment).powi(4);
                    (part * (far - here.powi(4)), 4.0 * part * here.powi(3))
                }
                // Refused before.
                _ => (0.0, 0.0),
            };
            out.conditions[i] += heat * p.area;
            for a in 0..p.count {
                out.net[p.nodes[a] as usize] += p.n[a] * heat * p.area;
                let Some(r) = self.row[p.nodes[a] as usize] else {
                    continue;
                };
                for b in 0..p.count {
                    if let Some(c) = self.row[p.nodes[b] as usize] {
                        let sum = less * p.area * p.n[a] * p.n[b];
                        out.matrix.push(r as usize, c as usize, sum);
                    }
                }
            }
        }
        Ok(())
    }

    /// The heat (mJ) that brings each node from `from` to `to`.
    pub fn warmed(&self, from: &[f64], to: &[f64]) -> Vec<f64> {
        let mut out = vec![0.0; from.len()];
        for (node, body, volume) in &self.lumps {
            let n = *node as usize;
            let capacity = &self.model.bodies[*body as usize].material.capacity;
            let heat = capacity
                .as_ref()
                .map_or(0.0, |c| c.integral(from[n], to[n]));
            out[n] += volume * heat;
        }
        out
    }

    /// mJ/K of each node on its way from `from` to `to`: the mean, and where it
    /// has not moved what it is there.
    pub fn capacity(&self, from: &[f64], to: &[f64]) -> Vec<f64> {
        let mut out = vec![0.0; from.len()];
        for (node, body, volume) in &self.lumps {
            let n = *node as usize;
            let Some(c) = &self.model.bodies[*body as usize].material.capacity else {
                continue;
            };
            let way = to[n] - from[n];
            out[n] += volume
                * match way.abs() > 1e-9 * to[n].abs() {
                    true => c.integral(from[n], to[n]) / way,
                    false => c.at(to[n]),
                };
        }
        out
    }

    /// The lowest and the highest temperature of each body.
    pub fn ranges(&self, t: &[f64]) -> Vec<[f64; 2]> {
        let mut out = vec![[f64::MAX, f64::MIN]; self.model.bodies.len()];
        for (node, body, _) in &self.lumps {
            let (own, t) = (&mut out[*body as usize], t[*node as usize]);
            *own = [own[0].min(t), own[1].max(t)];
        }
        out
    }

    /// Notes on the bodies that left the range of their material.
    pub fn outside(&self, reached: &[[f64; 2]]) -> Vec<Note> {
        let bodies = self.model.bodies.iter().zip(reached);
        bodies
            .filter_map(|(b, r)| crate::settle::outside(&b.name, &b.material, *r))
            .collect()
    }

    /// The temperatures that are given at `moment`.
    pub fn given(&self, moment: Moment) -> Vec<f64> {
        let conditions = self.model.conditions.iter();
        conditions
            .filter_map(|c| match &c.action {
                FaceAction::Temperature(t) => Some(t.at(moment)),
                FaceAction::Convection { around, .. } | FaceAction::Radiation { around, .. } => {
                    Some(around.at(moment))
                }
                _ => None,
            })
            .collect()
    }
}
