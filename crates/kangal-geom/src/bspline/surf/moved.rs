// SPDX-License-Identifier: AGPL-3.0-or-later
//! A B-spline surface moved to another place (docs/design/transform.md): what
//! is worked out when a surface is made serves the moved one too. A bladed wheel has
//! hundreds of free-form faces, each with thousands of seeds for the
//! closest-point search; evaluating them again would take most of the time a
//! product needs to open.

use super::*;
use crate::transform::Transform;

impl BsplineSurface {
    /// The surface moved by `t` (see [`BsplineSurface::map`]; a mirror
    /// reverses `v`).
    pub fn transformed(&self, t: &Transform) -> Self {
        if t.is_mirror() {
            return self.map(|p| t.point(p), true);
        }
        let mut moved = BsplineSurface {
            points: self.points.iter().map(|&p| t.point(p)).collect(),
            cache: self.cache.moved(t),
            ..self.clone_definition()
        };
        moved.cache.digest = moved.definition_digest();
        moved
    }

    /// The definition without its points, and nothing derived from it.
    fn clone_definition(&self) -> Self {
        BsplineSurface {
            degree: self.degree,
            knots: self.knots.clone(),
            count: self.count,
            points: Vec::new(),
            weights: self.weights.clone(),
            periodic: self.periodic,
            cache: Cache::default(),
        }
    }
}

impl Cache {
    /// That of the surface moved by the motion `t`: lengths and parameters
    /// stay, and the seeds stay where they are (`near.rs`). The digest is the
    /// caller's to renew.
    fn moved(&self, t: &Transform) -> Cache {
        Cache {
            near: self.near.clone(),
            away: Some(near::Away::further(self.away, t)),
            cell: self.cell,
            min_radius: self.min_radius,
            bending: self.bending.clone(),
            display_radius: self.display_radius,
            digest: self.digest,
            speed: self.speed,
            extend: self.extend,
            past: self.past,
            sides: Default::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_moved_surface_is_the_one_made_at_its_new_place() {
        let ball = Surface::Sphere(crate::surface::Sphere {
            frame: Frame::WORLD,
            radius: 5.0,
        });
        let patch = BsplineSurface::from_surface(&ball, [0.0, 2.0], [-1.0, 1.2]).unwrap();
        let s = patch.surface;
        let t = Transform::rotation(DVec3::new(1.0, 2.0, 0.0), DVec3::new(1.0, 1.0, 3.0), 0.7)
            .unwrap()
            .then(&Transform::translation(DVec3::new(120.0, -4.0, 9.0)));
        let moved = s.transformed(&t);
        let made = s.map(|p| t.point(p), false);
        assert!(moved == made);
        assert_eq!(moved.digest(), made.digest());
        let (a, b) = (&moved.cache, &made.cache);
        assert!(Arc::ptr_eq(&a.near, &s.cache.near));
        assert_eq!((a.extend, a.past), (b.extend, b.past));
        assert_eq!(a.near.grid, b.near.grid);
        assert_eq!(a.near.seeds.len(), b.near.seeds.len());
        for (x, y) in moved.kept_places().iter().zip(made.kept_places().iter()) {
            assert!(x.0 == y.0 && x.1.distance(y.1) < 1e-9);
        }
        for (x, y) in a.near.groups.iter().zip(&b.near.groups) {
            assert!(a.here(x.0).distance(y.0) < 1e-9 && (x.1 - y.1).abs() < 1e-9);
        }
        // Moved on, the way back is that of both motions.
        let on = moved.transformed(&t);
        let twice = t.point(t.point(DVec3::new(3.0, 3.5, 1.0)));
        let home = on.cache.home(twice);
        assert!(home.distance(DVec3::new(3.0, 3.5, 1.0)) < 1e-9);
        for (x, y) in [
            (a.cell, b.cell),
            (a.min_radius, b.min_radius),
            (a.display_radius, b.display_radius),
            (a.speed[0], b.speed[0]),
            (a.speed[1], b.speed[1]),
        ] {
            assert!((x - y).abs() < 1e-8 * y.abs(), "{x} {y}");
        }
        let p = t.point(DVec3::new(3.0, 3.5, 1.0));
        assert!(moved.project(p).distance(made.project(p)) < 1e-9);
    }
}
