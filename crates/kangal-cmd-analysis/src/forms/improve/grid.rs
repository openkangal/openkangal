// SPDX-License-Identifier: AGPL-3.0-or-later
//! The movement of the faces as a field on voxels, which is what goes into the
//! part (docs/design/improve-shape.md, "Into the part").

use glam::DVec3;
use kangal_generate::MovingSurface;
use kangal_kernel::triangle::closest_on_triangle;
use kangal_voxel::Dense;

/// A triangle of the faces as they were, with the way each corner went, mm
/// outward.
pub(super) type Moved = ([DVec3; 3], [f64; 3]);

/// The way at the place `q` of the triangle.
fn way_at(q: DVec3, ([a, b, c], ways): &Moved) -> f64 {
    let normal = (*b - *a).cross(*c - *a);
    let whole = normal.length_squared();
    if whole == 0.0 {
        return ways[0];
    }
    let of = |u: DVec3, v: DVec3| (u - q).cross(v - q).dot(normal) / whole;
    of(*b, *c) * ways[0] + of(*c, *a) * ways[1] + of(*a, *b) * ways[2]
}

/// What the ways of `skin` add to the distance of the solid: 0 where nothing
/// moves and far from the faces.
pub(super) fn change(surface: &MovingSurface, skin: &[Moved], farthest: f64) -> Dense<f32> {
    let frame = *surface.distance.frame();
    let band = 2.0 * farthest + 4.0 * frame.cell;
    // The nearest place of the faces: how far, and the way there.
    let mut near = vec![(f64::INFINITY, 0.0); frame.len()];
    for t in skin {
        let (lo, hi) = (t.0.iter()).fold((t.0[0], t.0[0]), |(lo, hi), p| (lo.min(*p), hi.max(*p)));
        let at = |p: DVec3| frame.local(p).to_array();
        let (lo, hi) = (at(lo - band), at(hi + band));
        let [xs, ys, zs] = [0, 1, 2].map(|k| {
            let end = (hi[k].ceil().max(0.0) as usize + 1).min(frame.dims[k]);
            (lo[k].floor().max(0.0) as usize).min(end)..end
        });
        for z in zs {
            for y in ys.clone() {
                for x in xs.clone() {
                    let i = frame.index([x, y, z]);
                    let p = frame.centre([x, y, z]);
                    let q = closest_on_triangle(p, t.0);
                    let far = p.distance_squared(q);
                    if far < near[i].0 {
                        near[i] = (far, way_at(q, t));
                    }
                }
            }
        }
    }
    let both = surface.distance.values().iter();
    let both = both.zip(surface.within.values()).zip(near);
    let values = both.map(|((own, within), (far, way))| {
        let (own, within) = (f64::from(*own), f64::from(*within));
        // Fades out before the band ends, where no surface comes any more.
        let part = ((band - far.sqrt()) / (0.5 * band)).clamp(0.0, 1.0);
        ((own - part * way).max(within) - own.max(within)) as f32
    });
    Dense::new(frame, values.collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_way_is_read_between_the_corners() {
        let t = (
            [DVec3::ZERO, DVec3::X * 2.0, DVec3::Y * 2.0],
            [1.0, 3.0, 5.0],
        );
        assert!((way_at(DVec3::ZERO, &t) - 1.0).abs() < 1e-12);
        assert!((way_at(DVec3::X, &t) - 2.0).abs() < 1e-12);
        assert!((way_at(DVec3::new(1.0, 1.0, 0.0), &t) - 4.0).abs() < 1e-12);
    }
}
