// SPDX-License-Identifier: AGPL-3.0-or-later
//! Heat through a contact. The two temperatures `u` stand on meshes that do
//! not match, so they are joined by the flux between them, `q = ([u] - τ s) /
//! (ε + τ)`: `[u]` is the jump, `s` the flux the elements show, `ε` the
//! resistance of the contact (zero when perfect) and `τ` a small resistance
//! of the elements that keeps the matrix positive (Nitsche's method, in the
//! form for a finite resistance by Juntunen and Stenberg).
//! Design: `docs/design/heat.md`, "Contacts".

use crate::element::{Element, MOST_NODES};
use crate::error::HeatError;
use crate::meeting::{meet, piece_size, Meeting, MeetingPoint, Piece};
use crate::model::{Face, HeatBody, HeatContact, HeatModel, Pass};
use crate::pattern::Clusters;
use crate::result::{ContactFlow, Note};
use crate::vec3::{dot, times, V3};
use crate::STEFAN_BOLTZMANN;
use std::collections::BTreeMap;

/// How far apart faces may lie, against the size of their elements.
const USUAL_REACH: f64 = 0.25;
/// Below one half the matrix is positive; this leaves a factor of two.
const STEADYING: f64 = 0.25;
/// A gap thinner than this (mm) is none.
const NO_GAP: f64 = 1e-9;
/// A contact covered less than this is noted.
const COVERED: f64 = 0.9;

/// Freedoms of a pair of elements.
const PAIR: usize = 2 * MOST_NODES;

struct Joined {
    meeting: Meeting,
    cluster: usize,
    /// Of each element, what times a flux gives its own resistance: the
    /// conductivity across the contact divided by this.
    slimness: [f64; 2],
}

/// A contact on the meshes.
pub(crate) struct ContactPart {
    pairs: Vec<Joined>,
    pass: Pass,
    /// Does it change with the temperature?
    pub varies: bool,
    /// Where the two sides lie on each other, mm².
    pub area: f64,
    /// Between the middles of two rough faces pressed on each other, mm.
    apart: f64,
}

/// The contact at one of its points.
struct AtPoint {
    /// The jump of the temperature and the flux the elements show along the
    /// normal, as sums over the nodes of both.
    jump: [f64; PAIR],
    shown: [f64; PAIR],
    /// ε and τ, mm²·K/mW.
    resistance: f64,
    steadying: f64,
    /// How many of the nodes belong to the first side.
    first: usize,
    /// How much more the second side counts in what is shown, -1 to 1.
    uneven: f64,
}

impl AtPoint {
    /// The part of node `i` in what its own side gets here.
    fn share(&self, i: usize) -> f64 {
        if i < self.first {
            self.jump[i]
        } else {
            -self.jump[i]
        }
    }

    /// The flux from the first side to the second.
    fn flux(&self, jump: f64, shown: f64) -> f64 {
        (jump - self.steadying * shown) / (self.resistance + self.steadying)
    }
}

impl ContactPart {
    pub fn new(
        model: &HeatModel,
        offsets: &[usize],
        contact: &HeatContact,
        clusters: &mut Clusters,
        notes: &mut Vec<Note>,
    ) -> Result<ContactPart, HeatError> {
        let bodies = &model.bodies;
        let sides = [&contact.first, &contact.second].map(|f| pieces(bodies, f));
        let sizes = [0, 1].map(|i| piece_size(&sides[i]));
        let reach = contact
            .reach
            .unwrap_or(USUAL_REACH * sizes[0].max(sizes[1]));
        let meetings = meet(&sides[0], &sides[1], reach);
        if meetings.is_empty() {
            return Err(HeatError::Apart(contact.name.clone()));
        }
        refuse_no_gap(contact, &meetings)?;
        let common = area(&meetings);
        let whole = |i: usize| sides[i].iter().map(|p| p.area).sum::<f64>();
        let part = common / whole(0).min(whole(1));
        if part < COVERED {
            notes.push(Note::PartlyCovered {
                contact: contact.name.clone(),
                part,
            });
        }
        let mut areas: BTreeMap<(usize, usize), f64> = BTreeMap::new();
        for p in sides.iter().flatten() {
            *areas.entry(p.element).or_default() += p.area;
        }
        let mut pairs = Vec::with_capacity(meetings.len());
        for meeting in meetings {
            let slimness = meeting.elements.map(|e| slimness(bodies, e, areas[&e]));
            let nodes = meeting.elements.iter().flat_map(|&(b, e)| {
                let conn = bodies[b].mesh.element(e);
                conn.iter().map(move |n| n + offsets[b] as u32)
            });
            pairs.push(Joined {
                cluster: clusters.add(nodes),
                meeting,
                slimness,
            });
        }
        let filled = match &contact.pass {
            Pass::Gap { filling, .. } => !filling.is_constant(),
            Pass::Radiating { .. } => true,
            Pass::Pressed(p) => p.between.is_some(),
            Pass::Perfect | Pass::Conductance(_) => false,
        };
        let follows = |f: &Face| !bodies[f.body].material.conductivity.is_constant();
        let mut faces = contact.first.iter().chain(&contact.second);
        Ok(ContactPart {
            pairs,
            pass: contact.pass.clone(),
            apart: match &contact.pass {
                Pass::Pressed(p) => p.apart(),
                _ => 0.0,
            },
            area: common,
            varies: filled || faces.any(follows),
        })
    }

    /// Adds its matrix at the temperatures `t`.
    pub fn assemble(&self, model: &HeatModel, clusters: &Clusters, t: &[f64], values: &mut [f64]) {
        let mut local = Vec::new();
        for pair in &self.pairs {
            let nodes = clusters.of(pair.cluster);
            let n = nodes.len();
            local.clear();
            local.resize(n * n, 0.0);
            self.each_point(model, pair, nodes, t, |p, at| {
                let across = at.resistance + at.steadying;
                for i in 0..n {
                    let left = p.area * (at.jump[i] - at.steadying * at.shown[i]) / across;
                    let own = p.area * at.steadying * at.shown[i];
                    for j in 0..n {
                        local[i * n + j] +=
                            left * (at.jump[j] - at.steadying * at.shown[j]) - own * at.shown[j];
                    }
                }
            });
            clusters.put(pair.cluster, &local, values);
        }
    }

    /// Adds the heat `made` (mW/mm²) between the faces to `load`. Half of it
    /// goes to each side, and the exchange between them does the rest. What
    /// the elements show differs from side to side then, so the terms with
    /// their flux get their part too.
    pub fn rub(
        &self,
        model: &HeatModel,
        clusters: &Clusters,
        t: &[f64],
        made: f64,
        load: &mut [f64],
    ) {
        for pair in &self.pairs {
            let nodes = clusters.of(pair.cluster);
            self.each_point(model, pair, nodes, t, |p, at| {
                let across = at.resistance + at.steadying;
                let off = 0.5 * made * at.uneven / across;
                for (i, n) in nodes.iter().enumerate() {
                    let half = 0.5 * made * at.share(i);
                    let shift =
                        at.steadying * at.jump[i] + at.resistance * at.steadying * at.shown[i];
                    load[*n as usize] += p.area * (half + off * shift);
                }
            });
        }
    }

    /// What passes at the temperatures `t`.
    /// The conductivities are those at `laws`.
    pub fn flow(
        &self,
        model: &HeatModel,
        clusters: &Clusters,
        t: &[f64],
        laws: &[f64],
    ) -> ContactFlow {
        let mut out = ContactFlow::default();
        for pair in &self.pairs {
            let nodes = clusters.of(pair.cluster);
            self.each_point(model, pair, nodes, laws, |p, at| {
                let sum = |by: &[f64; PAIR]| -> f64 {
                    nodes.iter().zip(by).map(|(n, w)| w * t[*n as usize]).sum()
                };
                let jump = sum(&at.jump);
                out.heat += p.area * at.flux(jump, sum(&at.shown));
                out.drop += p.area * jump;
                out.area += p.area;
            });
        }
        out.drop /= out.area;
        out
    }

    /// The power (what passes times the difference) at the nodes beside the
    /// contact, half of it on each side, as the equations count it.
    pub fn each_power(
        &self,
        model: &HeatModel,
        clusters: &Clusters,
        t: &[f64],
        laws: &[f64],
        mut add: impl FnMut(u32, f64),
    ) {
        for pair in &self.pairs {
            let nodes = clusters.of(pair.cluster);
            self.each_point(model, pair, nodes, laws, |p, at| {
                let sum = |by: &[f64; PAIR]| -> f64 {
                    nodes.iter().zip(by).map(|(n, w)| w * t[*n as usize]).sum()
                };
                let (jump, shown) = (sum(&at.jump), sum(&at.shown));
                let pushed = jump - at.steadying * shown;
                let power = pushed * at.flux(jump, shown) - at.steadying * shown * shown;
                for (i, n) in nodes.iter().enumerate() {
                    add(*n, 0.5 * p.area * power * at.share(i));
                }
            });
        }
    }

    fn each_point(
        &self,
        model: &HeatModel,
        pair: &Joined,
        nodes: &[u32],
        t: &[f64],
        mut visit: impl FnMut(&MeetingPoint, &AtPoint),
    ) {
        let shapes = pair
            .meeting
            .elements
            .map(|(b, e)| Element::of(&model.bodies[b].mesh, e));
        let first = shapes[0].count();
        for p in &pair.meeting.points {
            let mut at = AtPoint {
                jump: [0.0; PAIR],
                shown: [0.0; PAIR],
                resistance: 0.0,
                steadying: 0.0,
                uneven: 0.0,
                first,
            };
            let (mut own, mut faces, mut conducts) = ([0.0; 2], [0.0; 2], [0.0; 2]);
            let mut slopes = [[0.0; PAIR]; 2];
            for i in 0..2 {
                let Some(q) = shapes[i].at(&p.at[i]) else {
                    continue;
                };
                let sign = if i == 0 { 1.0 } else { -1.0 };
                let from = i * first;
                let here = &nodes[from..from + shapes[i].count()];
                let warm: f64 = here.iter().zip(q.n).map(|(k, n)| t[*k as usize] * n).sum();
                let body = &model.bodies[pair.meeting.elements[i].0];
                let k = body
                    .material
                    .conductivity
                    .tensor(warm, shapes[i].place(&p.at[i]));
                let across: V3 = times(&k, p.normal);
                conducts[i] = dot(across, p.normal);
                own[i] = 1.0 / (conducts[i] * pair.slimness[i]);
                faces[i] = warm;
                for a in 0..here.len() {
                    at.jump[from + a] = sign * q.n[a];
                    slopes[i][from + a] = dot(across, q.gradient[a]);
                }
            }
            // The side that conducts worse knows the flux better.
            let both = own[0] + own[1];
            for (a, shown) in at.shown.iter_mut().enumerate() {
                *shown = (own[0] * slopes[0][a] + own[1] * slopes[1][a]) / both;
            }
            at.uneven = (own[1] - own[0]) / both;
            at.steadying = STEADYING * both;
            at.resistance = self.resistance(p.gap, faces, conducts);
            visit(p, &at);
        }
    }

    /// mm²·K/mW where the faces are `gap` apart and `faces` warm, between
    /// bodies that conduct `conducts` across it.
    fn resistance(&self, gap: f64, faces: [f64; 2], conducts: [f64; 2]) -> f64 {
        let t = 0.5 * (faces[0] + faces[1]);
        match &self.pass {
            Pass::Perfect => 0.0,
            Pass::Conductance(h) => 1.0 / h,
            Pass::Pressed(p) => 1.0 / (p.tips(conducts) + p.between(self.apart, t)),
            Pass::Gap {
                filling,
                width,
                added,
            } => (width.unwrap_or(gap) + added) / filling.at(t),
            Pass::Radiating {
                emissivity,
                filling,
                width,
            } => {
                let of = |i: usize| 1.0 / emissivity[i].at(faces[i]);
                let [a, b] = faces;
                // Wide grey plates; the difference of the fourth powers is
                // this times that of the temperatures.
                let light =
                    STEFAN_BOLTZMANN * (a + b).abs() * (a * a + b * b) / (of(0) + of(1) - 1.0);
                let still = filling
                    .as_ref()
                    .map_or(0.0, |f| f.at(t) / width.unwrap_or(gap));
                1.0 / (light + still)
            }
        }
    }
}

fn pieces(bodies: &[HeatBody], faces: &[Face]) -> Vec<Piece> {
    let mut out = Vec::new();
    for f in faces {
        let mesh = &bodies[f.body].mesh;
        for &(e, face) in mesh.side_sets.get(&f.set).into_iter().flatten() {
            let e = e as usize;
            out.extend(Piece::of((f.body, e), &Element::of(mesh, e), face as usize));
        }
    }
    out
}

fn area(meetings: &[Meeting]) -> f64 {
    let points = meetings.iter().flat_map(|m| &m.points);
    points.map(|p| p.area).sum()
}

fn refuse_no_gap(contact: &HeatContact, meetings: &[Meeting]) -> Result<(), HeatError> {
    let (width, added) = match &contact.pass {
        Pass::Gap { width, added, .. } => (width, *added),
        Pass::Radiating {
            filling: Some(_),
            width,
            ..
        } => (width, 0.0),
        _ => return Ok(()),
    };
    let mut points = meetings.iter().flat_map(|m| &m.points);
    if points.any(|p| width.unwrap_or(p.gap) + added > NO_GAP) {
        return Ok(());
    }
    Err(HeatError::NoWidth(contact.name.clone()))
}

/// The most the flux on the faces (`area` in all) of an element can be
/// against that inside it.
fn slimness(bodies: &[HeatBody], (b, e): (usize, usize), area: f64) -> f64 {
    let own = Element::of(&bodies[b].mesh, e);
    own.steepness() * area / own.volume().unwrap_or(f64::MAX)
}
