// SPDX-License-Identifier: AGPL-3.0-or-later
//! Modelled threads and springs.

use super::volume;
use crate::catalogue::{data, mass, shape};
use crate::family::{Choice, ThreadLook};
use std::f64::consts::PI;

fn modelled(choice: Choice) -> Choice {
    Choice {
        thread: ThreadLook::Modelled,
        ..choice
    }
}

/// The groove cut takes what the mass of the plain part leaves out.
#[test]
fn a_modelled_thread_weighs_as_much_as_a_cosmetic_one() {
    for plain in [
        Choice::new("hexagon_screw", "M4").long(8.0),
        Choice::new("hexagon_nut", "M4"),
    ] {
        let cut = modelled(plain.clone());
        let made = shape(&cut).unwrap();
        assert_eq!(kangal_kernel::check_solid(&made.solid), Ok(()), "{plain:?}");
        assert!(volume(&cut) < volume(&plain));
        let (a, b) = (mass(&plain).unwrap(), mass(&cut).unwrap());
        assert!((a - b).abs() < 0.03 * a, "{plain:?}: {a} {b}");
    }
}

/// Volume of the wire: its section times the length of the coil.
#[test]
fn a_spring_is_its_wire_wound_up() {
    let choice = Choice::new("compression_spring", "").long(50.0);
    let d = data(&choice).unwrap();
    let of = |s| d.dimension(s).unwrap();
    let made = shape(&choice).unwrap();
    assert_eq!(kangal_kernel::check_solid(&made.solid), Ok(()));
    let turns = of("n") + 2.0;
    let around = PI * of("D") * turns;
    let coil = around.hypot(50.0);
    let expected = PI / 4.0 * of("d").powi(2) * coil;
    let found = volume(&choice);
    // The section stands along the axis, not square to the wire: a little
    // less wire than wound.
    assert!((found - expected).abs() < 0.02 * expected, "{found}");
    // 81500 * 2^4 / (8 * 16^3 * 6)
    assert!((of("R") - 6.632).abs() < 0.001);
}

#[test]
fn a_spring_that_cannot_be_wound_is_refused() {
    let spring = |key, value| {
        let c = Choice::new("compression_spring", "")
            .long(50.0)
            .with(key, value);
        shape(&c).unwrap_err().to_string()
    };
    assert!(spring("mean", 4.0).contains("3 to 25"));
    // 2 (1 + 2 1.03) + 40 x 2.06 = 88.52, and 6.12 + 40 x 16 = 646.12.
    assert!(spring("coils", 40.0).contains("from 88.6 to 646.1 mm"));
}

/// Every wire, coil and number of coils has a length it is made in.
#[test]
fn a_spring_of_other_values_gets_a_length_that_fits() {
    for (wire, mean, coils) in [(0.5, 5.0, 3.5), (2.0, 6.0, 1.0), (4.0, 40.0, 12.0)] {
        let choice = Choice::new("compression_spring", "")
            .with("wire", wire)
            .with("mean", mean)
            .with("coils", coils);
        let made = shape(&choice).unwrap();
        assert_eq!(
            kangal_kernel::check_solid(&made.solid),
            Ok(()),
            "{choice:?}"
        );
    }
}

/// The volume of the wire of the two other springs: its section times the
/// length of coils, bends, hooks and legs.
#[test]
fn hooks_and_legs_are_wire_too() {
    let section = PI / 4.0 * 4.0;
    let coils = |n: f64| n * (16.0 * PI).hypot(1.01 * 2.0);
    let hook = 8f64.hypot(5.0);
    let pull = 2.0 * (0.5 * PI * 5.0 + PI * hook);
    for (id, more) in [("extension_spring", pull), ("torsion_spring", 60.0)] {
        let choice = Choice::new(id, "");
        let made = shape(&choice).unwrap();
        assert_eq!(kangal_kernel::check_solid(&made.solid), Ok(()), "{id}");
        let (found, wanted) = (volume(&choice), section * (coils(6.0) + more));
        assert!(
            (found - wanted).abs() < 0.01 * wanted,
            "{id}: {found} {wanted}"
        );
    }
}

/// Teeth on demand, plain else; both weigh about the same.
#[test]
fn a_gear_gets_its_teeth_on_demand() {
    let plain = Choice::new("spur_gear", "");
    let cut = modelled(plain.clone());
    let made = shape(&cut).unwrap();
    assert_eq!(kangal_kernel::check_solid(&made.solid), Ok(()));
    // Six faces to a tooth, the bore and both ends.
    assert_eq!(made.solid.faces.len(), 6 * 20 + 3);
    assert!((volume(&cut) / volume(&plain) - 1.0).abs() < 0.06);
}
