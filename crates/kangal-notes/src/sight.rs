// SPDX-License-Identifier: AGPL-3.0-or-later
//! The plane a note is written in and which way it reads from where one
//! looks (docs/design/part-notes.md, "Planes").

use crate::NotePlane;
use glam::DVec3;

/// Of the planes `normals`, the one most square to the sight `to_eye` that
/// holds `along`, the direction a size is measured in. The first of equal
/// ones.
pub fn plane_for(normals: &[DVec3], along: Option<DVec3>, to_eye: DVec3) -> Option<usize> {
    let holds = |n: DVec3| along.is_none_or(|d| n.dot(d).abs() < 1e-6);
    let mut best: Option<(usize, f64)> = None;
    for (i, n) in normals.iter().enumerate().filter(|(_, n)| holds(**n)) {
        let faces = n.dot(to_eye).abs();
        if best.is_none_or(|(_, b)| faces > b + 1e-9) {
            best = Some((i, faces));
        }
    }
    best.map(|(i, _)| i)
}

/// Does the eye in direction `to_eye` look at the plane `normal`, not along
/// it: is it nearer to square than to level?
pub fn faces(normal: DVec3, to_eye: DVec3) -> bool {
    normal.dot(to_eye).abs() > std::f64::consts::FRAC_1_SQRT_2 - 1e-9
}

/// The reading direction and the up of letters in `plane` for an eye in
/// direction `to_eye` with `right` to the right of the picture: never
/// mirrored and never upside down.
pub fn readable(plane: &NotePlane, to_eye: DVec3, right: DVec3) -> (DVec3, DVec3) {
    let (mut x, mut y) = (plane.x(), plane.y());
    if x.cross(y).dot(to_eye) < 0.0 {
        y = -y;
    }
    if x.dot(right) < 0.0 {
        (x, y) = (-x, -y);
    }
    (x, y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_plane_most_square_to_the_sight_is_taken() {
        // xy, yz and zx.
        let normals = [DVec3::Z, DVec3::X, DVec3::Y];
        let sight = DVec3::new(0.3, -0.4, 0.866);
        assert_eq!(plane_for(&normals, Some(DVec3::X), sight), Some(0));
        assert_eq!(plane_for(&normals, Some(DVec3::Z), sight), Some(2));
        assert_eq!(plane_for(&normals, None, sight), Some(0));
        assert_eq!(plane_for(&normals, Some(DVec3::ONE), sight), None);
    }

    #[test]
    fn a_plane_is_looked_at_up_to_half_a_right_angle() {
        let turned = |degrees: f64| {
            let (sin, cos) = degrees.to_radians().sin_cos();
            DVec3::new(sin, 0.0, cos)
        };
        assert!(faces(DVec3::Z, turned(0.0)) && faces(DVec3::Z, turned(44.0)));
        assert!(faces(DVec3::Z, turned(180.0)));
        assert!(!faces(DVec3::Z, turned(46.0)) && !faces(DVec3::Z, DVec3::X));
    }

    #[test]
    fn letters_are_never_mirrored() {
        let plane = NotePlane::new(1, "xy", DVec3::ZERO, DVec3::X, DVec3::Y);
        let v = DVec3::new;
        for (eye, right) in [
            (DVec3::Z, DVec3::X),
            (DVec3::Z, -DVec3::X),
            (-DVec3::Z, DVec3::X),
            (-DVec3::Z, -DVec3::X),
            (v(0.3, -0.4, 0.866), v(0.8, 0.6, 0.0)),
        ] {
            let (x, y) = readable(&plane, eye, right);
            assert!(x.dot(right) >= 0.0, "{eye} {right}");
            assert!(x.cross(y).dot(eye) > 0.0, "{eye} {right}");
        }
    }
}
