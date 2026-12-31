// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the magnetic values of the built-in library
//! (docs/design/material-data.md, "Sources").

use crate::*;

fn find(name: &str) -> Material {
    builtin::find(name).unwrap()
}

#[test]
fn electrical_steel_gives_the_points_of_its_table() {
    let points = find("Electrical steel M270-35A");
    let points = points.magnetization_at(ROOM_TEMPERATURE).unwrap();
    // 1.5 T of polarization at 1700 A/m, and 2.1 mT of empty space.
    let own = points.iter().find(|p| (p[0] - 1.7).abs() < 1e-9).unwrap();
    assert!((own[1] - 1.502_136e-6).abs() < 1e-11, "{own:?}");
    assert_eq!(points[0], [0.0, 0.0]);
    let better = find("Electrical steel M530-50A");
    let better = better.magnetization_at(ROOM_TEMPERATURE).unwrap();
    assert!(better[10][0] > points[10][0], "more field for 1 T");
}

#[test]
fn a_magnet_grows_weaker_with_heat_and_ends_with_its_grade() {
    let m = find("Magnet NdFeB N42");
    let hot = 353.15;
    assert!((m.remanence_at(ROOM_TEMPERATURE).unwrap() - 1.315e-6).abs() < 1e-12);
    assert!((m.remanence_at(hot).unwrap() / 1.315e-6 - 0.928).abs() < 1e-3);
    // 0.618 % of the coercivity for each of 60 degrees.
    let left = m.coercivity_at(hot).unwrap() / m.coercivity_at(ROOM_TEMPERATURE).unwrap();
    assert!((left - 0.6292).abs() < 1e-3, "{left}");
    assert!(m.remanence_at(hot + 5.0).is_err());
    assert_eq!(m.permeability_at(hot).unwrap(), 1.03);
}

#[test]
fn metals_without_iron_are_as_empty_space() {
    for name in ["Copper Cu-ETP", "Aluminium 7075-T6", "Titanium Ti-6Al-4V"] {
        let m = find(name);
        assert_eq!(m.permeability_at(ROOM_TEMPERATURE).unwrap(), 1.0, "{name}");
    }
    let mild = find("Steel S235");
    assert_eq!(
        mild.quality(Property::Magnetization),
        Some(Quality::Estimated)
    );
    assert!(!find("Steel C45").has(Property::Magnetization));
}

#[test]
fn a_curve_is_kept_in_the_file_and_taken_over_as_a_whole() {
    let mild = find("Steel S235");
    let text = serde_json::to_string(&mild).unwrap();
    assert_eq!(serde_json::from_str::<Material>(&text).unwrap(), mild);
    let mut other = mild.clone();
    other.clear(Property::Magnetization);
    assert!(!other.has(Property::Magnetization));
    assert!(other.magnetization_at(ROOM_TEMPERATURE).is_err());
}
