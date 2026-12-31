// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use crate::hand::{chamber, chamber_loss};
use crate::Medium;
use kangal_linsolve::never;
use std::f64::consts::TAU;

#[test]
fn a_chamber_keeps_back_what_its_formula_says() {
    let mesh = chamber([-0.1, 0.0, 0.4, 0.5], [0.04, 0.12], 0.04, 0.02).to_tet10();
    let space = Space::of(&mesh, Medium::new(1.2, 343.0), &never).unwrap();
    let ends = Ends {
        inlet: space.faces("inlet").unwrap().to_vec(),
        outlet: space.faces("outlet").unwrap().to_vec(),
    };
    let at: Vec<f64> = (3..=14).map(|i| 20.0 * f64::from(i)).collect();
    let (got, sound) = ends
        .transmission(&space, Room::default(), &at, &never)
        .unwrap();
    for (i, f) in at.iter().enumerate() {
        let known = chamber_loss(3.0, 0.4, TAU * f / 343.0);
        assert!(
            (got.loss[i] - known).abs() < 0.25,
            "{f} Hz: {} for {known}",
            got.loss[i]
        );
        // Nothing is swallowed: what does not pass comes back.
        let passed = 10f64.powf(-0.1 * got.loss[i]);
        assert!((passed + got.thrown_back[i] - 1.0).abs() < 1e-3);
    }
    assert!(sound.remainder() < 1e-4);
    let across = 0.04 * 2f64.sqrt();
    assert!((got.plane_up_to - 0.5 * 343.0 / across).abs() < 1.0);
}
