// SPDX-License-Identifier: AGPL-3.0-or-later
//! The laws of refraction and reflection for directions in space
//! (W. Welford, Aberrations of Optical Systems, 4.4; M. Born, E. Wolf,
//! Principles of Optics, 3.2.2).

use glam::DVec3;

/// `along` after a mirror with the normal `normal`.
pub fn mirrored(along: DVec3, normal: DVec3) -> DVec3 {
    along - normal * (2.0 * along.dot(normal))
}

/// `along` after passing from index `n1` to `n2`; `normal` may point to
/// either side. `None`: all of the light is reflected.
pub fn refracted(along: DVec3, normal: DVec3, n1: f64, n2: f64) -> Option<DVec3> {
    unevenly(along, normal, n1, n2, DVec3::ZERO)
}

/// The same where the way through the glass gets longer along the surface:
/// `rise` is how fast the path n·s grows from place to place. The part of
/// n·`along` in the surface changes by just that (Born and Wolf, 3.1.2: a ray
/// follows the slope of the path).
pub fn unevenly(along: DVec3, normal: DVec3, n1: f64, n2: f64, rise: DVec3) -> Option<DVec3> {
    let normal = if along.dot(normal) < 0.0 {
        -normal
    } else {
        normal
    };
    let flat = |v: DVec3| v - normal * v.dot(normal);
    let within = (flat(along) * n1 + flat(rise)) / n2;
    let left = 1.0 - within.length_squared();
    (left > 0.0).then(|| (within + normal * left.sqrt()).normalize())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refraction_keeps_n_sine_and_the_plane() {
        let (s, c) = 40f64.to_radians().sin_cos();
        let along = DVec3::new(s, 0.0, c);
        let out = refracted(along, DVec3::NEG_Z, 1.0, 1.5).unwrap();
        assert!((1.5 * out.x - s).abs() < 1e-15);
        assert_eq!(out.y, 0.0);
        assert!(out.z > 0.0 && (out.length() - 1.0).abs() < 1e-15);
        // And back the way it came.
        let back = refracted(-out, DVec3::Z, 1.5, 1.0).unwrap();
        assert!((back + along).length() < 1e-15);
    }

    #[test]
    fn beyond_the_critical_angle_nothing_passes() {
        let critical = (1.0f64 / 1.5).asin();
        let at = |a: f64| DVec3::new(a.sin(), 0.0, a.cos());
        assert!(refracted(at(critical - 1e-6), DVec3::Z, 1.5, 1.0).is_some());
        assert!(refracted(at(critical + 1e-6), DVec3::Z, 1.5, 1.0).is_none());
    }

    #[test]
    fn a_mirror_turns_only_the_part_across_it() {
        let out = mirrored(DVec3::new(0.6, 0.0, 0.8), DVec3::NEG_Z);
        assert!((out - DVec3::new(0.6, 0.0, -0.8)).length() < 1e-15);
    }

    #[test]
    fn a_growing_path_bends_a_ray_like_a_prism() {
        // A thin wedge of angle a in air bends by (n - 1)·a.
        let rise = DVec3::X * (0.5 * 0.001);
        let out = unevenly(DVec3::Z, DVec3::Z, 1.0, 1.0, rise).unwrap();
        assert!((out.x - 0.0005).abs() < 1e-15);
    }
}
