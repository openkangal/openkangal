// SPDX-License-Identifier: AGPL-3.0-or-later
//! How large the triangles are at each place: small beside the gap and in
//! thin walls, and never much larger than their neighbours.

use super::plane::{distance, length, P};

/// How fast sizes grow with the distance.
const GROWTH: f64 = 0.35;
/// Places of the grid along its longer side.
const PLACES: f64 = 360.0;

pub(super) struct Sizes {
    /// At the circle of the gap, and its radius; none without.
    gap: Option<[f64; 2]>,
    largest: f64,
    low: P,
    cell: f64,
    count: [usize; 2],
    at: Vec<f64>,
}

impl Sizes {
    /// `sources`: places with the size wanted there.
    pub fn new(
        gap: Option<[f64; 2]>,
        largest: f64,
        [low, high]: [P; 2],
        sources: &[(P, f64)],
    ) -> Sizes {
        let wide = [high[0] - low[0], high[1] - low[1]];
        let cell = wide[0].max(wide[1]) / PLACES;
        let count = wide.map(|w| (w / cell).ceil() as usize + 2);
        let mut out = Sizes {
            gap,
            largest,
            low,
            cell,
            count,
            at: vec![largest; count[0] * count[1]],
        };
        for (p, h) in sources {
            let ([i, j], _) = out.place(*p);
            for (i, j) in [(i, j), (i + 1, j), (i, j + 1), (i + 1, j + 1)] {
                let q = [low[0] + cell * i as f64, low[1] + cell * j as f64];
                let own = &mut out.at[i + count[0] * j];
                *own = own.min(h + GROWTH * distance(*p, q));
            }
        }
        out.spread();
        out
    }

    fn place(&self, p: P) -> ([usize; 2], P) {
        let at = [0, 1].map(|k| {
            let x = (p[k] - self.low[k]) / self.cell;
            x.clamp(0.0, (self.count[k] - 2) as f64)
        });
        let first = at.map(|x| (x as usize).min(usize::MAX - 1));
        (first, [at[0] - first[0] as f64, at[1] - first[1] as f64])
    }

    /// Lets every size reach its surroundings.
    fn spread(&mut self) {
        let [nx, ny] = self.count.map(|c| c as i64);
        let (one, two) = (
            GROWTH * self.cell,
            GROWTH * self.cell * std::f64::consts::SQRT_2,
        );
        for _ in 0..2 {
            for back in [false, true] {
                for n in 0..nx * ny {
                    let n = if back { nx * ny - 1 - n } else { n };
                    let (i, j) = (n % nx, n / nx);
                    let s = if back { 1 } else { -1 };
                    let mut own = self.at[n as usize];
                    for (di, dj, more) in [(s, 0, one), (0, s, one), (s, s, two), (-s, s, two)] {
                        let (a, b) = (i + di, j + dj);
                        if a >= 0 && a < nx && b >= 0 && b < ny {
                            own = own.min(self.at[(a + nx * b) as usize] + more);
                        }
                    }
                    self.at[n as usize] = own;
                }
            }
        }
    }

    pub fn at(&self, p: P) -> f64 {
        let ([i, j], [x, y]) = self.place(p);
        let v = |i: usize, j: usize| self.at[i + self.count[0] * j];
        let own = (1.0 - y) * ((1.0 - x) * v(i, j) + x * v(i + 1, j))
            + y * ((1.0 - x) * v(i, j + 1) + x * v(i + 1, j + 1));
        let beside_gap = self.gap.map(|[h, r]| h + GROWTH * (length(p) - r).abs());
        own.min(beside_gap.unwrap_or(self.largest))
            .min(self.largest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_small_place_is_small_and_the_rest_grows_from_it() {
        let box_ = [[-10.0, -10.0], [10.0, 10.0]];
        let s = Sizes::new(Some([0.2, 10.0]), 3.0, box_, &[([0.0, 0.0], 0.1)]);
        assert!(s.at([0.0, 0.0]) < 0.15);
        let far = s.at([4.0, 0.0]);
        assert!((1.3..1.7).contains(&far), "{far}");
        assert!((s.at([10.0, 0.0]) - 0.2).abs() < 1e-12);
    }
}
