// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a file may ask for (docs/design/import.md, "What a file may ask for").
//!
//! A few letters in a file can ask for a billion knots, for brackets a
//! hundred thousand deep, or for one face a million times over. Memory that
//! runs out and a stack that is full end the program and every open document
//! with it, so whatever a file counts is held against what the file has.

use super::ImportError;
use glam::DVec3;
use kangal_kernel::tol::MODEL_SIZE;
use std::cell::Cell;

/// How deep things may stand in each other: brackets, shells of shells. Files
/// of real programs stay below ten.
pub const DEPTH: usize = 100;

/// How often what a file holds may be used on the average. A sound file uses
/// a face once, an edge twice.
const EACH: usize = 16;
/// What a file may ask for however small it is.
const LEAST: usize = 10_000;

/// The steps a reader may take for a file: many entities may point to one,
/// and those again be pointed to by many.
#[derive(Debug)]
pub struct Budget(Cell<usize>);

impl Budget {
    /// For a file (or a part of one) of `held` entities or values.
    pub fn of(held: usize) -> Budget {
        Budget(Cell::new(held.saturating_mul(EACH).saturating_add(LEAST)))
    }

    /// Takes `steps`; false when the file asks for more than it may.
    pub fn spend(&self, steps: usize) -> bool {
        let left = self.0.get().checked_sub(steps);
        self.0.set(left.unwrap_or(0));
        left.is_some()
    }
}

/// The cell of the grid of width `cell` that holds `p`. A place however far
/// away has neighbours on all sides.
pub fn grid_cell(p: DVec3, cell: f64) -> (i64, i64, i64) {
    const FAR: f64 = 1e15;
    let at = |v: f64| (v / cell).floor().clamp(-FAR, FAR) as i64;
    (at(p.x), at(p.y), at(p.z))
}

/// `t` moved up by whole `period`s until it is behind `after`; `None` when
/// that takes more than a few: the numbers do not belong together.
pub fn behind(mut t: f64, after: f64, period: f64) -> Option<f64> {
    for _ in 0..4 {
        if t > after {
            return Some(t);
        }
        t += period;
    }
    None
}

/// Why a shape with these points (mm) cannot be taken: the operations on
/// shapes hold their accuracy up to [`MODEL_SIZE`] from the origin only, and
/// would refuse it later without this reason.
pub fn too_large<'a>(points: impl IntoIterator<Item = &'a DVec3>) -> Option<ImportError> {
    let reach = points.into_iter().map(|p| p.abs().max_element());
    let reach = reach.fold(0.0, f64::max);
    let km = |mm: f64| (mm / 1e5).round() / 10.0;
    (reach > MODEL_SIZE).then(|| {
        let (it, limit) = (km(reach), km(MODEL_SIZE));
        let why =
            format!("it reaches {it} km from the origin, shapes can be worked on up to {limit} km");
        ImportError::new("err_import_too_large", why)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shape_beyond_the_model_space_is_refused_with_its_size() {
        assert_eq!(too_large(&[DVec3::splat(MODEL_SIZE)]), None);
        let why = too_large(&[DVec3::ZERO, DVec3::new(0.0, -5.25e6, 0.0)]).unwrap();
        assert!(
            why.detail.contains("5.3 km") && why.detail.contains("1 km"),
            "{}",
            why.detail
        );
    }

    #[test]
    fn a_budget_ends_and_stays_at_its_end() {
        let b = Budget::of(10);
        assert!(b.spend(EACH * 10) && b.spend(LEAST));
        assert!(!b.spend(1) && !b.spend(usize::MAX));
        assert!(Budget::of(usize::MAX).spend(usize::MAX));
    }

    #[test]
    fn far_places_and_odd_periods_are_answered() {
        let (x, y, z) = grid_cell(DVec3::new(1e300, -1e300, f64::NAN), 1e-6);
        assert!(x.checked_add(1).is_some() && y.checked_sub(1).is_some());
        assert_eq!(z, 0);
        assert_eq!(behind(1.0, 2.0, 3.0), Some(4.0));
        assert_eq!(behind(1.0, 2.0, 1e-300), None);
        assert_eq!(behind(1e30, 1e30, 1.0), None);
        assert_eq!(behind(f64::NAN, 1.0, 1.0), None);
    }
}
