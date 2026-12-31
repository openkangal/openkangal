// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a best fit begins without picks: the middles on each other and the
//! main directions along each other, in every way that is no mirror.

use super::pairs::spread;
use super::Pose;
use glam::{DMat3, DVec3};

/// Extents this near to each other do not tell two directions apart.
const ALIKE: f64 = 0.05;

struct Main {
    middle: DVec3,
    /// The columns are the directions, right-handed.
    axes: DMat3,
    /// Along two of them it extends alike.
    is_alike: bool,
}

fn main(points: &[DVec3]) -> Option<Main> {
    let middle = points.iter().sum::<DVec3>() / points.len().max(1) as f64;
    let (values, axes) = spread(points.iter().map(|p| *p - middle));
    let extent = values.map(|v| v.max(0.0).sqrt());
    if !extent[2].is_normal() {
        return None;
    }
    let alike = |a: f64, b: f64| (b - a) < ALIKE * extent[2];
    Some(Main {
        middle,
        axes: DMat3::from_cols(axes[0], axes[1], axes[0].cross(axes[1])),
        is_alike: alike(extent[0], extent[1]) || alike(extent[1], extent[2]),
    })
}

/// The 24 turns that take a cube onto itself; the first four turn no axis onto
/// another.
fn cube() -> Vec<DMat3> {
    let axes = [DVec3::X, DVec3::Y, DVec3::Z];
    let mut out = Vec::with_capacity(24);
    for (i, j) in [(0, 1), (0, 2), (1, 0), (1, 2), (2, 0), (2, 1)] {
        for (a, b) in [(1.0, 1.0), (1.0, -1.0), (-1.0, 1.0), (-1.0, -1.0)] {
            let (x, y) = (a * axes[i], b * axes[j]);
            out.push(DMat3::from_cols(x, y, x.cross(y)));
        }
    }
    out
}

/// The motions to try for `points` onto `target`, both spread evenly over their
/// surfaces. The first leaves the points where they lie.
pub(super) fn starts(points: &[DVec3], target: &[DVec3]) -> Vec<Pose> {
    let mut out = vec![Pose::default()];
    let (Some(a), Some(b)) = (main(points), main(target)) else {
        return out;
    };
    let ways = cube();
    let count = if a.is_alike || b.is_alike { 24 } else { 4 };
    out.extend(ways[..count].iter().map(|way| {
        let turn = b.axes * *way * a.axes.transpose();
        Pose {
            turn,
            shift: b.middle - turn * a.middle,
        }
    }));
    out
}
