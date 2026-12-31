// SPDX-License-Identifier: AGPL-3.0-or-later
//! Points spread with a wanted distance: the corners and middles of cells
//! that are halved until they are small enough (a graded body-centred grid).

use glam::DVec3;

/// A cell is halved while it is larger than this many times the size: the
/// middles and corners of cells of size 1 are 0.87 apart.
const HALVED: f64 = 1.15;
/// Most halvings: a millionth of the box.
const LEVELS: u32 = 20;

/// Points in the box `lo..hi`, along the `axes` only; the other coordinates
/// are those of `lo`.
pub(super) fn spread(
    lo: DVec3,
    hi: DVec3,
    axes: &[usize],
    size: &dyn Fn(DVec3) -> f64,
) -> Vec<DVec3> {
    let whole = axes.iter().map(|k| hi[*k] - lo[*k]).fold(0.0, f64::max);
    if whole <= 0.0 {
        return vec![lo];
    }
    let steps = |cell: [i64; 3], unit: f64| {
        let mut p = lo;
        for k in axes {
            let middle = 0.5 * (lo[*k] + hi[*k]);
            p[*k] = middle + cell[*k] as f64 * unit;
        }
        p
    };
    // Places are counted in halves of the smallest cell, from the middle.
    let unit = whole / f64::from(1u32 << (LEVELS + 1));
    let ways: Vec<[i64; 3]> = (0..1usize << axes.len())
        .map(|bits| {
            let mut w = [0; 3];
            for (n, k) in axes.iter().enumerate() {
                w[*k] = if bits >> n & 1 == 1 { 1 } else { -1 };
            }
            w
        })
        .collect();
    let mut found: Vec<[i64; 3]> = Vec::new();
    let mut cells = vec![[0i64; 3]];
    for level in 0..=LEVELS {
        let half = 1i64 << (LEVELS - level);
        let edge = whole / f64::from(1u32 << level);
        let mut next = Vec::new();
        for c in cells {
            let shifted = |by: i64| {
                ways.iter()
                    .map(move |w| [0, 1, 2].map(|k| c[k] + by * w[k]))
            };
            // Cells that lie wholly outside a flat box are not looked at.
            let outside = axes.iter().any(|k| {
                let p = steps(c, unit)[*k];
                p + 0.5 * edge < lo[*k] || p - 0.5 * edge > hi[*k]
            });
            if outside {
                continue;
            }
            if level < LEVELS && edge > HALVED * size(steps(c, unit)) {
                next.extend(shifted(half / 2));
            } else {
                found.push(c);
                found.extend(shifted(half));
            }
        }
        cells = next;
    }
    found.sort_unstable();
    found.dedup();
    let within = |p: &DVec3| axes.iter().all(|k| p[*k] >= lo[*k] && p[*k] <= hi[*k]);
    found
        .into_iter()
        .map(|c| steps(c, unit))
        .filter(within)
        .collect()
}

/// Parameters from 0 to 1 along a line of `length`, spaced by the size.
pub(super) fn along(
    length: f64,
    at: &dyn Fn(f64) -> DVec3,
    size: &dyn Fn(DVec3) -> f64,
) -> Vec<f64> {
    const STEPS: usize = 200;
    let part = |i: usize| i as f64 / STEPS as f64;
    let mut sum = vec![0.0];
    for i in 0..STEPS {
        let h = size(at(0.5 * (part(i) + part(i + 1))));
        sum.push(sum[i] + length / STEPS as f64 / h);
    }
    let count = sum[STEPS].round().max(1.0) as usize;
    let mut out = vec![0.0];
    let mut i = 0;
    for n in 1..count {
        let wanted = sum[STEPS] * n as f64 / count as f64;
        while i + 1 < STEPS && sum[i + 1] < wanted {
            i += 1;
        }
        out.push(part(i) + (wanted - sum[i]) / (sum[i + 1] - sum[i]) / STEPS as f64);
    }
    out.push(1.0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_even_size_gives_an_even_grid() {
        let all = spread(DVec3::ZERO, DVec3::splat(8.0), &[0, 1, 2], &|_| 1.0);
        // 8 cells a side: 9³ corners and 8³ middles.
        assert_eq!(all.len(), 729 + 512);
        let flat = spread(DVec3::ZERO, DVec3::new(8.0, 8.0, 0.0), &[0, 1], &|_| 1.0);
        assert_eq!(flat.len(), 81 + 64);
    }

    #[test]
    fn points_along_a_line_are_denser_where_the_size_is_small() {
        let at = |t: f64| DVec3::X * (10.0 * t);
        let t = along(10.0, &at, &|p| 0.1 + 0.2 * p.x);
        assert_eq!((t[0], t[t.len() - 1]), (0.0, 1.0));
        assert!(t.windows(2).all(|w| w[1] > w[0]));
        let first = 10.0 * (t[1] - t[0]);
        let last = 10.0 * (t[t.len() - 1] - t[t.len() - 2]);
        assert!(first < 0.15 && last > 1.2, "{first} {last}");
    }
}
