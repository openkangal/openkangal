// SPDX-License-Identifier: AGPL-3.0-or-later
//! The movement of a body as a whole that fits the places of its points best,
//! and what of their displacement is left without it (Horn 1987: the turn is
//! the eigenvector of the largest eigenvalue of a matrix of four by four).

use glam::{DQuat, DVec3};

/// A turn about the middle of the points and a shift.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RigidMove {
    pub turn: DQuat,
    /// Where the origin goes.
    pub shift: DVec3,
}

impl RigidMove {
    /// The best one for points at `from` that moved by `moved`, all counted
    /// alike. `None` when no turn is better than all others: fewer than three
    /// points, or all on one line.
    pub fn of(from: &[DVec3], moved: &[DVec3]) -> Option<RigidMove> {
        let n = from.len();
        if n < 3 || moved.len() != n {
            return None;
        }
        let middle = from.iter().sum::<DVec3>() / n as f64;
        let to_middle = middle + moved.iter().sum::<DVec3>() / n as f64;
        let mut m = [[0.0; 3]; 3];
        for (p, d) in from.iter().zip(moved) {
            let a = (*p - middle).to_array();
            let b = (*p + *d - to_middle).to_array();
            for (row, a) in m.iter_mut().zip(a) {
                for (v, b) in row.iter_mut().zip(b) {
                    *v += a * b;
                }
            }
        }
        let [[xx, xy, xz], [yx, yy, yz], [zx, zy, zz]] = m;
        let fit = [
            [xx + yy + zz, yz - zy, zx - xz, xy - yx],
            [yz - zy, xx - yy - zz, xy + yx, zx + xz],
            [zx - xz, xy + yx, yy - xx - zz, yz + zy],
            [xy - yx, zx + xz, yz + zy, zz - xx - yy],
        ];
        let (values, vectors) = eigen(fit);
        let mut order = [0, 1, 2, 3];
        order.sort_by(|a, b| values[*b].total_cmp(&values[*a]));
        let [best, next] = [values[order[0]], values[order[1]]];
        // Two that fit as well: the turn about the line is anyone's guess.
        if !best.is_finite() || best <= 0.0 || best - next <= 1e-9 * best {
            return None;
        }
        let [w, x, y, z] = vectors[order[0]];
        let turn = DQuat::from_xyzw(x, y, z, w).normalize();
        Some(RigidMove {
            turn,
            shift: to_middle - turn * middle,
        })
    }

    /// What is left of the displacement `moved` of the point at `from`, in the
    /// directions the body had before.
    pub fn left(&self, from: DVec3, moved: DVec3) -> DVec3 {
        self.turn.conjugate() * (from + moved - self.shift) - from
    }
}

/// The places beside the diagonal.
const PLACES: [(usize, usize); 6] = [(0, 1), (0, 2), (0, 3), (1, 2), (1, 3), (2, 3)];

/// Eigenvalues of a symmetric matrix and the vector of each, by rotations that
/// clear one place after the other (Jacobi).
fn eigen(mut a: [[f64; 4]; 4]) -> ([f64; 4], [[f64; 4]; 4]) {
    let mut v = [[0.0; 4]; 4];
    for (i, row) in v.iter_mut().enumerate() {
        row[i] = 1.0;
    }
    for _ in 0..50 {
        let off: f64 = PLACES.iter().map(|(p, q)| a[*p][*q].abs()).sum();
        if off == 0.0 {
            break;
        }
        for (p, q) in PLACES {
            if a[p][q] == 0.0 {
                continue;
            }
            let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
            let tan = theta.signum() / (theta.abs() + theta.hypot(1.0));
            let cos = 1.0 / tan.hypot(1.0);
            let sin = tan * cos;
            for row in &mut a {
                let (x, y) = (row[p], row[q]);
                row[p] = cos * x - sin * y;
                row[q] = sin * x + cos * y;
            }
            let (row_p, row_q) = (a[p], a[q]);
            a[p] = std::array::from_fn(|k| cos * row_p[k] - sin * row_q[k]);
            a[q] = std::array::from_fn(|k| sin * row_p[k] + cos * row_q[k]);
            a[p][q] = 0.0;
            a[q][p] = 0.0;
            // Vector k stands in v[k].
            let (own_p, own_q) = (v[p], v[q]);
            v[p] = std::array::from_fn(|k| cos * own_p[k] - sin * own_q[k]);
            v[q] = std::array::from_fn(|k| sin * own_p[k] + cos * own_q[k]);
        }
    }
    (std::array::from_fn(|i| a[i][i]), v)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Forty points without order in a cube of 100.
    fn points() -> Vec<DVec3> {
        let at = |n: f64| DVec3::new(0.754_877 * n, 0.569_84 * n, 0.430_16 * n);
        let one = |i: i32| at(f64::from(i)).fract() * 100.0;
        (1..=40).map(one).collect()
    }

    fn turned(grown: f64) -> (Vec<DVec3>, Vec<DVec3>, DQuat) {
        let axis = DVec3::new(1.0, 2.0, 2.0) / 3.0;
        let turn = DQuat::from_axis_angle(axis, 30_f64.to_radians());
        let from = points();
        let go = |p: &DVec3| turn * (*p * grown) + DVec3::new(5.0, -3.0, 2.0) - *p;
        let moved = from.iter().map(go).collect();
        (from, moved, turn)
    }

    #[test]
    fn a_turn_and_a_shift_are_found_and_nothing_is_left() {
        let (from, moved, turn) = turned(1.0);
        let own = RigidMove::of(&from, &moved).unwrap();
        assert!((own.turn.dot(turn).abs() - 1.0).abs() < 1e-14);
        assert!(own.shift.distance(DVec3::new(5.0, -3.0, 2.0)) < 1e-11);
        for (p, d) in from.iter().zip(&moved) {
            assert!(own.left(*p, *d).length() < 1e-11);
        }
    }

    #[test]
    fn growth_is_what_is_left() {
        let (from, moved, turn) = turned(1.001);
        let own = RigidMove::of(&from, &moved).unwrap();
        assert!((own.turn.dot(turn).abs() - 1.0).abs() < 1e-14);
        let middle = from.iter().sum::<DVec3>() / from.len() as f64;
        for (p, d) in from.iter().zip(&moved) {
            let wanted = 0.001 * (*p - middle);
            assert!(own.left(*p, *d).distance(wanted) < 1e-11);
        }
    }

    #[test]
    fn points_on_a_line_have_no_turn() {
        let line: Vec<DVec3> = (0..5).map(|i| DVec3::X * f64::from(i)).collect();
        assert!(RigidMove::of(&line, &[DVec3::ZERO; 5]).is_none());
        assert!(RigidMove::of(&line[..2], &[DVec3::ZERO; 2]).is_none());
    }
}
