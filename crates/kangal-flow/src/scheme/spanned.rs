// SPDX-License-Identifier: AGPL-3.0-or-later
//! The matrix of the least squares behind a gradient, inverted only along the directions
//! its neighbours tell something of.
//!
//! The neighbours of a cell in a corner may lie as good as in one plane. The slope across it
//! would be drawn from their last bit of height over the plane: a pressure of a few Pa too
//! much in one of them becomes a push of thousands. Such a direction counts as one without
//! neighbours: the slope along it is zero.

use glam::{DMat3, DVec3};

/// Sum over the neighbours of the squared sine of the angle they stand over the plane, up
/// to which they lie in it: a single one 8 degrees over it.
const FLAT: f64 = 0.02;

fn outer(a: DVec3, b: DVec3) -> DMat3 {
    DMat3::from_cols(a * b.x, a * b.y, a * b.z)
}

/// For the steps to all neighbours, each with what it counts times the step.
pub(super) fn inverse(near: impl Iterator<Item = (DVec3, DVec3)>) -> DMat3 {
    // The steps themselves, and their directions alone: a far neighbour counts little, but
    // tells its direction as well as a near one.
    let (mut sum, mut ways) = (DMat3::ZERO, DMat3::ZERO);
    for (step, counts) in near {
        sum += outer(step, counts);
        if counts != DVec3::ZERO {
            let way = step.normalize_or_zero();
            ways += outer(way, way);
        }
    }
    let trace = |m: &DMat3| m.x_axis.x + m.y_axis.y + m.z_axis.z;
    if trace(&sum) == 0.0 {
        return DMat3::ZERO;
    }
    let least = 1e-9 * trace(&sum) + f64::MIN_POSITIVE;
    let whole = |m: DMat3| (m + DMat3::IDENTITY * least).inverse();
    // The least of three numbers with this sum and product is no smaller than this.
    if ways.determinant() > FLAT * (0.5 * trace(&ways)).powi(2) {
        return whole(sum);
    }
    let across = (across(ways).into_iter())
        .filter(|(size, _)| *size < FLAT)
        .fold(DMat3::ZERO, |m, (_, way)| m + outer(way, way));
    let along = DMat3::IDENTITY - across;
    // Something large in the directions left out keeps the rest apart from them.
    along * whole(along * sum * along + across * trace(&sum)) * along
}

/// The main directions of a symmetric matrix with their sizes, by turning one pair of axes
/// after the other.
fn across(mut m: DMat3) -> [(f64, DVec3); 3] {
    let mut axes = DMat3::IDENTITY;
    for _ in 0..8 {
        for (i, k) in [(0, 1), (0, 2), (1, 2)] {
            let off = m.col(k)[i];
            if off == 0.0 {
                continue;
            }
            let half = 0.5 * (m.col(k)[k] - m.col(i)[i]) / off;
            let tan = half.signum() / (half.abs() + half.hypot(1.0));
            let cos = 1.0 / tan.hypot(1.0);
            let sin = tan * cos;
            let mut turn = DMat3::IDENTITY;
            turn.col_mut(i)[i] = cos;
            turn.col_mut(k)[k] = cos;
            turn.col_mut(k)[i] = sin;
            turn.col_mut(i)[k] = -sin;
            m = turn.transpose() * m * turn;
            axes *= turn;
        }
    }
    [0, 1, 2].map(|i| (m.col(i)[i], axes.col(i)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slope(steps: &[DVec3], rises: &[f64]) -> DVec3 {
        let counts = |s: &DVec3| *s / s.length().powi(3);
        let sum: DVec3 = steps.iter().zip(rises).map(|(s, r)| counts(s) * *r).sum();
        inverse(steps.iter().map(|s| (*s, counts(s)))) * sum
    }

    #[test]
    fn an_even_rise_is_met() {
        let steps = [
            DVec3::new(1.0, 0.2, 0.0),
            DVec3::new(-0.8, 0.1, 0.3),
            DVec3::new(0.0, 2e-3, 1e-4),
            DVec3::new(0.1, 0.0, -1.0),
        ];
        let rise = DVec3::new(3.0, -2.0, 0.5);
        let found = slope(&steps, &steps.map(|s| s.dot(rise)));
        assert!((found - rise).length() < 1e-5, "{found}");
    }

    #[test]
    fn neighbours_in_a_plane_tell_nothing_across_it() {
        // As beside the tip of a blade: all lie within a degree or so of one plane.
        let steps = [
            DVec3::new(0.207, 0.031, -0.246),
            DVec3::new(0.555, 0.065, 0.133),
            DVec3::new(0.0, 0.0, -0.87),
            DVec3::new(0.0, 0.0, 0.645),
        ];
        // One of them a little off an even rise of one along the first axis.
        let found = slope(&steps, &[0.207 + 0.01, 0.555, 0.0, 0.0]);
        assert!(found.y.abs() < 0.2 && found.length() < 1.3, "{found}");
        assert!((found.x - 1.0).abs() < 0.1, "{found}");
    }

    #[test]
    fn a_direction_without_neighbours_has_no_slope() {
        let steps = [DVec3::X, -2.0 * DVec3::X, DVec3::new(0.0, 0.5, 0.0)];
        let found = slope(&steps, &[2.0, -4.0, 1.5]);
        assert!(
            (found - DVec3::new(2.0, 3.0, 0.0)).length() < 1e-7,
            "{found}"
        );
        assert!(slope(&[], &[]) == DVec3::ZERO);
    }
}
