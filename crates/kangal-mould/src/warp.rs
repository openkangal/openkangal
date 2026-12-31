// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a part that shrank differs from the drawn one (docs/design/moulding.md,
//! "Warping"): the even part a larger mould makes good, and what is left.

use glam::{DMat3, DVec3};

/// The displacements `moved` of the places `at` taken apart.
#[derive(Clone, Debug)]
pub struct Warped {
    /// By how much of its length the part got smaller evenly; the mould is
    /// made larger by this.
    pub smaller: f64,
    /// What a larger mould does not make good, mm.
    pub left: Vec<DVec3>,
}

impl Warped {
    /// Takes away the motion of the whole and its even shrinkage: the best
    /// fit over all places.
    pub fn of(at: &[DVec3], moved: &[DVec3]) -> Warped {
        let count = at.len().max(1) as f64;
        let centre = at.iter().copied().sum::<DVec3>() / count;
        let shift = moved.iter().copied().sum::<DVec3>() / count;
        let (mut along, mut squares) = (0.0, 0.0);
        let mut turning = DVec3::ZERO;
        let mut holds = DMat3::ZERO;
        for (p, u) in at.iter().zip(moved) {
            let (r, u) = (*p - centre, *u - shift);
            along += r.dot(u);
            squares += r.length_squared();
            turning += r.cross(u);
            let own = DMat3::from_cols(r.x * r, r.y * r, r.z * r);
            holds += DMat3::from_diagonal(DVec3::splat(r.length_squared())) - own;
        }
        let grows = if squares > 0.0 { along / squares } else { 0.0 };
        // Of points on one line a turn about it says nothing.
        let turn = match holds.determinant() > 1e-12 * squares.powi(3) {
            true => holds.inverse() * turning,
            false => DVec3::ZERO,
        };
        let left = |(p, u): (&DVec3, &DVec3)| {
            let r = *p - centre;
            *u - shift - grows * r - turn.cross(r)
        };
        Warped {
            smaller: -grows,
            left: at.iter().zip(moved).map(left).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_turned_and_smaller_part_is_not_warped() {
        let at: Vec<DVec3> = (0..40)
            .map(|i| {
                let i = f64::from(i);
                DVec3::new(i, (0.7 * i).sin() * 9.0, (0.3 * i).cos() * 4.0)
            })
            .collect();
        let turn = DVec3::new(1e-3, -2e-3, 3e-3);
        let moves = |p: &DVec3| DVec3::new(0.3, -0.1, 0.2) - 0.005 * *p + turn.cross(*p);
        let moved: Vec<DVec3> = at.iter().map(moves).collect();
        let w = Warped::of(&at, &moved);
        assert!((w.smaller - 0.005).abs() < 1e-12, "{}", w.smaller);
        assert!(w.left.iter().all(|u| u.length() < 1e-12));
        // What bends stays.
        let bent: Vec<DVec3> = (at.iter().zip(&moved))
            .map(|(p, u)| *u + DVec3::Z * 1e-3 * (p.x - 20.0).powi(2))
            .collect();
        let w = Warped::of(&at, &bent);
        assert!(w.left.iter().any(|u| u.length() > 0.05));
    }
}
