// SPDX-License-Identifier: AGPL-3.0-or-later
//! A shape laid on another as well as a stiff motion can (Horn 1987).

use crate::Mirror;
use glam::{DMat3, DQuat, DVec3};

fn mirrored(p: DVec3, m: &Mirror) -> DVec3 {
    let normal = DVec3::new(m.normal[0], m.normal[1], 0.0);
    p - 2.0 * m.distance([p.x, p.y]) * normal
}

/// `there` moved onto `at`, with the least sum of `weights` times the squared ways.
/// Behind mirrors both go on, so the motion keeps to them.
pub(crate) fn laid_on(
    at: &[DVec3],
    there: &[DVec3],
    weights: &[f64],
    mirrors: &[Mirror],
) -> Vec<DVec3> {
    let mut all: Vec<(DVec3, DVec3, f64)> = (at.iter().zip(there).zip(weights))
        .map(|((a, b), w)| (*a, *b, *w))
        .collect();
    for m in mirrors {
        let own: Vec<_> = (all.iter())
            .map(|(a, b, w)| (mirrored(*a, m), mirrored(*b, m), *w))
            .collect();
        all.extend(own);
    }
    let whole: f64 = all.iter().map(|p| p.2).sum();
    let middle = all.iter().fold([DVec3::ZERO; 2], |[a, b], (p, q, w)| {
        [a + *w * *p, b + *w * *q]
    });
    let [a, b] = middle.map(|m| m / whole);
    // The sum of q pᵀ around the middles.
    let mut s = [[0.0; 3]; 3];
    for (p, q, w) in &all {
        let (p, q) = ((*p - a).to_array(), (*q - b).to_array());
        for i in 0..3 {
            for j in 0..3 {
                s[i][j] += w * q[i] * p[j];
            }
        }
    }
    let turn = DMat3::from_quat(best_turn(&s));
    there.iter().map(|q| turn * (*q - b) + a).collect()
}

/// The turn for the sums `s`: the largest axis of a matrix of four.
fn best_turn(s: &[[f64; 3]; 3]) -> DQuat {
    let [[xx, xy, xz], [yx, yy, yz], [zx, zy, zz]] = *s;
    let mut n = [
        [xx + yy + zz, yz - zy, zx - xz, xy - yx],
        [yz - zy, xx - yy - zz, xy + yx, zx + xz],
        [zx - xz, xy + yx, yy - xx - zz, yz + zy],
        [xy - yx, zx + xz, yz + zy, zz - xx - yy],
    ];
    let mut axes = [[0.0; 4]; 4];
    (0..4).for_each(|k| axes[k][k] = 1.0);
    // Jacobi's turns.
    for _ in 0..50 {
        let mut off = 0.0;
        for p in 0..3 {
            for q in p + 1..4 {
                off += n[p][q] * n[p][q];
                if n[p][q] == 0.0 {
                    continue;
                }
                let theta = (n[q][q] - n[p][p]) / (2.0 * n[p][q]);
                let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
                let t = if theta == 0.0 { 1.0 } else { t };
                let cos = 1.0 / (t * t + 1.0).sqrt();
                let sin = t * cos;
                for row in &mut n {
                    let (a, b) = (row[p], row[q]);
                    (row[p], row[q]) = (cos * a - sin * b, sin * a + cos * b);
                }
                for k in 0..4 {
                    let (a, b) = (n[p][k], n[q][k]);
                    (n[p][k], n[q][k]) = (cos * a - sin * b, sin * a + cos * b);
                }
                for row in &mut axes {
                    let (a, b) = (row[p], row[q]);
                    (row[p], row[q]) = (cos * a - sin * b, sin * a + cos * b);
                }
            }
        }
        let size: f64 = (0..4).map(|k| n[k][k] * n[k][k]).sum();
        if off <= 1e-30 * size {
            break;
        }
    }
    let best = (0..4).max_by(|a, b| n[*a][*a].total_cmp(&n[*b][*b]));
    let own = axes.map(|row| row[best.unwrap_or(0)]);
    DQuat::from_xyzw(own[1], own[2], own[3], own[0]).normalize()
}

#[cfg(test)]
mod tests {
    use super::laid_on;
    use crate::Mirror;
    use glam::{DQuat, DVec3};

    #[test]
    fn a_turned_shape_is_laid_back() {
        let at: Vec<DVec3> = (0..20)
            .map(f64::from)
            .map(|k| DVec3::new(3.0 * (k * 0.7).sin(), k * 0.4, (k * 1.3).cos()))
            .collect();
        let turn = DQuat::from_axis_angle(DVec3::new(1.0, 2.0, -0.5).normalize(), 0.8);
        let there: Vec<DVec3> = at.iter().map(|p| turn * *p + DVec3::splat(4.0)).collect();
        let laid = laid_on(&at, &there, &[1.0; 20], &[]);
        assert!(at.iter().zip(&laid).all(|(a, b)| a.distance(*b) < 1e-9));
        // Behind a mirror only what keeps to it: along its line and up.
        let mirror = Mirror {
            point: [0.0; 2],
            normal: [1.0, 0.0],
        };
        let there: Vec<DVec3> = at.iter().map(|p| *p + DVec3::new(1.0, 2.0, 3.0)).collect();
        let laid = laid_on(&at, &there, &[1.0; 20], &[mirror]);
        let way = laid[0] - there[0];
        assert!(way.distance(DVec3::new(0.0, -2.0, -3.0)) < 1e-9, "{way}");
    }
}
