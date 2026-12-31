// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where light comes from and which way it goes at first.

use super::measured::Measured;
use super::sky::{Sky, SUN};
use super::spectrum::{between, Spectrum};
use crate::error::OpticsError;
use crate::random::Random;
use crate::surface::Ray;
use glam::DVec3;
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use std::sync::Arc;

#[derive(Clone, Debug)]
pub enum Shape {
    /// A place much smaller than everything else, and the direction its angles
    /// count from.
    Point { at: DVec3, axis: DVec3 },
    /// Faces that shine outwards, each part of their area alike; the angles
    /// count from the normal.
    Faces(Vec<[DVec3; 3]>),
    /// Faces light comes in at from far away, against their normals.
    Into(Vec<[DVec3; 3]>),
}

/// The intensity over the angle from the axis.
#[derive(Clone, Debug, PartialEq)]
pub enum Pattern {
    /// The same everywhere: a point to all sides, a face to its front.
    Even,
    /// By the cosine of the angle (J. Lambert 1760): every face that is matt.
    Matt,
    /// The same up to this angle from the axis, radians, and nothing beyond.
    Cone(f64),
    /// Measured: `(angle in radians, intensity)` by rising angle, straight in
    /// between, nothing beyond the last. Any unit: the lumens of the source
    /// say how much it is.
    Table(Vec<[f64; 2]>),
    /// Measured in half planes about the axis; the first one goes through
    /// `zero`, the others follow with the right hand about the opposite of the
    /// axis.
    Measured {
        table: Arc<Measured>,
        zero: DVec3,
    },
    /// Of [`Shape::Into`]: from all of the sky, or from the sun in this
    /// direction.
    Sky(Sky),
    Sun(DVec3),
}

#[derive(Clone, Debug)]
pub struct Source {
    pub name: String,
    pub shape: Shape,
    pub pattern: Pattern,
    /// All of its light, lm.
    pub lumens: f64,
    pub spectrum: Spectrum,
}

impl Source {
    /// The light of a sky, or of a sun of `lux` on what is square to it, that
    /// comes in at `faces`, lm.
    pub fn from_outside(pattern: &Pattern, faces: &[[DVec3; 3]], lux: f64) -> f64 {
        1e-6 * outside(pattern, faces, lux)
            .iter()
            .map(|[all, _]| all)
            .sum::<f64>()
    }
}

/// Of each triangle lx times mm² on its front, and the lx alone.
fn outside(pattern: &Pattern, faces: &[[DVec3; 3]], lux: f64) -> Vec<[f64; 2]> {
    // Triangles of a plane follow each other: the sky is added up once.
    let mut last: Option<(DVec3, f64)> = None;
    let one = |[a, b, c]: &[DVec3; 3]| {
        let own = 0.5 * (*b - *a).cross(*c - *a);
        let area = own.length();
        let Some(normal) = own.try_normalize() else {
            return [0.0; 2];
        };
        let falls = match pattern {
            Pattern::Sky(sky) => match last {
                Some((n, falls)) if n.distance(normal) < 1e-9 => falls,
                _ => sky.falls_on(normal),
            },
            Pattern::Sun(to) => lux * normal.dot(to.normalize_or_zero()).max(0.0),
            _ => 0.0,
        };
        last = Some((normal, falls));
        [area * falls, falls]
    };
    faces.iter().map(one).collect()
}

/// Steps of the angle from 0 to π.
const STEPS: usize = 1440;

fn cos_at(i: usize) -> f64 {
    (PI * i as f64 / STEPS as f64).cos()
}

/// A source ready to send rays.
pub(super) struct Sender {
    shape: Shape,
    /// The part of the area of the faces up to the end of each triangle.
    areas: Vec<f64>,
    /// The part of the light up to the end of each step of the angle.
    sums: Vec<f64>,
    /// Of what comes from outside: lx on each triangle.
    falls: Vec<f64>,
    pattern: Pattern,
    /// So far outside of everything light comes from, mm.
    far: f64,
}

impl Pattern {
    /// The intensity at the angle `a`, in any unit.
    fn at(&self, a: f64, of_face: bool) -> f64 {
        if of_face && a > FRAC_PI_2 {
            return 0.0;
        }
        match self {
            Pattern::Even => 1.0,
            Pattern::Matt => a.cos().max(0.0),
            Pattern::Cone(half) => f64::from(u8::from(a <= *half)),
            Pattern::Table(points) => between(points, a).max(0.0),
            Pattern::Measured { .. } | Pattern::Sky(_) | Pattern::Sun(_) => 0.0,
        }
    }

    fn sums(&self, of_face: bool) -> Option<Vec<f64>> {
        let sharp = match self {
            // A cone narrower than a few steps is drawn from its own cosine.
            Pattern::Cone(half) => !(half.is_finite() && *half > 0.0),
            Pattern::Table(points) => {
                let rising = points.windows(2).all(|p| p[0][0] < p[1][0]);
                !rising || points.iter().flatten().any(|v| !v.is_finite())
            }
            _ => false,
        };
        if sharp {
            return None;
        }
        let mut sum = 0.0;
        let one = |i: usize| {
            let middle = PI * (i as f64 + 0.5) / STEPS as f64;
            sum += self.at(middle, of_face) * (cos_at(i) - cos_at(i + 1));
            sum
        };
        let sums: Vec<f64> = (0..STEPS).map(one).collect();
        let whole = sums[STEPS - 1];
        (whole > 0.0).then(|| sums.iter().map(|s| s / whole).collect())
    }
}

/// A direction `cos` away from `axis`, `turn` around it.
pub(super) fn leaning(axis: DVec3, cos: f64, turn: f64) -> DVec3 {
    let (u, v) = axis.any_orthonormal_pair();
    let sin = (1.0 - cos * cos).max(0.0).sqrt();
    let (s, c) = turn.sin_cos();
    (axis * cos + (u * c + v * s) * sin).normalize()
}

impl Sender {
    pub(super) fn new(source: &Source, far: f64) -> Result<Sender, OpticsError> {
        let of_face = matches!(source.shape, Shape::Faces(_));
        let comes_in = matches!(source.shape, Shape::Into(_));
        if comes_in != matches!(source.pattern, Pattern::Sky(_) | Pattern::Sun(_)) {
            return Err(OpticsError::Value("the pattern of a source"));
        }
        let mut shape = source.shape.clone();
        let (mut areas, mut falls) = (Vec::new(), Vec::new());
        match &mut shape {
            Shape::Point { axis, .. } => {
                *axis = axis.try_normalize().unwrap_or(DVec3::Z);
            }
            Shape::Faces(all) => {
                let mut sum = 0.0;
                for [a, b, c] in all.iter() {
                    sum += 0.5 * (*b - *a).cross(*c - *a).length();
                    areas.push(sum);
                }
                if !(sum.is_finite() && sum > 0.0) {
                    return Err(OpticsError::Dark);
                }
                areas.iter_mut().for_each(|a| *a /= sum);
            }
            Shape::Into(all) => {
                // Each gets rays by the light that falls on it.
                let mut sum = 0.0;
                for [own, lux] in outside(&source.pattern, all, 1.0) {
                    sum += own;
                    areas.push(sum);
                    falls.push(lux);
                }
                if !(sum.is_finite() && sum > 0.0) {
                    return Err(OpticsError::Dark);
                }
                areas.iter_mut().for_each(|a| *a /= sum);
            }
        }
        // A narrow cone is evened out within its last step otherwise.
        let sums = match source.pattern {
            Pattern::Cone(half) if half > 0.0 && half < 20.0 * PI / STEPS as f64 => Vec::new(),
            Pattern::Measured { .. } | Pattern::Sky(_) | Pattern::Sun(_) => Vec::new(),
            _ => (source.pattern)
                .sums(of_face)
                .ok_or(OpticsError::Value("the pattern of a source"))?,
        };
        let narrow = match source.pattern {
            Pattern::Cone(half) if sums.is_empty() => vec![half.cos()],
            _ => sums,
        };
        Ok(Sender {
            shape,
            areas,
            sums: narrow,
            falls,
            pattern: source.pattern.clone(),
            far,
        })
    }

    /// The cosine of the angle of a ray from the axis.
    fn cos(&self, chance: &mut Random) -> f64 {
        if let [least] = self.sums[..] {
            return 1.0 - chance.part() * (1.0 - least);
        }
        let part = chance.part();
        let i = self.sums.partition_point(|s| *s <= part).min(STEPS - 1);
        let (from, to) = (cos_at(i), cos_at(i + 1));
        from + (to - from) * chance.part()
    }

    /// The direction of a ray about `axis`, and its light against the mean.
    fn towards(&self, axis: DVec3, chance: &mut Random) -> (DVec3, f64) {
        if let Pattern::Measured { table, zero } = &self.pattern {
            let ([turn, angle], weight) = table.drawn(chance);
            let flat = (*zero - axis * zero.dot(axis))
                .try_normalize()
                .unwrap_or_else(|| axis.any_orthonormal_vector());
            let ((st, ct), (sa, ca)) = (turn.sin_cos(), angle.sin_cos());
            let out = axis * ca + (flat * ct + flat.cross(axis) * st) * sa;
            return (out.normalize(), weight);
        }
        let cos = self.cos(chance);
        (leaning(axis, cos, TAU * chance.part()), 1.0)
    }

    /// A place on one of `all`, drawn by their shares, the normal there and the
    /// number of the triangle.
    fn place(&self, all: &[[DVec3; 3]], chance: &mut Random) -> (DVec3, DVec3, usize) {
        let part = chance.part();
        let i = self.areas.partition_point(|a| *a <= part);
        let i = i.min(all.len() - 1);
        let [a, b, c] = all[i];
        // Evenly over the triangle.
        let (r, s) = (chance.part().sqrt(), chance.part());
        let at = a * (1.0 - r) + b * (r * (1.0 - s)) + c * (r * s);
        (at, (b - a).cross(c - a).normalize_or(DVec3::Z), i)
    }

    /// A ray, and its light against the mean one.
    pub(super) fn ray(&self, chance: &mut Random) -> (Ray, f64) {
        match &self.shape {
            Shape::Point { at, axis } => {
                let (along, weight) = self.towards(*axis, chance);
                (Ray::new(*at, along), weight)
            }
            Shape::Faces(all) => {
                let (at, normal, _) = self.place(all, chance);
                let (along, weight) = self.towards(normal, chance);
                (Ray::new(at, along), weight)
            }
            Shape::Into(all) => {
                let (at, normal, i) = self.place(all, chance);
                let (to, weight) = match &self.pattern {
                    Pattern::Sky(sky) => {
                        let to = leaning(normal, chance.part().sqrt(), TAU * chance.part());
                        // Drawn by the cosine: what is left is how bright it is there.
                        (to, sky.luminance(to) * PI / self.falls[i].max(1e-300))
                    }
                    Pattern::Sun(to) => {
                        let cos = 1.0 - chance.part() * (1.0 - SUN.cos());
                        (
                            leaning(to.normalize_or(DVec3::Z), cos, TAU * chance.part()),
                            1.0,
                        )
                    }
                    _ => (normal, 0.0),
                };
                (Ray::new(at + to * self.far, -to), weight)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mean_cos(pattern: Pattern, face: bool) -> f64 {
        let up = [DVec3::ZERO, DVec3::X, DVec3::Y];
        let shape = if face {
            Shape::Faces(vec![up])
        } else {
            Shape::Point {
                at: DVec3::ZERO,
                axis: DVec3::Z,
            }
        };
        let source = Source {
            name: "s".into(),
            shape,
            pattern,
            lumens: 1.0,
            spectrum: Spectrum::Even,
        };
        let sender = Sender::new(&source, 1.0).unwrap();
        let mut chance = Random::new(5);
        let n = 40_000;
        let all = (0..n).map(|_| sender.ray(&mut chance).0.along.z);
        all.sum::<f64>() / f64::from(n)
    }

    /// The mean cosine of each pattern, worked by hand.
    #[test]
    fn rays_go_where_the_pattern_says() {
        let half = 0.4f64;
        let table = vec![[0.0, 1.0], [0.4, 1.0]];
        let cases = [
            (Pattern::Even, false, 0.0),
            (Pattern::Even, true, 0.5),
            (Pattern::Matt, true, 2.0 / 3.0),
            (Pattern::Matt, false, 2.0 / 3.0),
            (Pattern::Cone(half), false, 0.5 * (1.0 + half.cos())),
            (Pattern::Cone(0.01), false, 0.5 * (1.0 + 0.01f64.cos())),
            (Pattern::Table(table), false, 0.5 * (1.0 + half.cos())),
        ];
        for (pattern, face, want) in cases {
            let got = mean_cos(pattern.clone(), face);
            assert!((got - want).abs() < 0.012, "{pattern:?} {got} {want}");
        }
    }

    #[test]
    fn a_pattern_without_light_is_refused() {
        let source = Source {
            name: "s".into(),
            shape: Shape::Point {
                at: DVec3::ZERO,
                axis: DVec3::Z,
            },
            pattern: Pattern::Table(vec![[0.0, 0.0], [1.0, 0.0]]),
            lumens: 1.0,
            spectrum: Spectrum::Even,
        };
        assert!(Sender::new(&source, 1.0).is_err());
    }
}
