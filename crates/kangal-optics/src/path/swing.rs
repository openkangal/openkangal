// SPDX-License-Identifier: AGPL-3.0-or-later
//! The direction light swings in along a path (M. Born, E. Wolf, Principles
//! of Optics, 1.5.2): each face as a matrix on the field in space.

use super::{frame, BentPath, Does, Walk};
use crate::layers::{meet, Swing};
use crate::surface::{Coating, Film, Ray};
use glam::DVec3;
use kangal_response::Complex;

/// What comes out of light that swings one way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Swung {
    /// The parts of the light that swing level and upright behind the path.
    pub level: f64,
    pub upright: f64,
    /// The phase of the upright one against the level one, in (-π, π]; NaN
    /// where one of them is dark.
    pub ahead: f64,
}

type Field = [Complex; 3];

fn along(f: &Field, v: DVec3) -> Complex {
    f[0] * v.x + f[1] * v.y + f[2] * v.z
}

fn films(c: &Coating) -> Option<Vec<Film>> {
    Some(match *c {
        Coating::Bare => Vec::new(),
        Coating::Layer { index, thick } => vec![Film {
            index,
            loss: 0.0,
            thick,
        }],
        Coating::Pairs { layers, times } => {
            let all = std::iter::repeat_n(layers, usize::from(times)).flatten();
            all.collect()
        }
        // Nothing is said of its phase.
        Coating::Given { .. } => return None,
    })
}

/// What a face makes of the field across the plane of incidence and in it, so
/// that the squares are parts of the light. The field in the plane points
/// along `d x s` before and after.
fn factors(does: &Does, [n1, n2]: [f64; 2], cos: f64, nm: f64, back: bool) -> Option<[Complex; 2]> {
    let coating = match does {
        // As a perfect one: the field along it is turned round.
        Does::Mirror(keeps) => {
            let size = Complex::from(keeps.max(0.0).sqrt());
            return Some([-size, size]);
        }
        Does::Through(c) | Does::Inside(c) => c,
    };
    let mut films = films(coating)?;
    if n1 > n2 {
        films.reverse();
    }
    let s = n1 * (1.0 - cos * cos).max(0.0).sqrt();
    let ends = [n1, n2].map(Complex::from);
    let one = |swing: Swing| -> Option<Complex> {
        let m = meet(&films, ends, s, nm, swing).ok()?;
        Some(if back {
            match swing {
                Swing::Across => m.back,
                // The field along the face counts in a stack; that across the
                // ray has the other sign.
                Swing::Within => -m.back,
            }
        } else {
            let size = m.on.amplitude();
            let by = if size > 0.0 {
                m.passed.max(0.0).sqrt() / size
            } else {
                0.0
            };
            m.on * by
        })
    };
    Some([one(Swing::Across)?, one(Swing::Within)?])
}

/// Light that swings level, then upright, on the way `walk` of a ray through
/// `path`. `None`: a face does not say what it does to the two.
pub fn swung(path: &BentPath, base: &Ray, walk: &Walk, nm: f64) -> Option<[Swung; 2]> {
    let [level, upright] = frame(base.along);
    let start = |v: DVec3| v.to_array().map(Complex::from);
    let mut fields = [start(level), start(upright)];
    for (f, b) in path.faces.iter().zip(&walk.bounces) {
        if f.lines.is_some() {
            return None;
        }
        let cos = b.before.dot(b.normal).abs().min(1.0);
        let [across, within] = factors(&f.does, b.indices, cos, nm, f.goes_back())?;
        let s = b.before.cross(b.normal);
        // Straight on both directions are alike.
        let s = if s.length() > 1e-9 {
            s.normalize()
        } else {
            b.before.any_orthonormal_vector()
        };
        let (p, q) = (b.before.cross(s), b.after.cross(s));
        for field in &mut fields {
            let (a, c) = (along(field, s) * across, along(field, p) * within);
            let part = |s: f64, q: f64| a * s + c * q;
            *field = [part(s.x, q.x), part(s.y, q.y), part(s.z, q.z)];
        }
    }
    let [level, upright] = frame(walk.ends.along);
    Some(fields.map(|f| {
        let (x, y) = (along(&f, level), along(&f, upright));
        let dark = x.amplitude().min(y.amplitude()) < 1e-6;
        Swung {
            level: x.amplitude().powi(2),
            upright: y.amplitude().powi(2),
            ahead: if dark {
                f64::NAN
            } else {
                (y * x.conjugate()).phase()
            },
        }
    }))
}
