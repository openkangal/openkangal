// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rows of short dipoles, whose pattern across them is even: what is seen is
//! the row alone.

use super::super::tests::{dipole, far};
use super::super::{cut, pattern};
use super::*;

/// 1/mm; a wave of 314 mm.
const K: f64 = 0.02;
const WAVE: f64 = TAU / K;

fn row(count: usize, apart: f64, taper: Taper) -> Lattice {
    let own = |axis, count| Row { axis, count, apart };
    Lattice {
        rows: [own(0, count), own(1, 1)],
        towards: [0.5 * PI, 0.5 * PI],
        taper,
    }
}

/// `sin²(N x) / sin² x`: ten half a wave apart have their first zeros where
/// `sin = 2 / N`, a width of 10.2° and a first side lobe at -12.97 dB.
#[test]
fn an_even_row() {
    let ten = row(10, 0.5 * WAVE, Taper::Even);
    let ray = |angle: f64| [angle.sin(), angle.cos(), 0.0];
    assert!((array_factor(&ten, K, ray(0.0)) - 100.0).abs() < 1e-9);
    assert!(array_factor(&ten, K, ray(0.2f64.asin())) < 1e-20);
    let one = far(vec![dipole([0.0; 3], 2)], Vec::new());
    let all = array_pattern(&one, &pattern(&one, 60), &ten);
    let b = all.beams[0].unwrap();
    assert!((b.width.unwrap().to_degrees() - 10.2).abs() < 0.1, "{b:?}");
    assert!(
        (10.0 * b.lobe.unwrap().log10() + 12.97).abs() < 0.05,
        "{b:?}"
    );
    assert!(all.beams[1].is_none() && !all.repeats);
    assert!((all.strongest[0] - 0.5 * PI).abs() < 1e-3);
}

/// One antenna in a row of one is itself; two a wave apart send a second
/// beam along the row.
#[test]
fn a_row_of_one_and_one_too_wide() {
    let one = far(vec![dipole([0.0; 3], 2)], Vec::new());
    let alone = pattern(&one, 60);
    let same = array_pattern(&one, &alone, &row(1, WAVE, Taper::Even));
    assert!((same.directivity / alone.over_even(alone.power) - 1.0).abs() < 1e-9);
    assert!(array_pattern(&one, &alone, &row(2, WAVE, Taper::Even)).repeats);
    assert_eq!(cut(&one, 0.0, 4).len(), 5);
}

/// All side lobes as far down as asked for, and a wider beam.
#[test]
fn equal_side_lobes() {
    let one = far(vec![dipole([0.0; 3], 2)], Vec::new());
    let alone = pattern(&one, 60);
    let of = |taper| array_pattern(&one, &alone, &row(10, 0.5 * WAVE, taper));
    let (even, low) = (of(Taper::Even), of(Taper::EqualLobes(26.0)));
    let (a, b) = (even.beams[0].unwrap(), low.beams[0].unwrap());
    assert!((10.0 * b.lobe.unwrap().log10() + 26.0).abs() < 0.05);
    assert!(b.width > a.width && low.directivity < even.directivity);
    // The polynomial taken apart by hand with more digits than the tables of
    // C. A. Balanis, example 6.9, which rounds on the way.
    let own = drives(10, Taper::EqualLobes(26.0));
    for (w, known) in own
        .iter()
        .zip([0.361_08, 0.489_44, 0.710_58, 0.895_01, 1.0])
    {
        assert!((w - known).abs() < 1e-4, "{own:?}");
    }
    let odd = drives(7, Taper::EqualLobes(30.0));
    assert!((odd[0] - odd[6]).abs() < 1e-12 && odd[3] == 1.0);
}

/// Steered 30° aside the beam goes there.
#[test]
fn a_steered_row() {
    let one = far(vec![dipole([0.0; 3], 2)], Vec::new());
    let mut lattice = row(16, 0.5 * WAVE, Taper::Even);
    lattice.towards[1] = PI / 3.0;
    let all = array_pattern(&one, &pattern(&one, 60), &lattice);
    assert!((all.strongest[1] - PI / 3.0).abs() < 2e-3, "{all:?}");
}
