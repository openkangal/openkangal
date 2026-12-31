// SPDX-License-Identifier: AGPL-3.0-or-later
//! Layers of thin elements along faces. The finished mesh steps back from
//! the faces to make room (this file); the room is filled with prisms, each
//! cut into three tets ([`crate::layers_fill`]).
//!
//! Every skin vertex of the faces has a **column** that leads into the
//! material: square to the layered faces, along the other faces and edges
//! of the part that start there. Where such a face leaves the layered one
//! without a corner (the end of a fillet), or turns away from the material,
//! there is no room beside it and the layers run out to nothing.
//!
//! A vertex moves along its column only as far as the elements behind it
//! keep a good shape; these are smoothed in between. Where the whole
//! thickness does not fit, the layers are thinner in proportion, and the
//! notes say so.
//!
//! Design: `docs/design/mesh-layers.md`.

use crate::mesher::{Mesher, On};
use crate::predicates::orient;
use crate::shape::level;
use crate::skin::ekey;
use crate::{HashMap, MeshError};
use glam::DVec3;
use kangal_geom::brep::{EdgeId, FaceId};

/// Layers of elements along faces, thin at the face.
#[derive(Clone, Debug, PartialEq)]
pub struct Layers {
    pub faces: Vec<FaceId>,
    /// The height of the elements on the face.
    pub first: f64,
    /// Every layer is this many times as high as the one before.
    pub growth: f64,
    pub count: usize,
}

impl Layers {
    /// The most layers on a face.
    pub const MOST: usize = 30;

    /// The height of all the layers together.
    pub fn thickness(&self) -> f64 {
        (0..self.count).map(|k| self.height(k)).sum()
    }

    fn height(&self, k: usize) -> f64 {
        self.first * self.growth.powi(k as i32)
    }

    /// Where the layers end, as parts of the thickness: from 0 to 1.
    pub(crate) fn levels(&self) -> Vec<f64> {
        let total = self.thickness();
        let mut at = 0.0;
        let mut out = vec![0.0];
        for k in 0..self.count {
            at += self.height(k);
            out.push(at / total);
        }
        out[self.count] = 1.0;
        out
    }

    pub(crate) fn check(&self, faces: usize) -> Result<(), MeshError> {
        let bad = |what: &str| Err(MeshError::BadInput(what.into()));
        if self.faces.iter().any(|f| *f >= faces) {
            return bad("the solid has no such face for thin layers");
        }
        if !(self.first > 0.0 && self.first.is_finite()) {
            return bad("the first height of thin layers must be positive");
        }
        if !(1.0..=5.0).contains(&self.growth) {
            return bad("thin layers grow by a factor of 1 to 5");
        }
        if !(1..=Self::MOST).contains(&self.count) {
            return bad("the number of thin layers must be 1 to 30");
        }
        Ok(())
    }
}

/// The way from a skin vertex into the material.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Column {
    /// Where the vertex was: on the layered face.
    pub start: DVec3,
    /// The whole way, for the whole thickness; zero where layers run out.
    pub way: DVec3,
    /// What the column runs on.
    pub on: On,
    /// On an edge of the part: its parameter at the start.
    pub from: f64,
    /// How much of the way was found free, 0 to 1.
    pub part: f64,
}

impl Column {
    /// Do the layers run out here?
    pub fn is_empty(&self) -> bool {
        self.part <= 0.0 || self.way == DVec3::ZERO
    }
}

/// The columns of one group of faces.
pub(crate) type Columns = HashMap<u32, Column>;

/// The longest a column may be against the thickness: at a sharper corner
/// the layers run out.
const LONGEST: f64 = 2.5;
/// Two faces that turn less than this (sine) from one to the other have no
/// corner between them.
const CORNER: f64 = 0.35;
/// Layers thinner than this part of what was asked for run out.
pub(crate) const LEAST: f64 = 0.25;
/// A column rises at least so steeply (sine) from the triangles at both of
/// its ends.
const UPRIGHT: f64 = 0.3;
/// The elements behind the layers keep at least this angle, degrees.
pub(crate) const KEEP: f64 = 14.0;
/// They are smoothed below this one.
pub(crate) const SMOOTH: f64 = 30.0;
const SWEEPS: usize = 12;

impl Mesher<'_> {
    /// Puts the layers asked for into the finished mesh.
    pub(crate) fn add_layers(&mut self) -> Result<(), MeshError> {
        for (i, layers) in self.opts.layers.iter().enumerate() {
            self.opts.check_stop()?;
            // Of a face named twice the later entry counts.
            let later = &self.opts.layers[i + 1..];
            let mut layers = layers.clone();
            (layers.faces).retain(|f| !later.iter().any(|l| l.faces.contains(f)));
            if layers.faces.is_empty() {
                continue;
            }
            let layers = &layers;
            let mut columns = self.step_back(layers);
            self.unfold(layers, &mut columns);
            let made = columns.values().filter(|c| !c.is_empty()).count();
            if self.dt.pts.len() + made * layers.count > self.opts.max_nodes {
                return Err(MeshError::TooManyNodes(self.opts.max_nodes));
            }
            self.say_what_fits(layers, &columns);
            self.fill_layers(layers, &columns)?;
        }
        Ok(())
    }

    fn say_what_fits(&mut self, layers: &Layers, columns: &Columns) {
        let on_face = |c: &&Column| c.way != DVec3::ZERO;
        let least = (columns.values().filter(on_face)).fold(1.0, |least: f64, c| least.min(c.part));
        if least < 0.99 {
            let thick = layers.thickness();
            self.notes.push(format!(
                "thin layers of {thick:.3} mm together do not fit everywhere: down to {:.0} % of \
                 it; larger elements or thinner layers leave more room",
                100.0 * least
            ));
        }
    }

    /// Moves the vertices of the faces along their columns as far as they
    /// can go.
    fn step_back(&mut self, layers: &Layers) -> Columns {
        let mut columns = self.columns(layers);
        let mut ids: Vec<u32> = columns.keys().copied().collect();
        ids.sort_unstable();
        ids.retain(|v| columns[v].way != DVec3::ZERO);
        let mut near: Vec<u32> = Vec::new();
        let roofs = self.triangles_around(layers);
        for sweep in 0..SWEEPS {
            let mut left = false;
            // At first in steps, so that all move together.
            let goal = ((sweep + 1) as f64 / 4.0).min(1.0);
            for &v in &ids {
                let c = columns[&v];
                let have = c.part;
                let steps = [goal, 0.5 * (goal + have), 0.8 * have + 0.2 * goal];
                let part = steps.into_iter().find(|to| {
                    *to > have + 1e-3
                        && self.stands(v, &c, *to, &roofs, &columns)
                        && self.advance(v, &c, *to, KEEP)
                });
                let part = part.unwrap_or(have);
                left |= part < 1.0;
                columns.insert(v, Column { part, ..c });
            }
            if !left {
                break;
            }
            if near.is_empty() {
                near = self.behind(&ids, &columns);
            }
            for &v in &near {
                self.smooth_cheap(v);
                self.smooth_search(v, level(SMOOTH));
            }
        }
        self.let_run_out(&ids, &mut columns);
        columns
    }

    /// Where a column got next to nowhere the layers run out: elements a
    /// hundredth as high as asked for would be needles.
    fn let_run_out(&mut self, ids: &[u32], columns: &mut Columns) {
        for v in ids {
            let c = columns[v];
            if c.part < LEAST && self.advance(*v, &c, 0.0, KEEP) {
                columns.insert(*v, Column { part: 0.0, ..c });
            }
        }
    }

    /// The layered triangles around every vertex of them.
    fn triangles_around(&self, layers: &Layers) -> HashMap<u32, Vec<[u32; 3]>> {
        let mut out: HashMap<u32, Vec<[u32; 3]>> = HashMap::default();
        for sub in self.subs.iter().filter(|s| s.alive) {
            if layers.faces.contains(&(sub.face as usize)) {
                for v in sub.v {
                    out.entry(v).or_default().push(sub.v);
                }
            }
        }
        out
    }

    /// Do the prisms around `v`, between where its triangles were and where
    /// they are with `v` at `part` of its column, stay upright?
    /// At a concave corner columns lean towards each other and would cross.
    fn stands(
        &self,
        v: u32,
        c: &Column,
        part: f64,
        around: &HashMap<u32, Vec<[u32; 3]>>,
        columns: &Columns,
    ) -> bool {
        let Some((to, _)) = self.along(c, part) else {
            return false;
        };
        around.get(&v).into_iter().flatten().all(|t| {
            let roof = t.map(|x| columns[&x].start);
            let floor = t.map(|x| if x == v { to } else { self.pt(x) });
            let area = |p: &[DVec3; 3]| (p[1] - p[0]).cross(p[2] - p[0]).length();
            let least = UPRIGHT * area(&roof).min(area(&floor));
            (0..3).all(|i| {
                let below = -orient(roof[0], roof[1], roof[2], floor[i]);
                let above = orient(floor[0], floor[1], floor[2], roof[i]);
                below.min(above) >= least * roof[i].distance(floor[i])
            })
        })
    }

    /// The vertices beside those of the layers that may be smoothed.
    pub(crate) fn behind(&self, ids: &[u32], columns: &Columns) -> Vec<u32> {
        let stars = ids.iter().flat_map(|v| self.dt.star(*v));
        let mut out: Vec<u32> = stars.flat_map(|t| self.dt.tets[t as usize].v).collect();
        out.sort_unstable();
        out.dedup();
        out.retain(|v| !columns.contains_key(v));
        out
    }

    /// The place at `part` of column `c`, on the face or edge it runs on.
    /// On an edge also its parameter.
    pub(crate) fn along(&self, c: &Column, part: f64) -> Option<(DVec3, f64)> {
        let to = c.start + c.way * part;
        let long = c.way.length() * part;
        match c.on {
            On::Face(f) => {
                let s = &self.solid.faces[f as usize].surface;
                let p = s.eval(s.project(to));
                (p.is_finite() && p.distance(to) <= 0.5 * long + 1e-9).then_some((p, 0.0))
            }
            On::Edge(e) => {
                let edge = &self.solid.edges[e as usize];
                let speed = edge.curve.d1(c.from).length();
                let sign = edge.curve.d1(c.from).dot(c.way).signum();
                if speed <= 0.0 {
                    return None;
                }
                let t = c.from + sign * long / speed;
                let p = edge.eval(t);
                let inside = (edge.t0.min(edge.t1)..=edge.t0.max(edge.t1)).contains(&t);
                (inside && p.is_finite() && p.distance(to) <= 0.5 * long + 1e-9).then_some((p, t))
            }
            _ => Some((to, 0.0)),
        }
    }

    /// Moves vertex `v` to `part` of its column when the elements around it
    /// keep the angle `keep`, degrees.
    pub(crate) fn advance(&mut self, v: u32, c: &Column, part: f64, keep: f64) -> bool {
        let Some((p, t)) = self.along(c, part) else {
            return false;
        };
        if !self.moves_well(v, p, level(keep)) {
            return false;
        }
        if let On::Edge(e) = c.on {
            // The piece of the edge that goes on from here follows.
            let Some((s, end)) = self.piece_from(v, e as EdgeId, c) else {
                return false;
            };
            let other = self.segs[s as usize].t[1 - end];
            if (other - t) * (other - c.from) <= 0.0 {
                return false;
            }
            self.segs[s as usize].t[end] = t;
        }
        self.dt.pts[v as usize] = p;
        true
    }

    /// The piece of edge `e` that starts at `v` along column `c`, and which
    /// of its ends `v` is.
    fn piece_from(&self, v: u32, e: EdgeId, c: &Column) -> Option<(u32, usize)> {
        let near = self.dt.star(v).into_iter();
        let mut around: Vec<u32> = near.flat_map(|t| self.dt.tets[t as usize].v).collect();
        around.sort_unstable();
        around.dedup();
        around.into_iter().filter(|x| *x != v).find_map(|x| {
            let s = *self.seg_key.get(&ekey(v, x))?;
            let seg = self.segs[s as usize];
            let onward = (self.pt(x) - c.start).dot(c.way) > 0.0;
            let end = usize::from(seg.v[1] == v);
            (seg.edge as usize == e && onward).then_some((s, end))
        })
    }

    /// The columns of the vertices of the layered faces.
    fn columns(&self, layers: &Layers) -> Columns {
        let layered = |f: u32| layers.faces.contains(&(f as usize));
        let mut fans: HashMap<u32, Vec<u32>> = HashMap::default();
        for (s, sub) in self.subs.iter().enumerate().filter(|(_, s)| s.alive) {
            for v in sub.v {
                fans.entry(v).or_default().push(s as u32);
            }
        }
        let thick = layers.thickness();
        let on_layer = |fan: &&Vec<u32>| fan.iter().any(|s| layered(self.subs[*s as usize].face));
        let of = |(v, fan): (&u32, &Vec<u32>)| (*v, self.column(*v, fan, &layered, thick));
        fans.iter().filter(|(_, f)| on_layer(f)).map(of).collect()
    }

    /// The column of `v`, whose skin triangles are `fan`.
    fn column(&self, v: u32, fan: &[u32], layered: &dyn Fn(u32) -> bool, thick: f64) -> Column {
        let start = self.pt(v);
        let none = Column {
            start,
            way: DVec3::ZERO,
            on: On::Interior,
            from: 0.0,
            part: 0.0,
        };
        let mut faces: Vec<u32> = fan.iter().map(|s| self.subs[*s as usize].face).collect();
        faces.sort_unstable();
        faces.dedup();
        let (own, others): (Vec<u32>, Vec<u32>) = faces.into_iter().partition(|f| layered(*f));
        // One unit off every layered face, none off the others.
        let wanted = (own.iter().map(|f| (*f, -1.0))).chain(others.iter().map(|f| (*f, 0.0)));
        let normals: Vec<(DVec3, f64)> = wanted
            .map(|(f, off)| (self.face_normal(f, start), off))
            .collect();
        let Some(d) = direction(&normals) else {
            return none;
        };
        if d.length() > LONGEST || !others.iter().all(|f| self.leads_into(v, *f, d, fan)) {
            return none;
        }
        let mut column = Column {
            way: d * thick,
            ..none
        };
        // A seam of a single face beside it is an edge too.
        match (&others[..], self.edge_along(v, d, layered)) {
            ([], _) => {}
            (_, Some((e, t))) => (column.on, column.from) = (On::Edge(e), t),
            (&[f], None) => column.on = On::Face(f),
            _ => return none,
        }
        column
    }

    /// Does direction `d` from `v` run on the skin triangles of face `f`?
    /// It does not where the face turns away from the material.
    fn leads_into(&self, v: u32, f: u32, d: DVec3, fan: &[u32]) -> bool {
        let at = self.pt(v);
        let n = self.face_normal(f, at);
        fan.iter().any(|s| {
            let sub = self.subs[*s as usize];
            let Some(i) = sub.v.iter().position(|x| *x == v).filter(|_| sub.face == f) else {
                return false;
            };
            let b = (self.pt(sub.v[(i + 1) % 3]) - at).normalize_or_zero();
            let c = (self.pt(sub.v[(i + 2) % 3]) - at).normalize_or_zero();
            let d = d.normalize_or_zero();
            // Between the two sides, seen along the normal.
            n.dot(b.cross(d)) > -0.05 && n.dot(d.cross(c)) > -0.05 && d.dot(b + c) > 0.0
        })
    }

    /// The edge of the part from `v` along `d` that borders no layered face,
    /// with the parameter of `v` on it.
    fn edge_along(&self, v: u32, d: DVec3, layered: &dyn Fn(u32) -> bool) -> Option<(u32, f64)> {
        let near = self.dt.star(v).into_iter();
        let mut around: Vec<u32> = near.flat_map(|t| self.dt.tets[t as usize].v).collect();
        around.sort_unstable();
        around.dedup();
        around.into_iter().filter(|x| *x != v).find_map(|x| {
            let s = *self.seg_key.get(&ekey(v, x))?;
            let sides = self.subs_of_edge(v, x);
            let beside = sides.iter().any(|s| layered(self.subs[*s as usize].face));
            let seg = self.segs[s as usize];
            let way = (self.pt(x) - self.pt(v)).normalize_or_zero();
            let same = way.dot(d.normalize_or_zero()) > 0.9;
            let end = usize::from(seg.v[1] == v);
            (!beside && same).then_some((seg.edge, seg.t[end]))
        })
    }
}

/// The shortest `d` with `n · d = off` for every normal; `None` when two of
/// them contradict each other.
fn direction(normals: &[(DVec3, f64)]) -> Option<DVec3> {
    let mut found: Vec<DVec3> = Vec::new();
    let mut d = DVec3::ZERO;
    for &(n, off) in normals {
        if !n.is_finite() {
            return None;
        }
        let rest = found.iter().fold(n, |r, q| r - *q * q.dot(n));
        let lacks = off - d.dot(n);
        if rest.length() > CORNER {
            d += rest * (lacks / rest.length_squared());
            found.push(rest.normalize());
        } else if lacks.abs() > 0.25 {
            return None;
        }
    }
    Some(d)
}

#[cfg(test)]
#[path = "layers_tests.rs"]
mod tests;
