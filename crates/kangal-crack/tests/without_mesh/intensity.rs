// SPDX-License-Identifier: AGPL-3.0-or-later
//! K1 by formula against exact solutions and printed tables.

use super::{long, near, ENDLESS};
use kangal_crack::hand::{along_front, doubts, specimen, stress_intensity};
use kangal_crack::{Crack, CrackError, Doubt, Shape, Split, Stress, Wall};
use std::f64::consts::{FRAC_PI_2, PI};

fn bent(bending: f64) -> Stress {
    Stress::Split(Split {
        membrane: 0.0,
        bending,
    })
}

#[test]
fn a_round_crack_deep_inside() {
    let crack = Crack::new(Shape::Embedded, 2.0, 2.0);
    for [_, k] in along_front(&crack, &ENDLESS, &Stress::even(100.0)).unwrap() {
        near(k, specimen::penny(100.0, 2.0), 2e-3);
    }
}

/// Irwin 1962: the ends of an ellipse differ by the root of its proportions.
#[test]
fn a_flat_ellipse_deep_inside() {
    let crack = Crack::new(Shape::Embedded, 1.0, 4.0);
    let k = |angle| stress_intensity(&crack, &ENDLESS, &Stress::even(1.0), angle).unwrap();
    near(k(0.0) / k(FRAC_PI_2), 0.5, 1e-6);
    // The complete elliptic integral of the second kind for 1 to 4.
    near(k(FRAC_PI_2), PI.sqrt() / 1.072_30, 2e-3);
}

/// An endless line at the face of a half space: 1.1215.
#[test]
fn a_long_scratch() {
    let crack = Crack::new(Shape::Surface, 1.0, 1e4);
    let k = stress_intensity(&crack, &ENDLESS, &Stress::even(1.0), FRAC_PI_2).unwrap();
    near(k, 1.1215 * PI.sqrt(), 0.01);
}

/// Half through a wall such a line is the crack at the side of a strip.
#[test]
fn a_long_groove_is_an_edge_crack() {
    let wall = Wall {
        thickness: 10.0,
        ..ENDLESS
    };
    let groove = Crack::new(Shape::Surface, 5.0, 5e4);
    let strip = Wall {
        width: 10.0,
        ..ENDLESS
    };
    let side = Crack::new(Shape::Edge, 0.0, 5.0);
    let pull = Stress::even(1.0);
    let k = stress_intensity(&groove, &wall, &pull, FRAC_PI_2).unwrap();
    near(
        k,
        stress_intensity(&side, &strip, &pull, 0.0).unwrap(),
        0.05,
    );
}

/// Finite element results for a quarter ellipse under bending, table 2 of
/// NASA TM-85793: `K / (S sqrt(pi a / Q))` at 0, 45 and 90 degrees for a
/// depth of 0.2 and 0.5 of the wall.
#[test]
fn a_corner_crack_that_is_bent() {
    let table = [
        (0.2, [[0.522, 0.609], [0.801, 0.746], [0.876, 0.750]]),
        (0.4, [[0.740, 0.799], [0.785, 0.632], [0.846, 0.569]]),
        (1.0, [[1.084, 1.046], [0.838, 0.547], [0.839, 0.407]]),
    ];
    for (slender, rows) in table {
        for (i, row) in rows.iter().enumerate() {
            for (deep, expected) in [0.2, 0.5].into_iter().zip(row) {
                let wall = Wall {
                    thickness: 10.0,
                    ..ENDLESS
                };
                let depth = 10.0 * deep;
                let crack = Crack::new(Shape::Corner, depth, depth / slender);
                let angle = FRAC_PI_2 * i as f64 / 2.0;
                let k = stress_intensity(&crack, &wall, &bent(1.0), angle).unwrap();
                let q: f64 = 1.0 + 1.464 * f64::powf(slender, 1.65);
                let found = k / (PI * depth / q).sqrt();
                assert!(
                    (found - expected).abs() < 0.08,
                    "{slender} {deep} {angle}: {found}, expected {expected}"
                );
            }
        }
    }
}

/// The formulas change where length and depth are the same.
#[test]
fn both_halves_of_a_formula_meet() {
    let wall = Wall {
        thickness: 20.0,
        width: 200.0,
        hole: 10.0,
    };
    let both = Stress::Split(Split {
        membrane: 100.0,
        bending: 40.0,
    });
    for shape in Shape::ALL.into_iter().filter(|s| s.is_curved()) {
        for angle in [0.0, 0.7, FRAC_PI_2] {
            let k = |length| {
                let crack = Crack::new(shape, 5.0, length);
                stress_intensity(&crack, &wall, &both, angle).unwrap()
            };
            near(k(5.0 - 1e-6), k(5.0 + 1e-6), 0.01);
        }
    }
}

#[test]
fn cracks_from_a_hole() {
    let pull = Stress::even(1.0);
    let k = |both_sides, length| {
        let crack = Crack {
            both_sides,
            ..Crack::new(Shape::HoleThrough, 0.0, length)
        };
        stress_intensity(&crack, &ENDLESS, &pull, 0.0).unwrap() / (PI * length).sqrt()
    };
    // A short one sees three times the stress at a face, one much longer than
    // the hole takes the hole along.
    for both in [false, true] {
        near(k(both, 1e-3), 3.0 * 1.1215, 0.01);
    }
    near(k(true, 5e3), 1.0, 0.01);
    near(k(false, 5e3), 0.5_f64.sqrt(), 0.01);
    assert!(k(false, 10.0) < k(true, 10.0));
}

/// J. C. Newman, NASA TN D-6376 (1971), an endless plate pulled one way, for
/// a crack that reaches out to `a` radii. Two cracks: table I, whose numbers
/// are for `sqrt(pi a)`. One: as printed by J. Yu, thesis, Carleton
/// University (2006), table 4.8, for `sqrt(pi (a - r))`.
#[test]
fn cracks_from_a_hole_agree_with_a_numerical_solution() {
    let factor = |both_sides, a: f64| {
        let crack = Crack {
            both_sides,
            ..Crack::new(Shape::HoleThrough, 0.0, ENDLESS.hole * (a - 1.0))
        };
        let k = stress_intensity(&crack, &ENDLESS, &Stress::even(1.0), 0.0).unwrap();
        k / (PI * crack.length).sqrt()
    };
    for (a, two) in [
        (1.01, 0.3256),
        (1.1, 0.84),
        (1.3, 1.0358),
        (1.8, 1.0495),
        (4.0, 1.0077),
    ] {
        near(factor(true, a), two * f64::sqrt(a / (a - 1.0)), 0.025);
    }
    for (a, one) in [
        (1.1, 2.79),
        (1.2, 2.3528),
        (1.6, 1.6357),
        (2.0, 1.3667),
        (2.8, 1.1141),
        (4.0, 0.943),
    ] {
        near(factor(false, a), one, 0.03);
    }
}

/// The other formula in use for a crack from one side of a strip, a series
/// that holds up to 0.6 of the width (NASA TM-103591, 3.4.1).
#[test]
fn a_crack_from_one_side_agrees_with_the_series() {
    let strip = Wall {
        width: 100.0,
        ..ENDLESS
    };
    for x in [0.1, 0.2, 0.3, 0.4, 0.5, 0.6] {
        let crack = Crack::new(Shape::Edge, 0.0, 100.0 * x);
        let k = stress_intensity(&crack, &strip, &Stress::even(1.0), 0.0).unwrap();
        let series = 1.122 + x * (-0.231 + x * (10.55 + x * (-21.71 + x * 30.382)));
        near(k / (PI * crack.length).sqrt(), series, 0.01);
    }
}

/// Hole and crack over more than half of the width: said.
#[test]
fn a_through_crack_at_a_hole_names_a_narrow_wall() {
    let wall = Wall {
        thickness: 10.0,
        width: 80.0,
        hole: 10.0,
    };
    let of = |length| {
        let crack = Crack::new(Shape::HoleThrough, 0.0, length);
        doubts(&crack, &wall, &Stress::even(1.0))
    };
    assert!(of(9.0).is_empty());
    assert_eq!(of(12.0), [Doubt::Wide]);
}

#[test]
fn one_corner_crack_at_a_hole_is_milder_than_two() {
    let wall = Wall {
        thickness: 10.0,
        width: 200.0,
        hole: 10.0,
    };
    let k = |both_sides| {
        let crack = Crack {
            both_sides,
            ..Crack::new(Shape::HoleCorner, 3.0, 3.0)
        };
        stress_intensity(&crack, &wall, &Stress::even(1.0), 0.5).unwrap()
    };
    assert!(k(false) < k(true) && k(false) > 0.9 * k(true));
}

/// The factor ASTM E399 prints for a crack of half the width: 9.66.
#[test]
fn a_compact_test_piece() {
    near(specimen::compact(1.0, 1.0, 1.0, 0.5), 9.66, 1e-3);
}

/// A course that is a straight line is the same as its two parts.
#[test]
fn a_course_of_stress_becomes_a_line() {
    let wall = Wall {
        thickness: 20.0,
        width: 200.0,
        hole: 0.0,
    };
    let crack = Crack::new(Shape::Surface, 4.0, 8.0);
    let line = Stress::Course(vec![[0.0, 150.0], [20.0, 50.0]]);
    let parts = Stress::Split(Split {
        membrane: 100.0,
        bending: 50.0,
    });
    let k = |s: &Stress| stress_intensity(&crack, &wall, s, FRAC_PI_2).unwrap();
    near(k(&line), k(&parts), 1e-9);
    // Beside a notch only what is near the crack counts.
    let notch = Stress::Course(vec![[0.0, 150.0], [4.0, 130.0], [5.0, 50.0], [20.0, 50.0]]);
    near(k(&notch), k(&line), 1e-9);
}

#[test]
fn what_makes_no_case_is_said() {
    let wall = Wall {
        thickness: 10.0,
        width: 50.0,
        hole: 0.0,
    };
    let pull = Stress::even(1.0);
    let k = |crack| stress_intensity(&crack, &wall, &pull, 0.0);
    let new = Crack::new;
    assert_eq!(k(new(Shape::Surface, 11.0, 5.0)), Err(CrackError::TooDeep));
    assert_eq!(k(new(Shape::Through, 0.0, 25.0)), Err(CrackError::TooLong));
    assert!(matches!(
        k(new(Shape::HoleCorner, 1.0, 1.0)),
        Err(CrackError::Input(_))
    ));
    assert!(k(long(f64::NAN)).is_err());
    let deep = new(Shape::Surface, 9.0, 9.0);
    assert_eq!(doubts(&deep, &wall, &pull), [Doubt::NearlyThrough]);
}
