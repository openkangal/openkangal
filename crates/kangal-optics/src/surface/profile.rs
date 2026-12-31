// SPDX-License-Identifier: AGPL-3.0-or-later
//! The shape of a surface that is round about its axis: plane, sphere, conic
//! and what polynomials add to them (ISO 10110-12, formula of the rotationally
//! symmetric surface).

use super::Ray;
use crate::polynomial::Bend;
use glam::DVec3;
use serde::{Deserialize, Serialize};

/// z = c·r²/(1 + √(1 − (1 + k)·c²·r²)) + a4·r⁴ + a6·r⁶ + ...
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    /// c, 1/mm: one over the radius, positive when the centre lies on +z; 0
    /// for a plane.
    pub curvature: f64,
    /// k: 0 sphere, −1 parabola, below hyperbola, above an ellipse.
    #[serde(default)]
    pub conic: f64,
    /// a4, a6, ... in mm^(1−power).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub terms: Vec<f64>,
}

/// Steps to the point where a ray meets a surface; four are usual.
const STEPS: usize = 40;
/// mm: well below a thousandth of a wavelength.
const NEAR: f64 = 1e-10;

impl Profile {
    pub fn plane() -> Profile {
        Profile::default()
    }

    /// A sphere; radius 0 or endless: a plane.
    pub fn sphere(radius: f64) -> Profile {
        let flat = radius == 0.0 || !radius.is_finite();
        Profile {
            curvature: if flat { 0.0 } else { 1.0 / radius },
            ..Profile::default()
        }
    }

    pub fn conic(radius: f64, conic: f64) -> Profile {
        Profile {
            conic,
            ..Profile::sphere(radius)
        }
    }

    /// The radius of curvature at the vertex; endless for a plane.
    pub fn radius(&self) -> f64 {
        1.0 / self.curvature
    }

    /// The factor of r⁴ beyond that of the conic.
    pub fn fourth(&self) -> f64 {
        self.terms.first().copied().unwrap_or(0.0)
    }

    /// Is it a sphere or a plane?
    pub fn is_spherical(&self) -> bool {
        let bent = self.conic != 0.0 && self.curvature != 0.0;
        !bent && self.terms.iter().all(|t| *t == 0.0)
    }

    /// Has it another shape than a conic?
    pub fn has_terms(&self) -> bool {
        self.terms.iter().any(|t| *t != 0.0)
    }

    /// The height and the slope dz/dr at the distance `r`; `None` beyond the
    /// end of the conic.
    pub fn height_and_slope(&self, r: f64) -> Option<(f64, f64)> {
        let c = self.curvature;
        let r2 = r * r;
        let left = 1.0 - (1.0 + self.conic) * c * c * r2;
        if !(left > 0.0) {
            return None;
        }
        let root = left.sqrt();
        let (mut z, mut slope) = (c * r2 / (1.0 + root), c * r / root);
        let (mut p, mut power) = (r2 * r, 4.0);
        for a in &self.terms {
            slope += a * power * p;
            z += a * p * r;
            p *= r2;
            power += 2.0;
        }
        Some((z, slope))
    }

    pub fn height(&self, r: f64) -> Option<f64> {
        self.height_and_slope(r).map(|h| h.0)
    }

    /// z over the plane point (x, y) and the normal there, its z positive;
    /// `bend` is added to the shape.
    fn above(&self, x: f64, y: f64, bend: Option<&Bend>) -> Option<(f64, DVec3)> {
        let r = x.hypot(y);
        let (mut z, slope) = self.height_and_slope(r)?;
        let (mut dx, mut dy) = if r > 0.0 {
            (slope * x / r, slope * y / r)
        } else {
            (0.0, 0.0)
        };
        if let Some(b) = bend {
            let (v, [bx, by]) = b.value_and_slope(x, y);
            z += v;
            dx += bx;
            dy += by;
        }
        Some((z, DVec3::new(-dx, -dy, 1.0)))
    }

    /// How far along `ray` it meets the surface, whose vertex is the origin
    /// and whose axis is z, and the unit normal there. Of two points the one
    /// nearer to the vertex counts. `None`: it passes by.
    pub fn meet(&self, ray: &Ray, bend: Option<&Bend>) -> Option<(f64, DVec3)> {
        let d = ray.along;
        if d.z.abs() < 1e-9 {
            return None;
        }
        // To the plane of the vertex, from there to the conic
        // (Welford, 4.3), then to the shape itself.
        let flat = -ray.at.z / d.z;
        let p = ray.to(flat);
        let c = self.curvature;
        let a = c * (1.0 + self.conic * d.z * d.z);
        let b = d.z - c * (p.x * d.x + p.y * d.y);
        let left = b * b - a * c * (p.x * p.x + p.y * p.y);
        let plain = !self.has_terms() && bend.is_none();
        if left < 0.0 && plain {
            return None;
        }
        let root = left.max(0.0).sqrt();
        let by = b + if b < 0.0 { -root } else { root };
        let mut t = c * (p.x * p.x + p.y * p.y) / by;
        if !t.is_finite() {
            t = 0.0;
        }
        for _ in 0..STEPS {
            let q = p + d * t;
            let (z, n) = self.above(q.x, q.y, bend)?;
            let off = q.z - z;
            let along = d.dot(n);
            if along.abs() < 1e-12 {
                return None;
            }
            t -= off / along;
            if off.abs() < NEAR {
                let q = p + d * t;
                let (_, n) = self.above(q.x, q.y, bend)?;
                return Some((flat + t, n.normalize()));
            }
        }
        None
    }

    /// The even shape nearest to points `(r, z)` of a face, and how far the
    /// worst of them lies from it. A sphere or a conic when one fits as well
    /// as the points are exact.
    pub fn through(points: &[[f64; 2]]) -> Option<(Profile, f64)> {
        let far = points
            .iter()
            .map(|p| p[0].abs())
            .fold(0.0, kangal_field::larger);
        let finite = points.iter().flatten().all(|v| v.is_finite());
        if !finite || far <= 0.0 || points.len() < 3 {
            return None;
        }
        let worst = |p: &Profile| {
            let off = |q: &[f64; 2]| p.height(q[0]).map_or(f64::INFINITY, |z| (z - q[1]).abs());
            // What is no number fits nowhere.
            let off = |q: &[f64; 2]| {
                Some(off(q))
                    .filter(|v| !v.is_nan())
                    .unwrap_or(f64::INFINITY)
            };
            points.iter().map(off).fold(0.0, f64::max)
        };
        let exact = 1e-9 * far.max(1.0);
        let deep = points
            .iter()
            .map(|p| p[1].abs())
            .fold(0.0, kangal_field::larger);
        if deep <= exact {
            return Some((Profile::plane(), deep));
        }
        // The conic with this vertex: r² = 2R·z − (1 + k)·z².
        let rows: Vec<_> = points.iter().map(|[_, z]| vec![2.0 * z, -z * z]).collect();
        let squares: Vec<_> = points.iter().map(|[r, _]| r * r).collect();
        let conic = crate::least::fit(&rows, &squares);
        if let Some(found) = conic.filter(|x| x[0] != 0.0) {
            let mut own = Profile::conic(found[0], found[1] - 1.0);
            // Rounding of a sphere is no conic.
            let round = Profile::sphere(found[0]);
            if worst(&round) <= exact {
                own = round;
            }
            let off = worst(&own);
            if off <= exact {
                return Some((own, off));
            }
        }
        // Even powers in parts of the rim, then those above the sphere.
        let most = 8.min(points.len() / 2).max(1);
        let power = |r: f64, k: usize| (r / far).powi(2 * k as i32);
        let row = |p: &[f64; 2]| (1..=most).map(|k| power(p[0], k)).collect();
        let rows: Vec<Vec<f64>> = points.iter().map(row).collect();
        let heights: Vec<f64> = points.iter().map(|p| p[1]).collect();
        let first = crate::least::fit(&rows, &heights)?[0];
        let sphere = Profile {
            curvature: 2.0 * first / (far * far),
            ..Profile::default()
        };
        if most == 1 {
            let off = worst(&sphere);
            return Some((sphere, off));
        }
        let rest: Option<Vec<f64>> = points
            .iter()
            .map(|p| Some(p[1] - sphere.height(p[0])?))
            .collect();
        let row = |p: &[f64; 2]| (2..=most).map(|k| power(p[0], k)).collect();
        let rows: Vec<Vec<f64>> = points.iter().map(row).collect();
        let terms = crate::least::fit(&rows, &rest?)?;
        let own = (4..).step_by(2).zip(&terms);
        let made = Profile {
            terms: own.map(|(k, a)| a / far.powi(k)).collect(),
            ..sphere
        };
        let off = worst(&made);
        Some((made, off))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ray(x: f64, y: f64, along: DVec3) -> Ray {
        Ray::new(DVec3::new(x, y, -30.0), along)
    }

    #[test]
    fn a_ray_meets_a_sphere_where_geometry_says() {
        let p = Profile::sphere(50.0);
        let (t, n) = p.meet(&ray(10.0, 0.0, DVec3::Z), None).unwrap();
        let z = 50.0 - (2500.0f64 - 100.0).sqrt();
        assert!((t - 30.0 - z).abs() < 1e-12);
        // The normal runs through the centre.
        let hit = DVec3::new(10.0, 0.0, z);
        let to_centre = (DVec3::new(0.0, 0.0, 50.0) - hit).normalize();
        assert!((n - to_centre).length() < 1e-12);
        assert!(p.meet(&ray(51.0, 0.0, DVec3::Z), None).is_none());
    }

    #[test]
    fn slanted_rays_end_on_conics_and_aspheres() {
        let shapes = [
            Profile::conic(-40.0, -1.0),
            Profile::conic(30.0, -2.5),
            Profile {
                terms: vec![2e-6, -3e-9],
                ..Profile::conic(35.0, 0.4)
            },
            Profile {
                terms: vec![1e-5],
                ..Profile::plane()
            },
        ];
        for p in shapes {
            let r = ray(3.0, -8.0, DVec3::new(0.12, 0.2, 1.0));
            let (t, n) = p.meet(&r, None).unwrap();
            let q = r.to(t);
            let away = q.x.hypot(q.y);
            let (z, slope) = p.height_and_slope(away).unwrap();
            assert!((q.z - z).abs() < 1e-9, "{p:?}");
            assert!((n.x.hypot(n.y) / n.z - slope.abs()).abs() < 1e-9);
        }
    }

    #[test]
    fn a_bent_plane_is_met_on_its_bend() {
        // z = 0.01·x + 0.02·y over a face of radius 1.
        let bend = Bend::new(1.0, vec![0.0, 0.01, 0.02]).unwrap();
        let (t, n) = Profile::plane()
            .meet(&ray(2.0, 3.0, DVec3::Z), Some(&bend))
            .unwrap();
        assert!((t - 30.0 - 0.08).abs() < 1e-12);
        assert!((n.x / n.z + 0.01).abs() < 1e-12);
    }

    /// The points of a face give its shape back, whichever sort it is.
    #[test]
    fn a_shape_is_read_from_points() {
        let points = |p: &Profile| -> Vec<[f64; 2]> {
            let at = |i: i32| f64::from(i) * 0.5;
            (0..=24)
                .map(|i| [at(i), p.height(at(i)).unwrap()])
                .collect()
        };
        for p in [
            Profile::plane(),
            Profile::sphere(-62.0),
            Profile::conic(24.0, -0.7),
        ] {
            let (found, off) = Profile::through(&points(&p)).unwrap();
            assert!(off < 1e-8 && !found.has_terms(), "{off}");
            assert!((found.curvature - p.curvature).abs() < 1e-10);
            assert!((found.conic - p.conic).abs() < 1e-5);
        }
        let aspheric = Profile {
            terms: vec![4e-6, -2e-8],
            ..Profile::sphere(33.0)
        };
        let (found, off) = Profile::through(&points(&aspheric)).unwrap();
        assert!(off < 1e-8, "{off}");
        assert!((found.curvature - aspheric.curvature).abs() < 1e-9);
        assert!((found.fourth() - 4e-6).abs() < 1e-9);
    }
}
