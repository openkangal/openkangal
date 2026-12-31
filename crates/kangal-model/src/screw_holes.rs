// SPDX-License-Identifier: AGPL-3.0-or-later
//! Holes for a screw to pass through: the clearance diameters of ISO 273,
//! the counterbores for socket head cap screws (ISO 4762 heads) and the
//! countersinks for 90 degree flat head screws (ISO 10642 heads)
//! (docs/design/part-options.md section 3).
//!
//! A size sets the hole's values and leaves its name in `Hole::screw`. It
//! counts only while the values are its own; a hole without a name is read by
//! its values. The table is that of the standard parts (`kangal-standard`).

use crate::doc::{Hole, HoleType, Thread};
use crate::thread;
pub use kangal_standard::clearance::{Fit, ScrewSize, SCREWS, SCREW_NAMES};

fn same(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

/// Gives `hole` the name and the values of a size: the diameter, and the head's of the
/// types that have one. A counterdrilled head takes the counterbore's
/// diameter and keeps its depth. A size with no such head leaves the
/// head's values and says so (`false`).
pub fn apply(size: &ScrewSize, hole: &mut Hole, fit: Fit) -> bool {
    hole.screw = Some(size.name.to_string());
    hole.diameter = size.clearance[fit as usize];
    match (hole.kind, size.counterbore, size.countersink) {
        (HoleType::Counterbored, Some([d, h]), _) => {
            (hole.head_diameter, hole.head_depth) = (d, h);
        }
        (HoleType::Counterdrilled, Some([d, _]), _) => hole.head_diameter = d,
        (HoleType::Countersunk, _, Some(d)) => {
            (hole.head_diameter, hole.head_angle) = (d, 90f64.to_radians());
        }
        (HoleType::Simple | HoleType::Tapered, ..) => {}
        _ => return false,
    }
    true
}

/// The fit in which `size` gives the values `hole` has.
fn fit_of(size: &ScrewSize, hole: &Hole) -> Option<Fit> {
    Fit::ALL.into_iter().find(|fit| {
        let mut other = hole.clone();
        apply(size, &mut other, *fit);
        same(other.diameter, hole.diameter)
            && same(other.head_diameter, hole.head_diameter)
            && same(other.head_depth, hole.head_depth)
            && same(other.head_angle, hole.head_angle)
    })
}

/// Can a screw pass through such a hole with room to spare?
fn passes(hole: &Hole) -> bool {
    hole.kind != HoleType::Tapered && !hole.thread.threaded
}

/// The size `hole` was given and its fit, while the values are still that
/// size's.
pub fn chosen(hole: &Hole) -> Option<(usize, Fit)> {
    let name = hole.screw.as_ref().filter(|_| passes(hole))?;
    let i = SCREWS.iter().position(|s| s.name == name)?;
    Some((i, fit_of(&SCREWS[i], hole)?))
}

/// The screw that goes into `thread`; none of a thread of another standard,
/// or of a size without a row.
pub fn into(thread: &Thread) -> Option<&'static ScrewSize> {
    let row = thread::row_of(thread).filter(|_| thread.standard.is_metric())?;
    let name = thread::table(thread.standard)[row].name;
    kangal_standard::clearance::of_thread(name)
}

/// Gives a tapped hole the head of the screw that goes into it, when that is
/// the size the hole was given. Its diameter stays.
pub fn head_for_thread(hole: &mut Hole) {
    let size = into(&hole.thread).filter(|s| hole.screw.as_deref() == Some(s.name));
    if let Some(size) = size {
        let drilled = hole.diameter;
        apply(size, hole, Fit::Normal);
        hole.diameter = drilled;
    }
}

/// The size and fit of `hole`: those it was given, else those whose values
/// it has, a size of the first choice before the others.
pub fn of(hole: &Hole) -> Option<(usize, Fit)> {
    let by_values = |first: bool| {
        let sizes = SCREWS.iter().enumerate();
        sizes
            .filter(|(_, s)| s.first_choice == first)
            .find_map(|(i, s)| Some((i, fit_of(s, hole)?)))
    };
    chosen(hole).or_else(|| {
        passes(hole)
            .then(|| by_values(true).or_else(|| by_values(false)))
            .flatten()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::FeatureId;

    const KINDS: [HoleType; 3] = [
        HoleType::Simple,
        HoleType::Counterbored,
        HoleType::Countersunk,
    ];

    fn made(size: &ScrewSize, kind: HoleType, fit: Fit) -> Hole {
        let mut hole = Hole {
            kind,
            ..Hole::new(FeatureId(1))
        };
        apply(size, &mut hole, fit);
        hole
    }

    /// Every size, of the second choice too, is kept while its values are.
    #[test]
    fn a_hole_keeps_the_size_it_was_given() {
        for kind in KINDS {
            for (i, size) in SCREWS.iter().enumerate() {
                for fit in Fit::ALL {
                    let mut h = made(size, kind, fit);
                    assert_eq!(of(&h), Some((i, fit)), "{} {kind:?}", size.name);
                    h.diameter += 0.01;
                    assert_eq!((chosen(&h), of(&h)), (None, None));
                }
            }
        }
    }

    /// Without the name the size is found by the diameters.
    #[test]
    fn a_hole_without_a_name_is_read_by_its_values() {
        for kind in KINDS {
            for (i, size) in SCREWS.iter().enumerate().filter(|(_, s)| s.first_choice) {
                for fit in Fit::ALL {
                    let h = Hole {
                        screw: None,
                        ..made(size, kind, fit)
                    };
                    assert_eq!(chosen(&h), None);
                    assert_eq!(of(&h), Some((i, fit)), "{} {kind:?}", size.name);
                }
            }
        }
    }

    /// 20 mm is nobody's hole but M18's, 21 mm is M20's before M18's.
    #[test]
    fn a_second_choice_comes_after_the_first() {
        let name = |diameter| {
            let h = Hole {
                diameter,
                ..Hole::new(FeatureId(1))
            };
            of(&h).map(|(i, fit)| (SCREWS[i].name, fit))
        };
        assert_eq!(name(20.0), Some(("M18", Fit::Normal)));
        assert_eq!(name(21.0), Some(("M20", Fit::Close)));
        assert_eq!(name(24.0), Some(("M20", Fit::Loose)));
        assert_eq!(name(26.0), Some(("M24", Fit::Normal)));
        assert_eq!(name(28.0), Some(("M24", Fit::Loose)));
    }
}
