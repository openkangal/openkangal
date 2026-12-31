// SPDX-License-Identifier: AGPL-3.0-or-later
//! The holes a scan shows inside a body (docs/design/scan-flaws.md), kept as
//! they were found: the scan can be left out of the file afterwards.

use serde::{Deserialize, Serialize};

/// More rows of cubes are not kept.
pub const MOST_ROWS: usize = 200_000;

/// Small holes, in cubes of a grid along the axes of the part.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Flaws {
    /// What the scan was called.
    pub scan: String,
    /// The side of a cube, mm.
    pub voxel: f64,
    /// The middle of cube 0 0 0, mm.
    pub from: [f64; 3],
    /// Of each hole its rows of cubes along x: the first cube and how many.
    pub holes: Vec<Vec<[u32; 4]>>,
    /// Flat or long ones, which are left out.
    #[serde(default, skip_serializing_if = "is_none")]
    pub slim: usize,
    /// Those too small to tell from noise.
    #[serde(default, skip_serializing_if = "is_none")]
    pub small: usize,
}

fn is_none(n: &usize) -> bool {
    *n == 0
}

fn cubes(hole: &[[u32; 4]]) -> f64 {
    hole.iter().map(|r| f64::from(r[3])).sum()
}

impl Flaws {
    pub fn is_usable(&self) -> bool {
        let numbers = self.from.iter().all(|v| v.is_finite());
        let rows: usize = self.holes.iter().map(Vec::len).sum();
        numbers && self.voxel.is_finite() && self.voxel > 0.0 && rows <= MOST_ROWS
    }

    /// Of a cube, mm³.
    pub fn each(&self) -> f64 {
        self.voxel.powi(3)
    }

    /// Of all holes, mm³.
    pub fn volume(&self) -> f64 {
        self.each() * self.holes.iter().map(|h| cubes(h)).sum::<f64>()
    }

    /// The width of the largest hole, as a ball, mm.
    pub fn widest(&self) -> f64 {
        let most = self.holes.iter().map(|h| cubes(h)).fold(0.0, f64::max);
        self.voxel * (6.0 * most / std::f64::consts::PI).cbrt()
    }

    fn place(&self, at: [f64; 3]) -> [f64; 3] {
        std::array::from_fn(|a| self.from[a] + self.voxel * at[a])
    }

    /// The middles of all cubes, mm.
    pub fn places(&self) -> impl Iterator<Item = [f64; 3]> + '_ {
        let rows = self.holes.iter().flatten();
        rows.flat_map(move |[i, j, k, n]| {
            let (j, k) = (f64::from(*j), f64::from(*k));
            (0..*n).map(move |m| self.place([f64::from(i.saturating_add(m)), j, k]))
        })
    }

    /// The middle of each hole, mm.
    pub fn middles(&self) -> impl Iterator<Item = [f64; 3]> + '_ {
        self.holes.iter().filter(|h| !h.is_empty()).map(|h| {
            let mut sum = [0.0; 3];
            for [i, j, k, n] in h {
                let n = f64::from(*n);
                let own = [
                    f64::from(*i) + 0.5 * (n - 1.0),
                    f64::from(*j),
                    f64::from(*k),
                ];
                (sum.iter_mut().zip(own)).for_each(|(s, v)| *s += n * v);
            }
            self.place(sum.map(|s| s / cubes(h)))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cubes_and_their_places() {
        let own = Flaws {
            scan: "Scan.1".into(),
            voxel: 0.5,
            from: [1.0, 2.0, 3.0],
            holes: vec![vec![[2, 0, 0, 2], [2, 1, 0, 2]], vec![[9, 0, 4, 1]]],
            slim: 0,
            small: 0,
        };
        assert!(own.is_usable());
        assert_eq!(own.volume(), 5.0 * 0.125);
        let all: Vec<_> = own.places().collect();
        assert_eq!(all.len(), 5);
        assert_eq!(all[..2], [[2.0, 2.0, 3.0], [2.5, 2.0, 3.0]]);
        let middles: Vec<_> = own.middles().collect();
        assert_eq!(middles, [[2.25, 2.25, 3.0], [5.5, 2.0, 5.0]]);
        let text = serde_json::to_string(&own).unwrap();
        assert!(!text.contains("slim"));
        assert_eq!(serde_json::from_str::<Flaws>(&text).unwrap(), own);
    }
}
