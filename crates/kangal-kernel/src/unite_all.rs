// SPDX-License-Identifier: AGPL-3.0-or-later
//! Many solids united into one. Neighbours are united first and their
//! results after them, so that no operand grows with the count.

use crate::boolean::{unite, BooleanError, BooleanResult};
use crate::brep::Solid;

/// The union of `solids` (an empty solid for none).
///
/// Some of them may touch along a line only where the others fill the gap
/// beside it: two halves of a chequered pattern cannot be united though the
/// whole can. Then they are united one at a time, those that touch what is
/// there after the rest.
pub fn unite_all(solids: &[&Solid]) -> Result<Solid, BooleanError> {
    match halves(solids) {
        Err(BooleanError::Touching { a, b }) => {
            one_by_one(solids).ok_or(BooleanError::Touching { a, b })
        }
        made => made,
    }
}

/// [`unite_all`] in the order that works; `None` when none does.
fn one_by_one(solids: &[&Solid]) -> Option<Solid> {
    let mut whole = (*solids.first()?).clone();
    let mut left: Vec<&Solid> = solids[1..].to_vec();
    while !left.is_empty() {
        let before = left.len();
        let mut later = Vec::new();
        for s in left {
            match unite(&whole, s) {
                Ok(BooleanResult::Solid { solid, .. }) => whole = solid,
                Err(BooleanError::Touching { .. }) => later.push(s),
                _ => return None,
            }
        }
        if later.len() == before {
            return None;
        }
        left = later;
    }
    Some(whole)
}

fn halves(solids: &[&Solid]) -> Result<Solid, BooleanError> {
    match solids {
        [] => Ok(Solid::default()),
        [one] => Ok((*one).clone()),
        many => {
            let (a, b) = many.split_at(many.len() / 2);
            match unite(&halves(a)?, &halves(b)?)? {
                BooleanResult::Solid { solid, .. } => Ok(solid),
                BooleanResult::Empty => Ok(Solid::default()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Frame;
    use glam::DVec3;

    /// Blocks laid side by side in rows: halves of such a grid touch along
    /// lines that the next blocks cover.
    #[test]
    fn a_grid_of_blocks_side_by_side_is_one_slab() {
        for turned in [false, true] {
            let block = |k: usize| {
                let (i, j) = if turned {
                    (k / 4, k % 4)
                } else {
                    (k % 5, k / 5)
                };
                let at = DVec3::new(2.0 * i as f64, 2.5 * j as f64, 0.0);
                let frame = Frame::new(at, DVec3::Z, DVec3::X).unwrap();
                crate::primitive::make_box(&frame, 2.0, 2.5, 2.0).unwrap()
            };
            let all: Vec<Solid> = (0..20).map(block).collect();
            let slab = unite_all(&all.iter().collect::<Vec<_>>()).unwrap();
            assert_eq!(crate::check_solid(&slab), Ok(()));
            let p = crate::measure::solid_properties(&slab).unwrap();
            assert!((p.volume - 200.0).abs() < 1e-9 && (p.area - 280.0).abs() < 1e-9);
        }
    }

    #[test]
    fn a_row_of_overlapping_blocks_becomes_one_bar() {
        let block = |k: usize| {
            let at = DVec3::X * 8.0 * k as f64;
            let frame = Frame::new(at, DVec3::Z, DVec3::X).unwrap();
            crate::primitive::make_cylinder(&frame, 5.0, 10.0).unwrap()
        };
        let row: Vec<Solid> = (0..5).map(block).collect();
        let all: Vec<&Solid> = row.iter().collect();
        let bar = unite_all(&all).unwrap();
        assert_eq!(crate::check_solid(&bar), Ok(()));
        assert_eq!(bar.lumps.len(), 1);
        let one_by_one = row[1..].iter().fold(row[0].clone(), |a, b| {
            let Ok(BooleanResult::Solid { solid, .. }) = unite(&a, b) else {
                panic!("not united");
            };
            solid
        });
        let volume = |s: &Solid| crate::measure::solid_properties(s).unwrap().volume;
        assert!((volume(&bar) - volume(&one_by_one)).abs() < 1e-6);
    }
}
