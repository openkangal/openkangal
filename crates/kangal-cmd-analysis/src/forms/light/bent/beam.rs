// SPDX-License-Identifier: AGPL-3.0-or-later
//! The beam about the base ray, and its spots.

use super::super::given::Placed;
use crate::build::Shape;
use glam::{DVec2, DVec3};
use kangal_optics::lens::even_places;
use kangal_optics::path::{frame, BentPath, Light};
use kangal_optics::surface::Ray;

/// Where the light comes from, seen against the light.
const FROM: [&str; 5] = ["the middle", "above", "below", "the left", "the right"];

pub(super) struct Beam {
    base: Ray,
    /// mm.
    radius: f64,
    /// Of the object before the first face; infinite: far away.
    pub(super) distance: f64,
    /// To the edge of the picture.
    field: f64,
}

/// A ray behind the path: its place and slope across the base ray, in the
/// plane through the last place of that one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct End {
    pub(super) at: DVec2,
    pub(super) slope: DVec2,
    pub(super) light: f64,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Ends {
    pub(super) seen: Vec<End>,
    /// Rays that met the first face.
    pub(super) sent: usize,
}

impl Ends {
    /// The part of the light that came through.
    pub(super) fn through(&self) -> f64 {
        let light: f64 = self.seen.iter().map(|e| e.light).sum();
        light / self.sent.max(1) as f64
    }
}

/// The place of a spot, its radius (the root of the mean square) and its
/// farthest ray.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Spot {
    pub(super) at: DVec2,
    pub(super) radius: f64,
    pub(super) farthest: f64,
}

/// Of the rays `far` behind the last face; `None`: there are none.
pub(super) fn spot(ends: &[End], far: f64) -> Option<Spot> {
    let whole: f64 = ends.iter().map(|e| e.light).sum();
    if !(whole > 0.0) {
        return None;
    }
    let place = |e: &End| e.at + e.slope * far;
    let at = ends.iter().map(|e| place(e) * e.light).sum::<DVec2>() / whole;
    let square = |e: &End| place(e).distance_squared(at);
    let mean = ends.iter().map(|e| e.light * square(e)).sum::<f64>() / whole;
    let farthest = ends.iter().map(square).fold(f64::NEG_INFINITY, f64::max);
    Some(Spot {
        at,
        radius: mean.sqrt(),
        farthest: farthest.sqrt(),
    })
}

/// Where the spot is smallest; infinite: the light leaves even.
pub(super) fn sharpest(ends: &[End]) -> f64 {
    let count = ends.len().max(1) as f64;
    let at = ends.iter().map(|e| e.at).sum::<DVec2>() / count;
    let slope = ends.iter().map(|e| e.slope).sum::<DVec2>() / count;
    let along: f64 = ends.iter().map(|e| (e.at - at).dot(e.slope - slope)).sum();
    let square: f64 = ends
        .iter()
        .map(|e| (e.slope - slope).length_squared())
        .sum();
    if square > 0.0 {
        -along / square
    } else {
        f64::INFINITY
    }
}

/// `ray` seen across `base` where that one starts.
pub(super) fn across(ray: &Ray, base: &Ray) -> Option<(DVec2, DVec2)> {
    let ahead = ray.along.dot(base.along);
    if ahead < 1e-6 {
        return None;
    }
    let [level, up] = frame(base.along);
    let seen = |v: DVec3| DVec2::new(v.dot(level), v.dot(up));
    let at = ray.to((base.at - ray.at).dot(base.along) / ahead) - base.at;
    Some((seen(at), seen(ray.along) / ahead))
}

impl Beam {
    pub(super) fn of(light: &Placed, solid: &Shape, face: usize, base: &Ray) -> Beam {
        let own = solid.mesh.tris.iter().filter(|t| t.face as usize == face);
        // The farthest corner of the face, seen along the light.
        let far = own
            .flat_map(|t| t.p)
            .map(|p| (p - base.at).reject_from(base.along).length());
        let reach = far.fold(f64::NEG_INFINITY, f64::max);
        let s = &light.settings;
        let width = s.get("width");
        Beam {
            base: *base,
            radius: if width > 0.0 { 0.5 * width } else { reach },
            distance: match s.chosen("object") {
                "near" => s.get("distance"),
                _ => f64::INFINITY,
            },
            field: s.get("field"),
        }
    }

    /// The points of the object that are looked at.
    pub(super) fn from(&self) -> &'static [&'static str] {
        if self.field > 0.0 {
            &FROM
        } else {
            &FROM[..1]
        }
    }

    /// The middle ray of the light from point `k`; it goes through the place
    /// the base ray starts at.
    fn middle(&self, k: usize) -> Ray {
        let [level, up] = frame(self.base.along);
        // Light from above goes down.
        let aside = [DVec3::ZERO, -up, up, -level, level][k.min(4)];
        Ray::new(self.base.at, self.base.along + aside * self.field.tan())
    }

    /// The ray of point `k` through the place `p` of the beam, in its radii.
    pub(super) fn ray(&self, k: usize, p: [f64; 2]) -> Ray {
        let middle = self.middle(k);
        let [level, up] = frame(self.base.along);
        let at = self.base.at + (level * p[0] + up * p[1]) * self.radius;
        // From so far before that a face that leans is met by all.
        let back = 50.0 * self.radius + 1.0;
        if self.distance.is_finite() {
            let from = middle.at - middle.along * self.distance;
            let along = (at - from).normalize_or(middle.along);
            return Ray::new(at - along * back.min(0.999 * at.distance(from)), along);
        }
        Ray::new(at - middle.along * back, middle.along)
    }

    pub(super) fn rays(&self, k: usize, rings: usize) -> Vec<Ray> {
        let all = even_places(rings).into_iter();
        all.map(|p| self.ray(k, p)).collect()
    }

    /// The rays of point `k` behind `path`, seen across `after`, the end of
    /// its base ray.
    pub(super) fn ends(
        &self,
        k: usize,
        rings: usize,
        path: &BentPath,
        light: &Light,
        after: &Ray,
    ) -> Ends {
        let mut out = Ends::default();
        for ray in self.rays(k, rings) {
            let walk = path.trace(&ray, light, true);
            // What passes by the first face was never in the beam.
            if walk.as_ref().is_err_and(|e| e.face() == 0) {
                let met = path.faces[0].met(&ray);
                let on = met.is_some_and(|(_, p)| path.faces[0].rim.holds(p.truncate()));
                out.sent += usize::from(on);
                continue;
            }
            out.sent += 1;
            let Ok(walk) = walk else { continue };
            if let Some((at, slope)) = across(&walk.ends, after) {
                out.seen.push(End {
                    at,
                    slope,
                    light: walk.light,
                });
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn end(x: f64, slope: f64) -> End {
        End {
            at: DVec2::new(x, 0.0),
            slope: DVec2::new(slope, 0.0),
            light: 1.0,
        }
    }

    #[test]
    fn a_beam_that_gathers_is_sharpest_in_its_focus() {
        let ends = [end(1.0, -0.01), end(-1.0, 0.01), end(0.5, -0.005)];
        assert!((sharpest(&ends) - 100.0).abs() < 1e-9);
        let s = spot(&ends, 100.0).unwrap();
        assert!(s.radius < 1e-12 && s.at.length() < 1e-12);
        let s = spot(&ends[..2], 0.0).unwrap();
        assert_eq!((s.radius, s.farthest), (1.0, 1.0));
        assert!(sharpest(&[end(1.0, 0.0), end(0.0, 0.0)]).is_infinite());
        assert!(spot(&[], 1.0).is_none());
    }

    #[test]
    fn rays_from_a_near_point_go_apart() {
        let beam = Beam {
            base: Ray::new(DVec3::ZERO, DVec3::X),
            radius: 5.0,
            distance: 100.0,
            field: 0.1,
        };
        assert_eq!(beam.from().len(), 5);
        let ray = beam.ray(0, [0.0, 1.0]);
        assert!((ray.along.z / ray.along.x - 0.05).abs() < 1e-12);
        // All of one point come from there.
        let from = |p| {
            let ray = beam.ray(1, p);
            ray.to(-(ray.at.x + 100.0 * 0.1f64.cos()) / ray.along.x)
        };
        assert!(from([0.0, 1.0]).distance(from([1.0, 0.0])) < 1e-9);
        // Light from above goes down.
        assert!(beam.ray(1, [0.0, 0.0]).along.z < 0.0);
    }
}
