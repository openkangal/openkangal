// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a skin is judged by (docs/design/judge-skins.md): lines of light over
//! it, cuts with their bend, lines of equal height, its distance to another skin, and a list of rules
//! it is held against. All read the exact surfaces; the triangles of the display
//! only say where to look.

pub mod apart;
pub mod cuts;
pub mod heights;
pub mod light;
pub mod rules;
#[cfg(test)]
mod tests;

use crate::brep::{Face, Solid};
use crate::geom::Tri;
use glam::{DVec2, DVec3};

/// A place of a face, found from one near it.
#[derive(Clone, Copy, Debug)]
struct Place {
    uv: DVec2,
    at: DVec3,
}

impl Place {
    fn near(face: &Face, p: DVec3) -> Place {
        let uv = face.surface.project(p);
        let at = face.surface.eval(uv);
        Place { uv, at }
    }
}

/// The face of a triangle.
fn face_of<'a>(solid: &'a Solid, tri: &Tri) -> &'a Face {
    &solid.faces[tri.face as usize]
}

/// `v`, or the least above 0 for 0: every value has a side.
fn sided(v: f64) -> f64 {
    if v == 0.0 {
        f64::MIN_POSITIVE
    } else {
        v
    }
}

/// Where `value` changes its sign between the places `a` and `b` of `face`: a
/// place of the face with a value of 0. `None` where it jumps or is unknown.
fn crossing(
    face: &Face,
    a: Place,
    b: Place,
    value: &dyn Fn(&Face, DVec2) -> Option<f64>,
) -> Option<Place> {
    // The same place for both triangles beside the edge.
    let key = |p: &Place| [p.at.x, p.at.y, p.at.z];
    let (mut a, mut b) = if key(&a) <= key(&b) { (a, b) } else { (b, a) };
    let (mut f, mut g) = (value(face, a.uv)?, value(face, b.uv)?);
    if f * g > 0.0 {
        return None;
    }
    let wide = (f - g).abs();
    let mut best = if f.abs() < g.abs() { (a, f) } else { (b, g) };
    for k in 0..40 {
        if best.1.abs() <= 1e-9 || a.at.distance(b.at) <= 1e-9 {
            break;
        }
        // The secant, and a halving now and then so that it cannot stick.
        let s = if k % 3 == 2 { 0.5 } else { f / (f - g) };
        let m = Place::near(face, a.at.lerp(b.at, s.clamp(0.0, 1.0)));
        let h = value(face, m.uv)?;
        if h.abs() < best.1.abs() {
            best = (m, h);
        }
        if f * h <= 0.0 {
            (b, g) = (m, h);
        } else {
            (a, f) = (m, h);
        }
    }
    // A jump closes in on two values, not on 0.
    (best.1.abs() <= 1e-6 + 1e-6 * wide).then_some(best.0)
}
