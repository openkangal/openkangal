// SPDX-License-Identifier: AGPL-3.0-or-later
//! The holes shut in a scanned body: rooms that no way from outside leads to
//! (docs/design/scan-flaws.md).

use crate::parts::parts;
use crate::{threads, Dense, FrameError, Samples, Sparse};
use glam::DVec3;

/// Smaller ones are noise.
const LEAST: usize = 8;
/// The part of every cube is held at once.
const MOST: usize = 1 << 26;

/// A room, in cubes of the grid.
#[derive(Clone, Debug, PartialEq)]
pub struct Hole {
    /// Rows of cubes along x: the first one and how many follow it with it.
    pub runs: Vec<[u32; 4]>,
    pub cubes: usize,
    pub middle: DVec3,
    /// Its thickness over its length, by its second moments: 1 for a ball or a
    /// cube, whichever way it is turned.
    pub slim: f64,
}

/// The holes, the one with the most cubes first, and how many were too small to
/// tell from noise.
pub fn enclosed(grid: &Sparse) -> Result<(Vec<Hole>, usize), FrameError> {
    let frame = *grid.frame();
    if frame.len() > MOST {
        return Err(FrameError::TooMany {
            cells: frame.len() as f64,
            limit: MOST,
        });
    }
    let [nx, ny, nz] = frame.dims;
    let layers = threads::map(nz, |k| {
        let row = |j: usize| (0..nx).map(move |i| grid.value([i, j, k]) > 0.0);
        (0..ny).flat_map(row).collect::<Vec<bool>>()
    });
    let empty = Dense::new(frame, layers.concat());
    let rooms = parts(&empty, |v| v);
    // Of the space around: whatever touches the border of the grid.
    let mut outside = vec![false; rooms.sizes.len() + 1];
    // What is no room counts as outside too.
    outside[0] = true;
    for (n, room) in rooms.of.iter().enumerate() {
        let at = frame.cube(n);
        if (0..3).any(|a| at[a] == 0 || at[a] + 1 == frame.dims[a]) {
            outside[*room as usize] = true;
        }
    }
    let mut sums: Vec<Sums> = vec![Sums::default(); outside.len()];
    for (n, room) in rooms.of.iter().enumerate() {
        if !outside[*room as usize] {
            sums[*room as usize].add(frame.cube(n));
        }
    }
    let mut out = Vec::new();
    let mut small = 0;
    for own in sums.into_iter().filter(|s| s.count > 0) {
        if own.count < LEAST {
            small += 1;
            continue;
        }
        let middle = own.first / own.count as f64;
        out.push(Hole {
            cubes: own.count,
            slim: own.slim(),
            middle: frame.centre([0; 3]) + frame.cell * middle,
            runs: own.runs,
        });
    }
    out.sort_by_key(|h| std::cmp::Reverse(h.cubes));
    Ok((out, small))
}

#[derive(Clone, Debug, Default)]
struct Sums {
    count: usize,
    first: DVec3,
    /// xx yy zz yz xz xy
    second: [f64; 6],
    runs: Vec<[u32; 4]>,
}

impl Sums {
    /// Cubes come row by row.
    fn add(&mut self, at: [usize; 3]) {
        let p = DVec3::from(at.map(|v| v as f64));
        self.count += 1;
        self.first += p;
        let each = [
            p.x * p.x,
            p.y * p.y,
            p.z * p.z,
            p.y * p.z,
            p.x * p.z,
            p.x * p.y,
        ];
        (self.second.iter_mut().zip(each)).for_each(|(s, v)| *s += v);
        let [i, j, k] = at.map(|v| v as u32);
        match self.runs.last_mut() {
            Some([a, b, c, n]) if (*a + *n, *b, *c) == (i, j, k) => *n += 1,
            _ => self.runs.push([i, j, k, 1]),
        }
    }

    fn slim(&self) -> f64 {
        let n = self.count as f64;
        let m = self.first / n;
        // Each cube has a width of its own.
        let own = 1.0 / 12.0;
        let [xx, yy, zz, yz, xz, xy] = self.second.map(|s| s / n);
        let (a, b, c) = (
            xx - m.x * m.x + own,
            yy - m.y * m.y + own,
            zz - m.z * m.z + own,
        );
        let (d, e, f) = (yz - m.y * m.z, xz - m.x * m.z, xy - m.x * m.y);
        let [low, high] = ends([a, b, c], [d, e, f]);
        (low.max(0.0) / high).sqrt()
    }
}

/// The smallest and the largest principal value of a symmetric matrix with the
/// diagonal `a` and `yz xz xy` beside it.
fn ends(a: [f64; 3], b: [f64; 3]) -> [f64; 2] {
    let mean = (a[0] + a[1] + a[2]) / 3.0;
    let [x, y, z] = a.map(|v| v - mean);
    let [d, e, f] = b;
    let spread = ((x * x + y * y + z * z + 2.0 * (d * d + e * e + f * f)) / 6.0).sqrt();
    if spread <= 1e-12 * mean.abs() {
        return [mean; 2];
    }
    let det = x * (y * z - d * d) - f * (f * z - d * e) + e * (f * d - y * e);
    let turn = (det / (2.0 * spread.powi(3))).clamp(-1.0, 1.0).acos() / 3.0;
    let third = std::f64::consts::TAU / 3.0;
    [
        mean + 2.0 * spread * (turn + third).cos(),
        mean + 2.0 * spread * turn.cos(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Frame;

    /// A block of 20 with a ball of 5 in it, a flat gap askew and a pore that
    /// is open to the outside.
    fn block(p: DVec3) -> f64 {
        let q = p.abs() - DVec3::splat(10.0);
        let wall = q.max_element();
        let ball = 5.0 - p.distance(DVec3::new(-3.0, -3.0, -3.0));
        let n = DVec3::new(0.6, 0.8, 0.0);
        let own = p - DVec3::new(4.0, 4.0, 5.0);
        let gap = (0.4 - own.dot(n).abs()).min(4.0 - own.reject_from(n).length());
        let pore = 0.8 - DVec3::new(p.x - 7.0, p.y + 7.0, (p.z - 10.0).max(0.0)).length();
        let pore = pore.min(p.z);
        wall.max(ball).max(gap).max(pore)
    }

    #[test]
    fn a_ball_and_a_gap_are_found_and_an_open_pore_is_not() {
        let frame = Frame::around(DVec3::splat(-10.0), DVec3::splat(10.0), 0.2, 2).unwrap();
        let grid = Dense::of(frame, |p| block(p) as f32).unwrap();
        let grid = Sparse::of_dense(&grid, 1.0).unwrap();
        let (own, small) = enclosed(&grid).unwrap();
        assert_eq!((own.len(), small), (2, 0));
        let volume = own[0].cubes as f64 * frame.cell_volume();
        let ball = 4.0 / 3.0 * std::f64::consts::PI * 125.0;
        assert!((volume / ball - 1.0).abs() < 0.01, "{volume}");
        assert!(own[0].slim > 0.98 && own[1].slim < 1.0 / 3.0);
        assert!(own[0].middle.distance(DVec3::splat(-3.0)) < 0.01);
        let of_runs: u32 = own[0].runs.iter().map(|r| r[3]).sum();
        assert_eq!(of_runs as usize, own[0].cubes);
    }

    #[test]
    fn principal_values_of_a_matrix() {
        // 2 and 4 turned by 45 degrees, and 7.
        let [low, high] = ends([3.0, 3.0, 7.0], [0.0, 0.0, 1.0]);
        assert!((low - 2.0).abs() < 1e-12 && (high - 7.0).abs() < 1e-12);
    }
}
