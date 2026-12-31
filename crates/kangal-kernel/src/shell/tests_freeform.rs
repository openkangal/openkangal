// SPDX-License-Identifier: AGPL-3.0-or-later
//! Free-form bodies with rounded rims hollowed out: the round runs tangent
//! into both of its faces, and so do the offsets of all three.

use super::offset_solid;
use crate::check::{check_solid, check_solid_deep};
use crate::fillet::fillet;
use crate::fillet::tests_freeform::{egg, rim, tightest, volume};

#[test]
fn an_egg_with_a_rounded_free_form_rim_moves_inward_in_one_piece() {
    let egg = egg();
    let r = 0.6 * tightest();
    let round = fillet(&egg, &[rim(&egg, true)], r).unwrap().solid;
    let d = 0.4 * r;
    let inner = offset_solid(&round, &vec![-d; round.faces.len()]).unwrap();
    check_solid(&inner).unwrap();
    check_solid_deep(&inner).unwrap();
    assert_eq!(inner.faces.len(), round.faces.len());
    assert!(volume(&inner) < volume(&round));
}
