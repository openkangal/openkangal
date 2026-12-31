// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;

/// The index at the line d and the Abbe number the maker's list gives.
#[test]
fn the_formulas_give_the_numbers_of_the_list() {
    let known = [
        ("N-BK7", 1.5168, 64.17),
        ("N-SK16", 1.62041, 60.32),
        ("N-LAK22", 1.65113, 55.89),
        ("N-BAF10", 1.67003, 47.11),
        ("F2", 1.62004, 36.37),
        ("N-F2", 1.62005, 36.43),
        ("N-SF5", 1.67271, 32.25),
        ("SF10", 1.72825, 28.41),
        ("N-SF11", 1.78472, 25.68),
        ("N-SF6", 1.80518, 25.36),
        ("N-LASF9", 1.85025, 32.17),
    ];
    for (name, index, abbe) in known {
        let m = Medium::from(glass(name).unwrap());
        assert!((m.index(LINE_D).unwrap() - index).abs() < 1e-5, "{name}");
        assert!((m.abbe().unwrap() - abbe).abs() < 0.02, "{name}");
    }
}

/// Fused silica at the line d: 1.45846 (Malitson's table).
#[test]
fn fused_silica_and_water_have_their_known_indices() {
    let index = |name: &str| Medium::from(glass(name).unwrap()).index(LINE_D).unwrap();
    assert!((index("Fused silica") - 1.45846).abs() < 1e-5);
    assert!((index("Water") - 1.3334).abs() < 2e-4);
    assert!((index("pmma") - 1.4906).abs() < 5e-4);
}

#[test]
fn an_index_and_an_abbe_number_give_themselves_back() {
    let m = Medium::of_numbers("a moulding plastic", 1.53, 56.0);
    assert!((m.index(LINE_D).unwrap() - 1.53).abs() < 1e-12);
    assert!((m.abbe().unwrap() - 56.0).abs() < 1e-9);
    // Close to a glass that has the same two numbers.
    let real = Medium::from(glass("nbk7").unwrap());
    let near = Medium::of_numbers("like it", real.index(LINE_D).unwrap(), real.abbe().unwrap());
    let off = |nm: f64| (real.index(nm).unwrap() - near.index(nm).unwrap()).abs();
    assert!([450.0, 550.0, 650.0].into_iter().all(|nm| off(nm) < 5e-4));
}

#[test]
fn a_colour_outside_what_was_measured_is_refused() {
    let m = Medium::from(glass("F2").unwrap());
    let refused = m.index(200.0).unwrap_err();
    assert_eq!(
        refused,
        OpticsError::Colour {
            glass: "F2".into(),
            nm: 200.0
        }
    );
    assert!(glass("unobtainium").is_none());
}

/// The formula with the maker's six numbers worked by hand at 546 nm; it is
/// the change with the air left as it is.
#[test]
fn the_index_follows_the_heat() {
    let m = Medium::from(glass("N-BK7").unwrap()).at(30.0);
    let each = m.index_by_heat(546.0740).unwrap();
    assert!((each - 1.624e-6).abs() < 2e-9, "{each}");
    let cold = m.clone().at(ROOM).index(LINE_D).unwrap();
    assert!((cold - 1.5168).abs() < 1e-5);
    let mut plain = Medium::constant("a gel", 1.4);
    plain.heat = Heat::Even(-1e-4);
    assert!((plain.at(120.0).index(500.0).unwrap() - 1.39).abs() < 1e-12);
}

#[test]
fn a_long_way_costs_light() {
    let mut m = Medium::constant("a grey glass", 1.5);
    m.loss = 0.1;
    assert!((m.left_after(10.0) - (-1.0f64).exp()).abs() < 1e-15);
}
