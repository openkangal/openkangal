// SPDX-License-Identifier: AGPL-3.0-or-later
//! The bodies light meets, and what their faces do with it.

use super::colour::eye;
use super::grid::Grid;
use super::milk::Milk;
use super::spectrum::{between, VISIBLE};
use super::tree::{Hit, Tree};
use crate::error::OpticsError;
use crate::glass::Medium;
use crate::surface::{Coating, Ray};
use glam::DVec3;
use std::sync::Arc;

/// What a face does with light.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Finish {
    /// Light passes, as the indices and the coating say. `rough` scatters its
    /// direction: the usual angle from the exact one, radians; 0: polished.
    Clear { coating: Coating, rough: f64 },
    /// Nothing passes. `reflects` of the light goes back: the part `mirror`
    /// of it as from a mirror, scattered by `rough`, the rest matt to all
    /// sides (J. Lambert).
    Opaque {
        reflects: f64,
        mirror: f64,
        rough: f64,
    },
}

impl Finish {
    pub const POLISHED: Finish = Finish::Clear {
        coating: Coating::Bare,
        rough: 0.0,
    };
    /// Swallows everything.
    pub const BLACK: Finish = Finish::matt(0.0);

    pub const fn matt(reflects: f64) -> Finish {
        Finish::Opaque {
            reflects,
            mirror: 0.0,
            rough: 0.0,
        }
    }

    pub const fn mirror(reflects: f64) -> Finish {
        Finish::Opaque {
            reflects,
            mirror: 1.0,
            rough: 0.0,
        }
    }

    fn is_sound(&self) -> bool {
        let part = |v: f64| (0.0..=1.0).contains(&v);
        let angle = |v: f64| (0.0..=1.6).contains(&v);
        match *self {
            Finish::Clear { rough, .. } => angle(rough),
            Finish::Opaque {
                reflects,
                mirror,
                rough,
            } => part(reflects) && part(mirror) && angle(rough),
        }
    }
}

/// The face the triangles stand for, for exact places and normals.
pub trait Exact: Send + Sync {
    /// The point of the face nearest to `p` and the unit normal there, to
    /// either side.
    fn nearest(&self, p: DVec3) -> (DVec3, DVec3);
}

#[derive(Clone)]
pub struct Face {
    /// Turned outwards.
    pub triangles: Vec<[DVec3; 3]>,
    /// None for a plane, or when only the triangles are known.
    pub exact: Option<Arc<dyn Exact>>,
    pub finish: Finish,
    /// Of an opaque one that is coloured: `(nm, part)` by rising wavelength,
    /// straight in between and even beyond, which `reflects` is taken times.
    pub tint: Option<Vec<[f64; 2]>>,
}

#[derive(Clone)]
pub struct Body {
    pub name: String,
    /// What it is made of when light can go in.
    pub medium: Option<Medium>,
    /// What is in it that throws light about.
    pub milk: Option<Milk>,
    pub faces: Vec<Face>,
}

/// Steps of the wavelength the indices are kept for, nm.
const STEP: f64 = 10.0;

/// What a ray meets.
#[derive(Clone, Copy, Debug)]
pub(super) struct Met {
    pub(super) hit: Hit,
    /// The exact way to it.
    pub(super) far: f64,
    pub(super) at: DVec3,
    /// Outwards.
    pub(super) normal: DVec3,
    pub(super) face: usize,
    pub(super) body: usize,
}

/// Which triangles count for a ray.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Want {
    /// Into a body, from outside.
    Into,
    /// Into another body than this one.
    IntoOther(usize),
    /// Out of this body.
    Out(usize),
}

/// Bodies ready for rays.
pub struct Scene {
    triangles: Vec<[DVec3; 3]>,
    tree: Tree,
    /// The face of each triangle.
    faces: Vec<u32>,
    finishes: Vec<Finish>,
    exact: Vec<Option<Arc<dyn Exact>>>,
    /// The body of each face.
    bodies: Vec<u32>,
    names: Vec<String>,
    /// The indices of each clear body, in steps over the visible light.
    indices: Vec<Option<Vec<f64>>>,
    loss: Vec<f64>,
    milk: Vec<Option<Milk>>,
    /// The parts each coloured face reflects, in the same steps.
    tints: Vec<Option<Vec<f64>>>,
    /// How far the triangles may lie from the faces.
    gap: f64,
    size: f64,
    low: DVec3,
    high: DVec3,
}

impl Scene {
    /// `gap`: how far the triangles may lie from their faces, mm.
    pub fn new(bodies: &[Body], gap: f64) -> Result<Scene, OpticsError> {
        let mut out = Scene {
            triangles: Vec::new(),
            tree: Tree::default(),
            faces: Vec::new(),
            finishes: Vec::new(),
            exact: Vec::new(),
            bodies: Vec::new(),
            names: Vec::new(),
            indices: Vec::new(),
            loss: Vec::new(),
            milk: Vec::new(),
            tints: Vec::new(),
            gap: gap.max(0.0),
            size: 0.0,
            low: DVec3::INFINITY,
            high: DVec3::NEG_INFINITY,
        };
        for (b, body) in bodies.iter().enumerate() {
            out.names.push(body.name.clone());
            out.loss.push(body.medium.as_ref().map_or(0.0, |m| m.loss));
            let indices = body.medium.as_ref().map(steps).transpose()?;
            out.indices.push(indices);
            if body.milk.is_some_and(|m| !m.is_sound()) {
                return Err(OpticsError::Value("the milkiness of a body"));
            }
            out.milk.push(body.milk);
            for face in &body.faces {
                if !face.finish.is_sound() {
                    return Err(OpticsError::Value("the finish of a face"));
                }
                let number = out.finishes.len() as u32;
                let clear = matches!(face.finish, Finish::Clear { .. });
                // Nothing passes into a body that is not clear.
                out.finishes.push(if clear && body.medium.is_none() {
                    Finish::BLACK
                } else {
                    face.finish
                });
                out.tints
                    .push(face.tint.as_deref().map(tinted).transpose()?);
                out.exact.push(face.exact.clone());
                out.bodies.push(b as u32);
                for t in &face.triangles {
                    for p in t {
                        out.low = out.low.min(*p);
                        out.high = out.high.max(*p);
                    }
                    out.triangles.push(*t);
                    out.faces.push(number);
                }
            }
        }
        if out.triangles.is_empty() {
            return Err(OpticsError::Empty);
        }
        out.size = out.low.distance(out.high);
        if !out.size.is_finite() {
            return Err(OpticsError::Value("a point of a body"));
        }
        out.tree = Tree::new(&out.triangles);
        Ok(out)
    }

    /// The number of faces, which count through all bodies in their order.
    pub fn face_count(&self) -> usize {
        self.finishes.len()
    }

    pub(super) fn body_count(&self) -> usize {
        self.names.len()
    }

    pub(super) fn body_of(&self, face: usize) -> usize {
        self.bodies[face] as usize
    }

    /// The length of the box about everything.
    pub fn size(&self) -> f64 {
        self.size
    }

    pub fn middle(&self) -> DVec3 {
        0.5 * (self.low + self.high)
    }

    pub(super) fn finish(&self, face: usize) -> Finish {
        self.finishes[face]
    }

    /// The places light is counted at, about `size` mm apart; at most
    /// `most` divisions of the side of a triangle.
    pub(super) fn grid(&self, size: f64, most: usize) -> Grid {
        let mut out = Grid::default();
        let mut first = 0;
        for face in 0..self.face_count() {
            let end = first + self.faces[first..].partition_point(|f| *f as usize <= face);
            out.add(&self.triangles[first..end], size, most);
            first = end;
        }
        out
    }

    /// The index of `body` for `nm`; a body that is not clear counts as air.
    pub(super) fn index(&self, body: Option<usize>, nm: f64) -> f64 {
        let all = body.and_then(|b| self.indices[b].as_ref());
        all.map_or(1.0, |all| in_steps(all, nm))
    }

    pub(super) fn milk_of(&self, body: usize) -> Option<Milk> {
        self.milk[body]
    }

    /// What `face` reflects at `nm`, against its finish.
    pub(super) fn tint(&self, face: usize, nm: f64) -> f64 {
        self.tints[face].as_ref().map_or(1.0, |t| in_steps(t, nm))
    }

    /// The same of white light, as the eye weighs it.
    pub(super) fn tint_seen(&self, face: usize) -> f64 {
        let Some(all) = &self.tints[face] else {
            return 1.0;
        };
        let weigh = |i: usize| eye(VISIBLE[0] + STEP * i as f64)[1];
        let whole: f64 = (0..all.len()).map(weigh).sum();
        all.iter()
            .enumerate()
            .map(|(i, t)| t * weigh(i))
            .sum::<f64>()
            / whole
    }

    /// What a ray from `inside` that met `met` goes into: another face that
    /// touches it, and which of the two faces decides what happens. Behind
    /// paint nothing arrives, and a painted face goes before a clear one.
    pub(super) fn behind(&self, inside: Option<usize>, ray: &Ray, met: &Met) -> (Option<Met>, Met) {
        let painted = |face: usize| matches!(self.finishes[face], Finish::Opaque { .. });
        let own = painted(met.face);
        let next = match inside {
            Some(_) if own => None,
            Some(_) => self.touching(ray, met),
            None => Some(*met),
        };
        let decides = next.filter(|_| !own).unwrap_or(*met);
        (next, decides)
    }

    /// The part of the light left after `far` mm in `body`.
    pub(super) fn left_after(&self, body: usize, far: f64) -> f64 {
        (-self.loss[body] * far.max(0.0)).exp()
    }

    /// The nearest thing `ray` meets that is wanted, within `span`.
    pub(super) fn meet(&self, ray: &Ray, want: Want, span: [f64; 2]) -> Option<Met> {
        let take = |t: usize| {
            let [a, b, c] = self.triangles[t];
            let out = ray.along.dot((b - a).cross(c - a));
            let body = self.body_of(self.faces[t] as usize);
            match want {
                Want::Into => out < 0.0,
                Want::IntoOther(own) => out < 0.0 && body != own,
                Want::Out(own) => out > 0.0 && body == own,
            }
        };
        let hit = self.tree.first(&self.triangles, ray, span, &take)?;
        Some(self.exactly(ray, hit))
    }

    /// The other side of a face that is in touch with the one `met`: another
    /// body `ray` goes into at the same place.
    pub(super) fn touching(&self, ray: &Ray, met: &Met) -> Option<Met> {
        let lean = ray.along.dot(met.normal).abs().max(0.05);
        let near = (3.0 * self.gap + 1e-6) / lean;
        let span = [met.hit.far - near, met.hit.far + near];
        self.meet(ray, Want::IntoOther(met.body), span)
    }

    /// The body `p` lies in, if light can be there.
    pub(super) fn body_at(&self, p: DVec3) -> Option<usize> {
        // Any direction will do; this one runs along no usual face.
        let ray = Ray::new(p, DVec3::new(0.5377, 0.2919, 0.7913));
        let any = |_: usize| true;
        let hit = (self.tree).first(&self.triangles, &ray, [0.0, f64::INFINITY], &any)?;
        let [a, b, c] = self.triangles[hit.triangle];
        let leaves = ray.along.dot((b - a).cross(c - a)) > 0.0;
        leaves.then(|| self.body_of(self.faces[hit.triangle] as usize))
    }

    /// The place on the face itself behind the triangle.
    fn exactly(&self, ray: &Ray, hit: Hit) -> Met {
        let [a, b, c] = self.triangles[hit.triangle];
        let face = self.faces[hit.triangle] as usize;
        let flat = (b - a).cross(c - a).normalize_or(-ray.along);
        let mut met = Met {
            hit,
            far: hit.far,
            at: ray.to(hit.far),
            normal: flat,
            face,
            body: self.body_of(face),
        };
        let Some(exact) = &self.exact[face] else {
            return met;
        };
        let mut far = hit.far;
        let mut found = None;
        for _ in 0..8 {
            let p = ray.to(far);
            let (q, n) = exact.nearest(p);
            let n = if n.dot(flat) < 0.0 { -n } else { n };
            let lean = ray.along.dot(n);
            // Along the face, or to the other side of it: the triangle is all
            // there is to go by.
            if lean * ray.along.dot(flat) <= 0.0 || lean.abs() < 1e-3 {
                return met;
            }
            let step = (q - p).dot(n) / lean;
            far += step;
            found = Some(n);
            if step.abs() < 1e-9 {
                break;
            }
        }
        // A face is never far from its triangles.
        let near = (far - hit.far).abs() * ray.along.dot(flat).abs() <= 10.0 * self.gap + 1e-6;
        if let (Some(n), true) = (found, near) {
            (met.far, met.at, met.normal) = (far, ray.to(far), n);
        }
        met
    }
}

/// The value at `nm` of what is kept in steps over the visible light.
fn in_steps(all: &[f64], nm: f64) -> f64 {
    let at = ((nm - VISIBLE[0]) / STEP).clamp(0.0, (all.len() - 1) as f64);
    let i = (at as usize).min(all.len() - 2);
    all[i] + (all[i + 1] - all[i]) * (at - i as f64)
}

/// The parts of a coloured face in steps.
fn tinted(points: &[[f64; 2]]) -> Result<Vec<f64>, OpticsError> {
    let part = |p: &[f64; 2]| p[0].is_finite() && (0.0..=1.0).contains(&p[1]);
    let rising = points.windows(2).all(|p| p[0][0] < p[1][0]);
    let (Some(first), Some(last)) = (points.first(), points.last()) else {
        return Err(OpticsError::Value("the colour of a face"));
    };
    if !(rising && points.iter().all(part)) {
        return Err(OpticsError::Value("the colour of a face"));
    }
    let count = ((VISIBLE[1] - VISIBLE[0]) / STEP) as usize;
    let at = |i: usize| (VISIBLE[0] + STEP * i as f64).max(first[0]).min(last[0]);
    Ok((0..=count).map(|i| between(points, at(i))).collect())
}

/// The indices of `m` over the visible light; where it was not measured, that
/// of the nearest colour that was.
fn steps(m: &Medium) -> Result<Vec<f64>, OpticsError> {
    let count = ((VISIBLE[1] - VISIBLE[0]) / STEP) as usize;
    let [low, high] = m.span;
    let at = |i: usize| (VISIBLE[0] + STEP * i as f64).max(low).min(high);
    (0..=count).map(|i| m.index(at(i))).collect()
}
