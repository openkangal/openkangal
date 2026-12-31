// SPDX-License-Identifier: AGPL-3.0-or-later
//! A wall that grains have worn: its corners go inwards by what was taken off
//! beside them (docs/design/bulk-grains-in-depth.md).

use super::Wall;
use glam::DVec3;

/// So often the way of the corners is corrected until the volume fits.
const ROUNDS: usize = 4;

/// `wall`, whose triangles look outwards, after this depth, m, was worn off
/// each of them. What is lost is the sum over the triangles.
pub fn worn_down(wall: &Wall, depth: &[f64]) -> Wall {
    let count = wall.points.len();
    let (mut lost, mut area, mut out) =
        (vec![0.0; count], vec![0.0; count], vec![DVec3::ZERO; count]);
    let mut whole = 0.0;
    for (t, corners) in wall.triangles.iter().enumerate() {
        let [a, b, c] = wall.corners(t);
        let own = 0.5 * (b - a).cross(c - a);
        let size = own.length();
        whole += size * depth[t];
        for n in corners {
            let n = *n as usize;
            lost[n] += size * depth[t] / 3.0;
            area[n] += size / 3.0;
            // Only sides that are worn say where a corner goes: the rim of a
            // worn face goes down with it.
            if depth[t] > 0.0 {
                out[n] += own * depth[t];
            }
        }
    }
    if whole <= 0.0 {
        return wall.clone();
    }
    let way: Vec<DVec3> = (0..count)
        .map(|n| -out[n].normalize_or_zero() * lost[n] / area[n].max(f64::MIN_POSITIVE))
        .collect();
    let moved = |times: f64| -> Wall {
        let points = wall.points.iter().zip(&way);
        Wall {
            points: points.map(|(p, w)| *p + *w * times).collect(),
            ..wall.clone()
        }
    };
    let mut times = 1.0;
    for _ in 0..ROUNDS {
        let gone = swept(wall, &moved(times));
        if gone <= 0.0 {
            break;
        }
        times *= whole / gone;
    }
    moved(times)
}

/// m³ between a skin and the same one moved inwards.
fn swept(before: &Wall, after: &Wall) -> f64 {
    let of = |t: usize| {
        let (p, q) = (before.corners(t), after.corners(t));
        let square = |c: [DVec3; 3]| 0.5 * (c[1] - c[0]).cross(c[2] - c[0]);
        let way = (0..3).map(|k| p[k] - q[k]).sum::<DVec3>() / 3.0;
        0.5 * (square(p) + square(q)).dot(way)
    };
    (0..before.triangles.len()).map(of).sum()
}

#[cfg(test)]
mod tests {
    use super::super::skin::tests::block;
    use super::*;
    use crate::walls::refined;

    /// The volume that is lost is what was worn off.
    #[test]
    fn a_block_loses_what_was_worn_off() {
        let mut wall = block(DVec3::ZERO, DVec3::new(0.2, 0.1, 0.05));
        (wall.points, wall.triangles, _) = refined(&wall.points, &wall.triangles, 0.01, 20_000);
        let depth: Vec<f64> = (0..wall.triangles.len())
            .map(|t| {
                let [a, b, c] = wall.corners(t);
                let is_top = [a, b, c].iter().all(|p| p.z > 0.0499);
                let x = (a.x + b.x + c.x) / 3.0;
                if is_top {
                    1e-3 * (1.0 - (x / 0.1 - 1.0).powi(2))
                } else {
                    0.0
                }
            })
            .collect();
        let area = |t: usize| {
            let [a, b, c] = wall.corners(t);
            0.5 * (b - a).cross(c - a).length()
        };
        let want: f64 = (0..depth.len()).map(|t| area(t) * depth[t]).sum();
        let own = worn_down(&wall, &depth);
        let lost = wall.volume().0 - own.volume().0;
        assert!((lost / want - 1.0).abs() < 0.01, "{lost:e} for {want:e}");
        let lowest = |x: f64| {
            let near = own.points.iter().filter(|p| (p.x - x).abs() < 6e-3);
            near.map(|p| p.z).filter(|z| *z > 0.04).fold(1.0, f64::min)
        };
        assert!(lowest(0.1) < lowest(0.02) - 3e-4);
        assert_eq!(
            worn_down(&wall, &vec![0.0; depth.len()]).points,
            wall.points
        );
    }
}
