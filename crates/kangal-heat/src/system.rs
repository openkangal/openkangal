// SPDX-License-Identifier: AGPL-3.0-or-later
//! A model made ready: its freedoms numbered (the nodes of the bodies, then
//! the two ends of every rod), the places of all that couples them in one
//! matrix, and the parts that never change added up.
//! Design: `docs/design/heat.md`.

use crate::coat::CoatPart;
use crate::contact::ContactPart;
use crate::curve::Moment;
use crate::element::{Element, FACE_NODES, MOST_NODES};
use crate::error::HeatError;
use crate::films::Films;
use crate::model::{FaceAction, Friction, HeatModel, Rubbing, Strength};
use crate::pattern::{Clusters, Pattern};
use crate::radiation::{Coupling, EnclosurePart};
use crate::result::Note;
use crate::stream::StreamPart;
use crate::surface::{surface, SurfaceFace};
use crate::switch::Switches;
use crate::vec3::{dot, times};
use kangal_field::node_volumes;
use std::collections::BTreeMap;

/// A rod on the meshes.
pub(crate) struct RodPart {
    pub ends: [Vec<SurfaceFace>; 2],
    /// The freedoms of its ends.
    pub freedoms: [u32; 2],
    link: usize,
    /// mW/K along it.
    pub conductance: f64,
}

pub(crate) struct System<'a> {
    pub model: &'a HeatModel<'a>,
    /// The first freedom of each body, then of the rods and the outsides of
    /// thin layers, then the end.
    pub offsets: Vec<usize>,
    pub clusters: Clusters,
    pub pattern: Pattern,
    /// The cluster of the first element of each body.
    first_element: Vec<usize>,
    /// The faces of each condition, and their area together.
    pub surfaces: Vec<(Vec<SurfaceFace>, f64)>,
    /// Of the conditions whose film differs from place to place.
    pub films: Vec<Option<Films>>,
    /// Of the conditions that are a stream.
    pub streams: Vec<Option<StreamPart>>,
    pub coats: Vec<CoatPart>,
    pub switches: Switches,
    pub contacts: Vec<ContactPart>,
    pub rods: Vec<RodPart>,
    pub enclosures: Vec<EnclosurePart>,
    /// The integral of the shape function of each freedom.
    pub shares: Vec<f64>,
    /// The volume of the bodies.
    pub volumes: Vec<f64>,
    /// The volume whose heat each freedom stores (over time, where all
    /// elements are linear).
    pub lumps: Vec<f64>,
    /// What thin layers store at each freedom, mJ/K.
    pub extra: Vec<f64>,
    /// The condition that holds a freedom at a temperature.
    pub holds: Vec<Option<u32>>,
    /// Where the temperature is given by place, what is given for each freedom,
    /// K; else 0.
    pub grounds: Vec<f64>,
    /// The part of the matrix that never changes.
    constant: Vec<f64>,
    pub notes: Vec<Note>,
}

/// The matrix and the heat that goes in at given temperatures `t`: with
/// them, `matrix · t - load` is what is out of balance at each freedom.
pub(crate) struct Assembled {
    pub matrix: Vec<f64>,
    pub load: Vec<f64>,
    /// What the enclosures add to the matrix.
    pub couplings: Vec<Coupling>,
}

impl<'a> System<'a> {
    /// `model` has been looked at by [`crate::check`].
    pub fn new(
        model: &'a HeatModel<'a>,
        stopped: &dyn Fn() -> bool,
    ) -> Result<System<'a>, HeatError> {
        let mut offsets = vec![0];
        for b in &model.bodies {
            offsets.push(offsets[offsets.len() - 1] + b.mesh.nodes.len());
        }
        let nodes = offsets[model.bodies.len()];
        let mut size = nodes + 2 * model.rods.len();
        let mut clusters = Clusters::default();
        let mut first_element = Vec::new();
        for (b, body) in model.bodies.iter().enumerate() {
            first_element.push(clusters.len());
            for (_, _, conn) in body.mesh.elements() {
                clusters.add(conn.iter().map(|n| n + offsets[b] as u32));
            }
        }
        let mut coats = Vec::new();
        for c in &model.coats {
            let part = CoatPart::new(model, &offsets, c, &mut size, &mut clusters);
            coats.push(part);
        }
        offsets.push(size);
        let (mut surfaces, mut films, mut streams) = (Vec::new(), Vec::new(), Vec::new());
        for (i, c) in model.conditions.iter().enumerate() {
            let mut faces = surface(&model.bodies, &offsets, &c.faces, None);
            for (part, of) in coats.iter().zip(&model.coats) {
                if of.conditions.contains(&i) {
                    faces.iter_mut().for_each(|f| part.move_out(f));
                }
            }
            if c.action.has_film() {
                for f in &mut faces {
                    f.cluster = clusters.add(f.nodes().iter().copied());
                }
            }
            films.push(Films::read(model, c, &faces)?);
            streams.push(match &c.action {
                FaceAction::Stream(s) => Some(StreamPart::new(s, &faces)),
                _ => None,
            });
            let area = faces.iter().map(SurfaceFace::area).sum();
            surfaces.push((faces, area));
        }
        let mut notes = Vec::new();
        let mut contacts = Vec::new();
        for c in &model.contacts {
            contacts.push(ContactPart::new(
                model,
                &offsets,
                c,
                &mut clusters,
                &mut notes,
            )?);
        }
        let mut rods = Vec::new();
        for (k, r) in model.rods.iter().enumerate() {
            let freedoms = [nodes + 2 * k, nodes + 2 * k + 1].map(|f| f as u32);
            let mut ends = [0, 1].map(|i| {
                let end = &r.ends[i];
                surface(&model.bodies, &offsets, &end.faces, end.zone)
            });
            for (faces, freedom) in ends.iter_mut().zip(freedoms) {
                if faces.is_empty() {
                    return Err(HeatError::EmptyZone(r.name.clone()));
                }
                for f in faces {
                    f.cluster = clusters.add(f.nodes().iter().copied().chain([freedom]));
                }
            }
            rods.push(RodPart {
                link: clusters.add(freedoms),
                ends,
                freedoms,
                conductance: r.conductivity * r.section / r.length,
            });
        }
        let mut enclosures = Vec::new();
        for e in &model.enclosures {
            let part = EnclosurePart::new(model, &offsets, e, &mut clusters, stopped)?;
            enclosures.push(part);
        }
        let switches = Switches::new(model, &offsets)?;
        let pattern = Pattern::of(size, &mut clusters);
        let mut out = System {
            model,
            offsets,
            first_element,
            surfaces,
            films,
            streams,
            coats,
            switches,
            contacts,
            rods,
            enclosures,
            shares: Vec::with_capacity(size),
            volumes: Vec::new(),
            lumps: Vec::new(),
            extra: vec![0.0; size],
            holds: vec![None; size],
            grounds: vec![0.0; size],
            constant: vec![0.0; pattern.columns.len()],
            clusters,
            pattern,
            notes,
        };
        out.measure();
        out.hold();
        out.warm_the_ground()?;
        out.add_constant()?;
        Ok(out)
    }

    pub fn size(&self) -> usize {
        self.pattern.size()
    }

    /// Volumes and shares of the freedoms.
    fn measure(&mut self) {
        for body in &self.model.bodies {
            let shares = node_volumes(&body.mesh);
            let volumes = kangal_field::element_volumes(&body.mesh);
            self.volumes.push(volumes.iter().sum());
            self.shares.extend(&shares);
            if !body.mesh.blocks.iter().all(|b| b.ty.is_tet()) {
                // Of linear elements none is below 0.
                self.lumps.extend(shares);
                continue;
            }
            let mut lumps = vec![0.0; body.mesh.nodes.len()];
            for (e, volume) in volumes.iter().enumerate() {
                let nodes = body.mesh.element(e);
                for n in nodes {
                    lumps[*n as usize] += volume / nodes.len() as f64;
                }
            }
            self.lumps.extend(lumps);
        }
        self.shares.resize(self.size(), 0.0);
        for r in &self.model.rods {
            self.lumps.extend([0.5 * r.section * r.length; 2]);
        }
        self.lumps.resize(self.size(), 0.0);
        for (i, heat) in self.coats.iter().flat_map(|c| &c.stores) {
            self.extra[*i as usize] += heat;
        }
    }

    /// Which condition holds which freedom; the last one counts.
    fn hold(&mut self) {
        let mut twice: BTreeMap<(u32, u32), ()> = BTreeMap::new();
        for (c, (faces, _)) in self.surfaces.iter().enumerate() {
            if !self.model.conditions[c].action.holds() {
                continue;
            }
            for n in faces.iter().flat_map(|f| f.nodes()) {
                let before = self.holds[*n as usize].replace(c as u32);
                if let Some(b) = before.filter(|b| *b != c as u32) {
                    twice.insert((b, c as u32), ());
                }
            }
        }
        for (a, b) in twice.into_keys() {
            let [a, b] = [a, b].map(|k| &self.model.conditions[k as usize]);
            if a.action != b.action {
                self.notes.push(Note::TwoTemperatures {
                    first: a.name.clone(),
                    second: b.name.clone(),
                });
            }
        }
    }

    /// Reads the temperatures that are given by place at the nodes they hold.
    fn warm_the_ground(&mut self) -> Result<(), HeatError> {
        // The outside of layers lies where the body below them does.
        let outside = self.coats.iter().flat_map(|c| c.pairs());
        let below: BTreeMap<usize, usize> =
            (outside.map(|(outside, node)| (outside as usize, node as usize))).collect();
        for (i, held) in self.holds.iter().enumerate() {
            let Some(c) = held.map(|c| &self.model.conditions[c as usize]) else {
                continue;
            };
            let FaceAction::TemperatureBy(field, more) = &c.action else {
                continue;
            };
            let node = below.get(&i).copied().unwrap_or(i);
            let body = self.offsets.partition_point(|o| *o <= node) - 1;
            let place = self.model.bodies[body].mesh.nodes[node - self.offsets[body]];
            let kelvin = field.at(&c.name, place)?;
            if !more.all(|more| kelvin + more >= 0.0) {
                let at = place.map(|x| format!("{x:.3}")).join(", ");
                return Err(HeatError::BadValue(format!(
                    "{}: its temperature at ({at}), below absolute zero,",
                    c.name
                )));
            }
            self.grounds[i] = kelvin;
        }
        Ok(())
    }

    /// The lowest and the highest of the temperatures condition `c` gives by
    /// place, without what is added to them; `None` where it holds nothing.
    pub fn ground_range(&self, c: usize) -> Option<[f64; 2]> {
        let own = self.holds.iter().zip(&self.grounds);
        let own = own.filter(|(held, _)| **held == Some(c as u32));
        own.fold(None, |r: Option<[f64; 2]>, (_, t)| {
            let [low, high] = r.unwrap_or([*t; 2]);
            Some([low.min(*t), high.max(*t)])
        })
    }

    fn add_constant(&mut self) -> Result<(), HeatError> {
        let mut values = std::mem::take(&mut self.constant);
        // Every element is looked at here once, so later none can fail.
        for (b, body) in self.model.bodies.iter().enumerate() {
            let rule = |own: &Element| own.product_rule().iter().chain(own.conduction_rule());
            for e in 0..body.mesh.element_count() {
                let own = Element::of(&body.mesh, e);
                if rule(&own).any(|(l, _)| own.at(l).is_none()) {
                    return Err(HeatError::BadElement {
                        body: body.name.clone(),
                        element: e,
                    });
                }
            }
            if body.material.conductivity.is_constant() {
                self.conduct(b, &[], &mut values);
            }
        }
        for c in &self.coats {
            c.assemble(&self.clusters, &mut values);
        }
        for c in self.contacts.iter().filter(|c| !c.varies) {
            // Any temperature serves: it does not follow it.
            let t = vec![0.0; self.size()];
            c.assemble(self.model, &self.clusters, &t, &mut values);
        }
        for (rod, model) in self.rods.iter().zip(&self.model.rods) {
            for (faces, end) in rod.ends.iter().zip(&model.ends) {
                for f in faces {
                    let mut local = [0.0; (FACE_NODES + 1) * (FACE_NODES + 1)];
                    let n = f.nodes().len();
                    for p in &f.points {
                        let mut jump = [0.0; FACE_NODES + 1];
                        jump[..n].copy_from_slice(&p.n[..n]);
                        jump[n] = -1.0;
                        for i in 0..=n {
                            for j in 0..=n {
                                local[i * (n + 1) + j] +=
                                    p.area * end.conductance * jump[i] * jump[j];
                            }
                        }
                    }
                    self.clusters
                        .put(f.cluster, &local[..(n + 1) * (n + 1)], &mut values);
                }
            }
        }
        for rod in &self.rods {
            let g = rod.conductance;
            self.clusters.put(rod.link, &[g, -g, -g, g], &mut values);
        }
        self.constant = values;
        Ok(())
    }

    /// Adds what body `b` conducts at the temperatures `t` (not read when
    /// its conductivity is constant).
    fn conduct(&self, b: usize, t: &[f64], values: &mut [f64]) {
        let body = &self.model.bodies[b];
        let law = &body.material.conductivity;
        let constant = (law.is_constant() && law.is_straight()).then(|| law.tensor(0.0, [0.0; 3]));
        for e in 0..body.mesh.element_count() {
            let cluster = self.first_element[b] + e;
            let own = Element::of(&body.mesh, e);
            let n = own.count();
            let mut local = [0.0; MOST_NODES * MOST_NODES];
            for (l, w) in law.rule_of(&own) {
                let Some(p) = own.at(l) else { continue };
                let k = constant.unwrap_or_else(|| {
                    let nodes = self.clusters.of(cluster).iter();
                    let warm = match law.is_constant() {
                        true => 0.0,
                        false => nodes.zip(p.n).map(|(i, n)| t[*i as usize] * n).sum(),
                    };
                    law.tensor(warm, own.place(l))
                });
                let dv = w * p.volume;
                for i in 0..n {
                    let flux = times(&k, p.gradient[i]);
                    for j in 0..=i {
                        local[i * n + j] += dv * dot(flux, p.gradient[j]);
                    }
                }
            }
            for i in 0..n {
                for j in 0..i {
                    local[j * n + i] = local[i * n + j];
                }
            }
            self.clusters.put(cluster, &local[..n * n], values);
        }
    }

    /// Does the matrix or the heat follow the temperature?
    pub fn is_linear(&self) -> bool {
        let bodies = &self.model.bodies;
        self.enclosures.is_empty()
            && bodies.iter().all(|b| {
                let capacity = b.material.capacity.as_ref();
                b.material.conductivity.is_constant() && capacity.is_none_or(|c| c.is_constant())
            })
            && self.contacts.iter().all(|c| !c.varies)
            && self.model.conditions.iter().all(|c| match &c.action {
                FaceAction::Convection { film, .. } => !film.follows_temperature(),
                FaceAction::Radiation { .. }
                | FaceAction::NaturalConvection { .. }
                | FaceAction::Stream(_) => false,
                _ => true,
            })
            && !self.follows_warmth()
    }

    /// Does a source follow its own temperature?
    pub fn follows_warmth(&self) -> bool {
        let sources = &self.model.sources;
        let follows = |s: &crate::HeatSource| matches!(s.strength, Strength::ByTemperature(_));
        sources.iter().any(follows)
    }

    pub fn assemble(
        &self,
        moment: Moment,
        t: &[f64],
        laws: Option<&[f64]>,
        stopped: &dyn Fn() -> bool,
        out: &mut Assembled,
    ) -> Result<(), HeatError> {
        let laws = laws.unwrap_or(t);
        out.matrix.clone_from(&self.constant);
        out.load.clear();
        out.load.resize(self.size(), 0.0);
        for (b, body) in self.model.bodies.iter().enumerate() {
            if !body.material.conductivity.is_constant() {
                self.conduct(b, laws, &mut out.matrix);
            }
        }
        for c in self.contacts.iter().filter(|c| c.varies) {
            c.assemble(self.model, &self.clusters, laws, &mut out.matrix);
        }
        for s in 0..self.model.sources.len() {
            self.warm(s, moment, t, out);
        }
        for f in &self.model.frictions {
            let c = &self.contacts[f.contact];
            c.rub(
                self.model,
                &self.clusters,
                t,
                self.rubbed(f, moment),
                &mut out.load,
            );
        }
        for c in 0..self.surfaces.len() {
            self.act(c, moment, t, out);
        }
        let mut before = std::mem::take(&mut out.couplings).into_iter();
        for (part, of) in self.enclosures.iter().zip(&self.model.enclosures) {
            out.couplings.push(part.act(
                of,
                &self.clusters,
                moment,
                t,
                before.next(),
                stopped,
                &mut out.matrix,
                &mut out.load,
            )?);
        }
        Ok(())
    }

    /// The worst view of the enclosures.
    pub fn view_error(&self) -> Option<f64> {
        self.enclosures
            .iter()
            .map(|e| e.missed)
            .reduce(kangal_field::larger)
    }

    /// The heat of a friction, mW/mm².
    pub fn rubbed(&self, f: &Friction, moment: Moment) -> f64 {
        match &f.heat {
            Rubbing::PerArea(q) => q.at(moment),
            Rubbing::Total(q) => q.at(moment) / self.contacts[f.contact].area,
        }
    }

    /// Adds what source `s` makes at the nodes, mW.
    fn warm(&self, s: usize, moment: Moment, t: &[f64], out: &mut Assembled) {
        let source = &self.model.sources[s];
        let part = self.switches.of_source(s);
        if let Strength::ByTemperature(curve) = &source.strength {
            return self.warm_by_itself(s, curve, part, t, out);
        }
        let load = &mut out.load;
        if let Strength::AtNodes(all) = &source.strength {
            for (b, own) in source.bodies.iter().zip(all) {
                let nodes = &mut load[self.offsets[*b]..];
                nodes.iter_mut().zip(own).for_each(|(n, q)| *n += part * q);
            }
            return;
        }
        let volume = self.source_volume(s);
        let density = self.made_by(s, moment, t) / volume;
        for &b in &source.bodies {
            for i in self.offsets[b]..self.offsets[b + 1] {
                load[i] += density * self.shares[i];
            }
        }
    }

    /// Heat that each place makes by its own temperature. Where it falls with
    /// that, its slope goes into the matrix, which stays positive; where it
    /// rises the rounds climb from the cold side.
    fn warm_by_itself(
        &self,
        s: usize,
        curve: &crate::Curve,
        part: f64,
        t: &[f64],
        out: &mut Assembled,
    ) {
        let each = part / self.source_volume(s);
        self.each_source_point(s, t, |cluster, n, warm, volume| {
            let count = self.clusters.of(cluster).len();
            let falls = (each * volume * curve.slope(warm)).min(0.0);
            let made = each * volume * curve.at(warm) - falls * warm;
            let mut local = [0.0; MOST_NODES * MOST_NODES];
            for (i, node) in self.clusters.of(cluster).iter().enumerate() {
                out.load[*node as usize] += n[i] * made;
                for j in 0..count {
                    local[i * count + j] = -falls * n[i] * n[j];
                }
            }
            if falls < 0.0 {
                (self.clusters).put(cluster, &local[..count * count], &mut out.matrix);
            }
        });
    }

    /// Calls `visit` at every point of the elements of source `s` with the
    /// cluster, the shares of its nodes, the temperature and the volume there.
    fn each_source_point(
        &self,
        s: usize,
        t: &[f64],
        mut visit: impl FnMut(usize, &[f64; MOST_NODES], f64, f64),
    ) {
        for &b in &self.model.sources[s].bodies {
            let mesh = &self.model.bodies[b].mesh;
            for e in 0..mesh.element_count() {
                let cluster = self.first_element[b] + e;
                let own = Element::of(mesh, e);
                for (l, w) in own.product_rule() {
                    let Some(p) = own.at(l) else { continue };
                    let nodes = self.clusters.of(cluster).iter();
                    let warm = nodes.zip(p.n).map(|(i, n)| t[*i as usize] * n).sum();
                    visit(cluster, &p.n, warm, w * p.volume);
                }
            }
        }
    }

    fn source_volume(&self, s: usize) -> f64 {
        let bodies = self.model.sources[s].bodies.iter();
        bodies.map(|b| self.volumes[*b]).sum()
    }

    /// The heat source `s` makes, mW.
    pub fn made_by(&self, s: usize, moment: Moment, t: &[f64]) -> f64 {
        let whole = match &self.model.sources[s].strength {
            Strength::PerVolume(q) => q.at(moment) * self.source_volume(s),
            Strength::Total(q) => q.at(moment),
            Strength::AtNodes(all) => all.iter().flatten().sum(),
            Strength::ByTemperature(curve) => {
                let mut sum = 0.0;
                self.each_source_point(s, t, |_, _, warm, volume| sum += volume * curve.at(warm));
                sum / self.source_volume(s)
            }
        };
        self.switches.of_source(s) * whole
    }
}
