// SPDX-License-Identifier: AGPL-3.0-or-later
//! What lies between a contour as the net sees it, straight across each of its
//! triangles, and the contour itself with its corners and bends.

use super::cover::Corner;
use glam::DVec3;

fn nearest(row: &[Corner], p: DVec3) -> Corner {
    let away = |c: &Corner| c.point.distance_squared(p);
    let near = (row.iter().copied()).min_by(|a, b| away(a).total_cmp(&away(b)));
    near.expect("a contour has points")
}

/// Triangles between the closed row `net` and the closed row `own` that runs
/// the same way. Those beyond the net run as its triangles do, those within it
/// the other way, so together with them they cover what `own` goes round.
pub(super) fn between(net: &[Corner], own: &[DVec3]) -> Vec<[Corner; 3]> {
    if net.is_empty() || own.is_empty() {
        return Vec::new();
    }
    // Normals and heights change little over a triangle of the net.
    let own: Vec<Corner> = (own.iter())
        .map(|p| Corner {
            point: *p,
            ..nearest(net, *p)
        })
        .collect();
    let away = |k: &usize| own[*k].point.distance_squared(net[0].point);
    let first = (0..own.len()).min_by(|a, b| away(a).total_cmp(&away(b)));
    let first = first.unwrap_or(0);
    let a = |i: usize| net[i % net.len()];
    let b = |j: usize| own[(first + j) % own.len()];
    let (mut i, mut j) = (0, 0);
    let mut out = Vec::with_capacity(net.len() + own.len());
    while i < net.len() || j < own.len() {
        let on_net = a(i + 1).point.distance_squared(b(j).point);
        let on_own = a(i).point.distance_squared(b(j + 1).point);
        if j == own.len() || (i < net.len() && on_net <= on_own) {
            // Within a step of the net: to its right is what it lacks.
            out.push([a(i + 1), a(i), b(j)]);
            i += 1;
        } else {
            out.push([a(i), b(j), b(j + 1)]);
            j += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(points: &[[f64; 2]]) -> Vec<Corner> {
        let one = |p: &[f64; 2]| Corner {
            point: DVec3::new(p[0], p[1], 0.0),
            normal: DVec3::Z,
            height: 1.0,
        };
        points.iter().map(one).collect()
    }

    fn area(cells: &[[Corner; 3]]) -> f64 {
        let one = |[a, b, c]: &[Corner; 3]| {
            0.5 * (b.point - a.point).cross(c.point - a.point).dot(DVec3::Z)
        };
        cells.iter().map(one).sum()
    }

    /// A square of 10 whose corners the net cuts by 1: 98 of 100, and a hole of
    /// the same kind, where the net covers too much.
    #[test]
    fn cut_corners_are_added() {
        let mut net = vec![
            [1.0, 0.0],
            [9.0, 0.0],
            [10.0, 1.0],
            [10.0, 9.0],
            [9.0, 10.0],
            [1.0, 10.0],
            [0.0, 9.0],
            [0.0, 1.0],
        ];
        let mut own = [[10.0, 0.0], [10.0, 10.0], [0.0, 10.0], [0.0, 0.0]];
        for sign in [1.0, -1.0] {
            let to: Vec<DVec3> = row(&own).iter().map(|c| c.point).collect();
            let got = area(&between(&row(&net), &to));
            assert!((got - sign * 2.0).abs() < 1e-12, "{got}");
            net.reverse();
            own.reverse();
        }
        let same: Vec<DVec3> = row(&net).iter().map(|c| c.point).collect();
        assert!(area(&between(&row(&net), &same)).abs() < 1e-12);
    }
}
