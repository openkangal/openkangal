// SPDX-License-Identifier: AGPL-3.0-or-later
//! Metal sheared far that had a stress in it before any load: the strain of that
//! stress counts once, also after the point began anew
//! (`docs/design/values-by-place.md`, "Nonlinear studies").

use super::element::{at_once_at, Ask};
use super::plastic::Memory;
use super::renewed::begin_anew_at;
use super::tensor::{column, det, double, matrix, product, transposed, turned, M3, UNIT, V6};
use super::test_parts::*;
use super::uneven::Here;
use super::{Hardening, Law};

const STEPS: usize = 200;
/// Of the stress before the loads, MPa.
const BEFORE: f64 = 100.0;

fn law() -> Law {
    metal(Hardening::ideal(YIELD))
}

/// A place `times` as stiff as the law with the shear stress `stress` in it.
fn place(times: f64, stress: f64) -> Here {
    let mut strain = [0.0; 6];
    strain[5] = stress / (law().shear() * times);
    Here { times, strain }
}

fn sheared(g: f64) -> M3 {
    [[1.0, g, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
}

/// The true stress at the shear `g` and what the point remembers then.
fn at(here: &Here, g: f64, before: &Memory) -> (V6, Memory) {
    let ask = Ask {
        large: true,
        stiffness: false,
        stressed: false,
        hours: 0.0,
    };
    let f = sheared(g);
    let c = product(&transposed(&f), &f);
    let (own, after) = at_once_at((&law(), here), &f, &c, before, ask);
    let stress = column(&turned(&f, &matrix(&own.stress)));
    (stress.map(|s| s / det(&f)), after)
}

/// Sheared by 1; `each` sees the stress of a step and the memory begun anew.
fn far(here: &Here, mut each: impl FnMut(f64, &V6, &Memory)) -> (V6, Memory) {
    let (mut stress, mut memory) = ([0.0; 6], Memory::NEW);
    for step in 1..=STEPS {
        let g = step as f64 / STEPS as f64;
        (stress, memory) = at(here, g, &memory);
        begin_anew_at(&mut memory, &sheared(g), law().shear(), here);
        each(g, &stress, &memory);
    }
    (stress, memory)
}

#[test]
fn before_any_motion_the_stress_is_the_one_given() {
    for times in [1.0, 2.0] {
        let (stress, memory) = at(&place(times, BEFORE), 0.0, &Memory::NEW);
        close(stress[5], BEFORE, 1e-9, "the shear stress");
        assert!(memory.start == UNIT && memory.gathered == 0.0);
    }
}

/// Far on the metal flows at `Y / sqrt 3` whatever was in it. The strain of the
/// stress before is all that is left of it: metal that had 100 MPa along the
/// shear flowed `100 / (G sqrt 3)` more, against it as much less.
#[test]
fn sheared_far_only_the_plastic_strain_tells_of_the_stress_before() {
    for times in [1.0, 2.0] {
        let sheared = |before: f64| far(&place(times, before), |_, _, _| {});
        let (plain, flowed) = sheared(0.0);
        let shear = times * law().shear();
        close(plain[5], YIELD / 3f64.sqrt(), 1e-4, "the shear stress");
        let whole = (1.0 - YIELD / 3f64.sqrt() / shear) / 3f64.sqrt();
        close(flowed.gathered, whole, 1e-3, "the plastic strain");
        for before in [BEFORE, -BEFORE] {
            let (stress, memory) = sheared(before);
            assert!((0..6).all(|k| (stress[k] - plain[k]).abs() < 1e-6 * YIELD));
            let equal = (1.5 * double(&stress, &stress)).sqrt();
            close(equal, YIELD, 1e-6, "the equal stress");
            let more = memory.gathered - flowed.gathered;
            close(
                more,
                before / shear / 3f64.sqrt(),
                1e-3,
                "what it flowed more",
            );
        }
    }
}

/// Asked again where it began anew a point gives the same stress and does not
/// flow; let go a little it answers with its own stiffness.
#[test]
fn beginning_anew_neither_loses_nor_repeats_the_stress_before() {
    for times in [1.0, 2.0] {
        let here = place(times, BEFORE);
        let (stress, memory) = far(&here, |g, stress, memory| {
            let (again, after) = at(&here, g, memory);
            assert!((0..6).all(|k| (again[k] - stress[k]).abs() < 1e-6 * YIELD));
            assert!((after.gathered - memory.gathered).abs() < 1e-9);
        });
        assert!(memory.start != UNIT);
        let back = 1e-3 / times;
        let (less, after) = at(&here, 1.0 - back, &memory);
        let shear = times * law().shear();
        close(stress[5] - less[5], shear * back, 1e-3, "what it lost");
        assert_eq!(after.gathered, memory.gathered);
    }
}
