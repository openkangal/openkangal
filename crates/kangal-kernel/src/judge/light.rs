// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lines of light on a skin: where it turns a given angle from the light
//! (isophotes), where the normal meets one of a row of straight lamps (highlight
//! lines), and where the eye sees such a lamp mirrored (reflection lines). They
//! hold the first derivatives of the skin: a line that jumps at a joint shows a
//! kink of the skin, one with a corner a jump of its bend.

use super::{crossing, face_of, Place};
use crate::brep::{Face, Solid};
use crate::geom::Tri;
use glam::{DVec2, DVec3};
use std::f64::consts::PI;

/// A row of straight lamps.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lamps {
    /// A point of the middle one, and the unit direction of all.
    pub at: DVec3,
    pub along: DVec3,
    /// From one lamp to the next, mm, square to `along`.
    pub step: DVec3,
    pub count: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Light {
    /// The angle of the normal to `to` (unit) at every whole `step`, radians.
    Isophotes {
        to: DVec3,
        step: f64,
    },
    Highlight(Lamps),
    /// The same, mirrored to an eye.
    Reflection {
        lamps: Lamps,
        eye: DVec3,
    },
}

/// A piece of the light line with the number `line`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LightPiece {
    pub line: usize,
    pub face: usize,
    pub ends: [DVec3; 2],
}

/// Triangles are cut in four so many times at the most.
const DEPTH: usize = 3;
/// A normal along the lamp says nothing.
const LEAST: f64 = 1e-6;

/// What a place reads: line k runs where `a + b t_k` is 0. `coarse` counts in
/// lines.
struct Read {
    a: f64,
    b: f64,
    coarse: f64,
}

impl Light {
    fn count(&self) -> usize {
        match self {
            Light::Isophotes { step, .. } => ((PI / step) - 1e-9).floor().max(0.0) as usize,
            Light::Highlight(l) | Light::Reflection { lamps: l, .. } => l.count,
        }
    }

    fn at(&self, line: usize) -> f64 {
        match self {
            Light::Isophotes { step, .. } => -(step * (line + 1) as f64).cos(),
            Light::Highlight(l) | Light::Reflection { lamps: l, .. } => {
                line as f64 - 0.5 * (l.count.max(1) - 1) as f64
            }
        }
    }

    /// The straight line from a place that has to meet the lamp.
    fn ray(&self, face: &Face, uv: DVec2) -> DVec3 {
        let n = face.normal(uv);
        match self {
            Light::Reflection { eye, .. } => {
                let v = (face.surface.eval(uv) - *eye).normalize_or_zero();
                v - 2.0 * n.dot(v) * n
            }
            _ => n,
        }
    }

    fn read(&self, face: &Face, uv: DVec2) -> Option<Read> {
        let ray = self.ray(face, uv);
        match self {
            Light::Isophotes { to, step } => {
                let a = ray.dot(*to);
                Some(Read {
                    a,
                    b: 1.0,
                    coarse: a.clamp(-1.0, 1.0).acos() / step,
                })
            }
            Light::Highlight(l) | Light::Reflection { lamps: l, .. } => {
                let w = l.along.cross(ray);
                if w.length() < LEAST {
                    return None;
                }
                let w = w.normalize();
                let a = w.dot(l.at - face.surface.eval(uv));
                let b = w.dot(l.step);
                Some(Read {
                    a,
                    b,
                    coarse: if b.abs() > 1e-12 { -a / b } else { f64::MAX },
                })
            }
        }
    }

    /// Does the mirrored ray go to the lamp `line`, not away from it?
    fn seen(&self, face: &Face, place: &Place, line: usize) -> bool {
        let Light::Reflection { lamps, .. } = self else {
            return true;
        };
        let ray = self.ray(face, place.uv);
        let to = lamps.at + lamps.step * self.at(line) - place.at;
        // Square to the lamp both lie in one line.
        let flat = |v: DVec3| v - lamps.along * v.dot(lamps.along);
        flat(ray).dot(flat(to)) > 0.0
    }
}

/// The lines of `light` over the faces of `solid`, whose display triangles are
/// `tris`. `depth` lowers how finely they are followed (`None`: in full).
pub fn light_lines(
    solid: &Solid,
    tris: &[Tri],
    light: &Light,
    depth: Option<usize>,
) -> Vec<LightPiece> {
    let mut out = Vec::new();
    let depth = depth.unwrap_or(DEPTH).min(DEPTH);
    for tri in tris {
        let face = face_of(solid, tri);
        let corners = tri.p.map(|p| Place::near(face, p));
        follow(face, tri.face as usize, corners, light, depth, &mut out);
    }
    out
}

fn follow(
    face: &Face,
    id: usize,
    corners: [Place; 3],
    light: &Light,
    depth: usize,
    out: &mut Vec<LightPiece>,
) {
    let read = corners.map(|p| light.read(face, p.uv));
    let [Some(x), Some(y), Some(z)] = &read else {
        // Some corner has no value: look closer, else leave it out.
        if depth > 0 {
            split(face, id, corners, light, depth, out);
        }
        return;
    };
    let coarse = [x.coarse, y.coarse, z.coarse];
    let wide = coarse.iter().copied().fold(f64::MIN, f64::max)
        - coarse.iter().copied().fold(f64::MAX, f64::min);
    if depth > 0 && wide > 0.5 {
        return split(face, id, corners, light, depth, out);
    }
    for line in 0..light.count() {
        let t = light.at(line);
        let value = |r: &Read| r.a + r.b * t;
        let v = [value(x), value(y), value(z)].map(super::sided);
        let at = |f: &Face, uv: DVec2| light.read(f, uv).map(|r| value(&r));
        let mut met: Vec<Place> = Vec::new();
        for (i, j) in [(0, 1), (1, 2), (2, 0)] {
            if (v[i] > 0.0) == (v[j] > 0.0) {
                continue;
            }
            if let Some(p) = crossing(face, corners[i], corners[j], &at) {
                if met.iter().all(|q| q.at.distance(p.at) > 1e-9) {
                    met.push(p);
                }
            }
        }
        if let [a, b, ..] = met.as_slice() {
            if light.seen(face, a, line) && light.seen(face, b, line) {
                out.push(LightPiece {
                    line,
                    face: id,
                    ends: [a.at, b.at],
                });
            }
        }
    }
}

fn split(
    face: &Face,
    id: usize,
    [a, b, c]: [Place; 3],
    light: &Light,
    depth: usize,
    out: &mut Vec<LightPiece>,
) {
    let mid = |p: Place, q: Place| Place::near(face, 0.5 * (p.at + q.at));
    let (ab, bc, ca) = (mid(a, b), mid(b, c), mid(c, a));
    for small in [[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]] {
        follow(face, id, small, light, depth - 1, out);
    }
}
