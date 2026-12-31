// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which bricks lie in a body: those whose middle does. Told for whole columns of bricks
//! by where a line through their middles crosses the skin.

use crate::PulseError;

/// A line that meets an edge of a triangle is moved aside by this part of a brick, a
/// little further each time.
const ASIDE: f64 = 1e-6;
const TRIES: usize = 8;

type Triangle = [[f64; 3]; 3];

/// Where a line along `z` through `(x, y)` crosses the triangle; `None` when it does not.
fn crosses(t: &Triangle, axes: [usize; 3], [x, y]: [f64; 2]) -> Option<f64> {
    let [a, b, c] = axes;
    let p = t.map(|p| [p[a] - x, p[b] - y]);
    // Twice the areas of the triangles the line makes with each side.
    let turn = |i: usize, j: usize| p[i][0] * p[j][1] - p[i][1] * p[j][0];
    let w = [turn(1, 2), turn(2, 0), turn(0, 1)];
    let inside = w.iter().all(|v| *v > 0.0) || w.iter().all(|v| *v < 0.0);
    let whole: f64 = w.iter().sum();
    inside.then(|| (0..3).map(|i| w[i] * t[i][c]).sum::<f64>() / whole)
}

/// For each brick between `lines` whether its middle lies within the closed skin
/// `triangles`; Z runs fastest, X slowest. The columns stand along `axis`.
pub fn inside(
    lines: &[Vec<f64>; 3],
    triangles: &[Triangle],
    axis: usize,
) -> Result<Vec<bool>, PulseError> {
    let n = [0, 1, 2].map(|a| lines[a].len().saturating_sub(1));
    let axes = [(axis + 1) % 3, (axis + 2) % 3, axis];
    let [a, b, c] = axes;
    let middle = |a: usize, i: usize| 0.5 * (lines[a][i] + lines[a][i + 1]);
    // The triangles over each column, by the box around them.
    let mut over: Vec<Vec<u32>> = vec![Vec::new(); n[a] * n[b]];
    let reach = |axis: usize, t: &Triangle| {
        let all = t.map(|p| p[axis]);
        let low = all.iter().copied().fold(f64::INFINITY, f64::min);
        let high = all.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let place = |v: f64| lines[axis].partition_point(|l| *l <= v);
        place(low).saturating_sub(1)..place(high).min(n[axis])
    };
    for (i, t) in triangles.iter().enumerate() {
        for p in reach(a, t) {
            for q in reach(b, t) {
                over[p * n[b] + q].push(i as u32);
            }
        }
    }
    let mut out = vec![false; n[0] * n[1] * n[2]];
    for p in 0..n[a] {
        for q in 0..n[b] {
            let own = &over[p * n[b] + q];
            if own.is_empty() {
                continue;
            }
            let size = [lines[a][p + 1] - lines[a][p], lines[b][q + 1] - lines[b][q]];
            let line = |k: usize| {
                let off = ASIDE * k as f64;
                let at = [
                    middle(a, p) + 0.618 * off * size[0],
                    middle(b, q) + off * size[1],
                ];
                let own = own.iter().map(|t| &triangles[*t as usize]);
                let mut all: Vec<f64> = own.filter_map(|t| crosses(t, axes, at)).collect();
                all.sort_by(f64::total_cmp);
                (all.len() % 2 == 0).then_some(all)
            };
            // The first try is aside too: middles often lie on a side of a triangle.
            let found = (1..=TRIES).find_map(line).ok_or(PulseError::Open)?;
            for k in 0..n[c] {
                let at = middle(c, k);
                let mut i = [0; 3];
                (i[a], i[b], i[c]) = (p, q, k);
                let before = found.partition_point(|z| *z < at);
                out[(i[0] * n[1] + i[1]) * n[2] + i[2]] = before % 2 == 1;
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The skin of a box, two triangles a side.
    fn skin(low: [f64; 3], high: [f64; 3]) -> Vec<Triangle> {
        let mut out = Vec::new();
        for axis in 0..3 {
            let [a, b] = [(axis + 1) % 3, (axis + 2) % 3];
            for at in [low[axis], high[axis]] {
                let corner = |u: f64, v: f64| {
                    let mut p = [0.0; 3];
                    (p[axis], p[a], p[b]) = (at, u, v);
                    p
                };
                let all = [
                    corner(low[a], low[b]),
                    corner(high[a], low[b]),
                    corner(high[a], high[b]),
                    corner(low[a], high[b]),
                ];
                out.push([all[0], all[1], all[2]]);
                out.push([all[0], all[2], all[3]]);
            }
        }
        out
    }

    #[test]
    fn a_box_holds_its_bricks_along_every_axis() {
        let line = |n: usize| (0..=n).map(|i| i as f64).collect::<Vec<f64>>();
        let lines = [line(6), line(7), line(8)];
        let t = skin([1.0, 2.0, 3.0], [4.0, 6.0, 5.0]);
        for axis in 0..3 {
            let own = inside(&lines, &t, axis).unwrap();
            assert_eq!(own.iter().filter(|v| **v).count(), 3 * 4 * 2);
            assert!(own[(7 + 2) * 8 + 3] && !own[2 * 8 + 3]);
        }
        let open = &t[..t.len() - 1];
        assert!((0..3).any(|a| inside(&lines, open, a) == Err(PulseError::Open)));
    }
}
