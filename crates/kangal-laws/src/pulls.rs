// SPDX-License-Identifier: AGPL-3.0-or-later
//! The main stresses of a stress and their directions, and back.

use crate::six::Six;

/// Three main stresses and the direction of each.
pub struct Pulls {
    pub sizes: [f64; 3],
    pub along: [[f64; 3]; 3],
}

const SWEEPS: usize = 30;

/// By turning one pair of axes after the other until nothing stands beside
/// the diagonal (Jacobi).
pub fn split(s: &Six) -> Pulls {
    let [xx, yy, zz, yz, xz, xy] = *s;
    let mut a = [[xx, xy, xz], [xy, yy, yz], [xz, yz, zz]];
    // The columns are the directions.
    let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let whole: f64 = a.iter().flatten().map(|x| x * x).sum();
    for _ in 0..SWEEPS {
        let beside = a[0][1] * a[0][1] + a[0][2] * a[0][2] + a[1][2] * a[1][2];
        // Written so that a stress that is no number ends it.
        if !(beside > 1e-32 * whole) {
            break;
        }
        for (p, q) in [(0, 1), (0, 2), (1, 2)] {
            if a[p][q] == 0.0 {
                continue;
            }
            let half = 0.5 * (a[q][q] - a[p][p]) / a[p][q];
            let t = half.signum() / (half.abs() + half.hypot(1.0));
            let c = 1.0 / t.hypot(1.0);
            let s = t * c;
            for row in a.iter_mut().chain(&mut v) {
                let (x, y) = (row[p], row[q]);
                (row[p], row[q]) = (c * x - s * y, s * x + c * y);
            }
            for k in 0..3 {
                let (x, y) = (a[p][k], a[q][k]);
                (a[p][k], a[q][k]) = (c * x - s * y, s * x + c * y);
            }
        }
    }
    Pulls {
        sizes: [a[0][0], a[1][1], a[2][2]],
        along: std::array::from_fn(|k| [v[0][k], v[1][k], v[2][k]]),
    }
}

impl Pulls {
    /// The stress with these sizes along the same directions.
    pub fn join(&self, sizes: [f64; 3]) -> Six {
        let part = |i: usize, j: usize| -> f64 {
            (sizes.iter().zip(&self.along))
                .map(|(s, a)| s * a[i] * a[j])
                .sum()
        };
        [
            part(0, 0),
            part(1, 1),
            part(2, 2),
            part(1, 2),
            part(0, 2),
            part(0, 1),
        ]
    }

    /// The main stresses alone, the largest first.
    pub fn sorted(&self) -> [f64; 3] {
        let mut out = self.sizes;
        out.sort_by(|a, b| b.total_cmp(a));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::split;

    #[test]
    fn a_stress_comes_back_from_its_main_stresses() {
        let s = [3.0, -1.0, 2.0, 0.7, -1.3, 4.0];
        let own = split(&s);
        for (a, b) in own.join(own.sizes).iter().zip(&s) {
            assert!((a - b).abs() < 1e-13);
        }
        let sum: f64 = own.sizes.iter().sum();
        assert!((sum - 4.0).abs() < 1e-13);
        // Shear alone: as much pull as push.
        let [a, b, c] = split(&[0.0, 0.0, 0.0, 5.0, 0.0, 0.0]).sorted();
        assert!((a - 5.0).abs() < 1e-13 && b.abs() < 1e-13 && (c + 5.0).abs() < 1e-13);
        assert_eq!(split(&[2.0, 2.0, 2.0, 0.0, 0.0, 0.0]).sizes, [2.0; 3]);
    }
}
