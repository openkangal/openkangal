// SPDX-License-Identifier: AGPL-3.0-or-later
//! The first parameters of scattered points: their places in the smallest
//! rectangle of the plane they look away from.

use glam::{DVec2, DVec3};

/// The points keep this far from the border of the parameters.
const MARGIN: f64 = 0.03;
/// Directions of the rectangle that are tried over a quarter turn.
const TURNS: usize = 90;

/// Where scattered points lie on a plane.
#[derive(Clone, Debug, PartialEq)]
pub struct FlatMap {
    /// In `0..1`, the first along the longer side.
    pub params: Vec<DVec2>,
    /// The sides of the rectangle over all of `0..1`.
    pub sides: DVec2,
    /// The way the plane looks.
    pub normal: DVec3,
}

impl FlatMap {
    /// The map of `points` whose surface looks along `normals`. `None` when it
    /// turns by 60 degrees or more from the middle direction: the plane would
    /// then hold parts of it over each other or too close together.
    pub fn new(points: &[DVec3], normals: &[DVec3]) -> Option<FlatMap> {
        let normal = normals.iter().sum::<DVec3>().try_normalize()?;
        if points.len() != normals.len() || normals.iter().any(|n| n.dot(normal) < 0.5) {
            return None;
        }
        let (x, y) = normal.any_orthonormal_pair();
        // Right-handed with the normal, so the patch looks the same way.
        let y = if x.cross(y).dot(normal) < 0.0 { -y } else { y };
        let flat: Vec<DVec2> = (points.iter())
            .map(|p| DVec2::new(p.dot(x), p.dot(y)))
            .collect();
        let boxed = |turn: usize| {
            let a = turn as f64 / TURNS as f64 * std::f64::consts::FRAC_PI_2;
            let along = DVec2::from_angle(a);
            let turned = |p: &DVec2| DVec2::new(p.dot(along), p.dot(along.perp()));
            let ends = (DVec2::INFINITY, DVec2::NEG_INFINITY);
            let ends = flat.iter().fold(ends, |(lo, hi), p| {
                let p = turned(p);
                (lo.min(p), hi.max(p))
            });
            (along, ends.0, ends.1 - ends.0)
        };
        let area = |b: &(DVec2, DVec2, DVec2)| b.2.x * b.2.y;
        let (mut along, lo, mut size) = (0..TURNS)
            .map(boxed)
            .min_by(|a, b| area(a).total_cmp(&area(b)))?;
        if !(size.x.is_normal() && size.y.is_normal()) {
            return None;
        }
        // The corner the parameters start from.
        let mut corner = lo.x * along + lo.y * along.perp();
        if size.y > size.x {
            corner += size.x * along;
            along = along.perp();
            size = DVec2::new(size.y, size.x);
        }
        let place = |p: &DVec2| {
            let d = *p - corner;
            let at = DVec2::new(d.dot(along), d.dot(along.perp())) / size;
            DVec2::splat(MARGIN) + (1.0 - 2.0 * MARGIN) * at
        };
        Some(FlatMap {
            params: flat.iter().map(place).collect(),
            sides: size / (1.0 - 2.0 * MARGIN),
            normal,
        })
    }
}
