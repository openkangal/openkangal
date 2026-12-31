// SPDX-License-Identifier: AGPL-3.0-or-later
//! Ways through space in a picture, such as rays of light
//! (docs/design/optics.md, "Pictures"): each a thin rod in its colour, with
//! every corner where it is.

use super::scene::Scene;
use super::Solved;
use crate::analysis_fields::Step;
use glam::DVec3;

/// Half the width of a rod, in the size of the bodies.
const WIDE: f64 = 0.0012;

/// Adds the ways of `step`.
pub(super) fn add(scene: &mut Scene, solved: &Solved, step: &Step) {
    if step.ways.is_empty() {
        return;
    }
    let (low, high) = solved.fields.skin.bounds();
    let wide = WIDE * low.distance(high);
    for way in &step.ways {
        for ends in way.points.windows(2) {
            scene.add_solid(&rod(ends[0], ends[1], wide), DVec3::ZERO, way.colour);
        }
    }
}

/// A rod of three sides, open at its ends.
fn rod(from: DVec3, to: DVec3, wide: f64) -> Vec<[DVec3; 3]> {
    let Some(along) = (to - from).try_normalize() else {
        return Vec::new();
    };
    let (u, v) = along.any_orthonormal_pair();
    let corner = |k: usize| {
        let (s, c) = (k as f64 * std::f64::consts::TAU / 3.0).sin_cos();
        wide * (c * u + s * v)
    };
    let side = |k: usize| {
        let (a, b) = (corner(k), corner((k + 1) % 3));
        [[from + a, from + b, to + b], [from + a, to + b, to + a]]
    };
    (0..3).flat_map(side).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rod_goes_from_end_to_end_with_its_sides_out() {
        let tiles = rod(DVec3::ZERO, 4.0 * DVec3::X, 0.5);
        assert_eq!(tiles.len(), 6);
        for [a, b, c] in &tiles {
            let out = (*b - *a).cross(*c - *a);
            let middle = (*a + *b + *c) / 3.0;
            assert!(out.dot(DVec3::new(0.0, middle.y, middle.z)) > 0.0);
        }
        let far = tiles
            .iter()
            .flatten()
            .map(|p| p.x)
            .fold(0.0, kangal_field::larger);
        assert_eq!(far, 4.0);
        assert!(rod(DVec3::X, DVec3::X, 0.5).is_empty());
    }
}
