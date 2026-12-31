// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bearings: their bounds, how many balls, estimated ratings.

use super::volume;
use crate::catalogue::{data, family, shape, size_for};
use crate::family::{Choice, Group};
use crate::search::find;

/// Every bearing fills its bore, outside and width, no more and no less.
#[test]
fn bearings_fill_their_boundary_dimensions() {
    let bearings = crate::catalogue::all().iter();
    for f in bearings.filter(|f| f.about().group == Group::Bearings) {
        for size in f.sizes() {
            let choice = Choice::new(f.about().id, size);
            let made = shape(&choice).unwrap();
            let d = data(&choice).unwrap();
            let reach = |v: &glam::DVec3| v.truncate().length();
            let points = &made.solid.vertices;
            let far = points.iter().map(reach).fold(0.0, f64::max);
            let high = points.iter().map(|v| v.z).fold(0.0, f64::max);
            let low = points.iter().map(|v| v.z).fold(f64::MAX, f64::min);
            let width = d.dimension("T").or(d.dimension("B")).unwrap();
            assert!(
                (2.0 * far - d.dimension("D").unwrap()).abs() < 1e-6,
                "{size}"
            );
            assert!(
                (high - width).abs() < 1e-6 && low.abs() < 1e-6,
                "{size}: {low} {high}"
            );
            // Without a cage and grease about half of the room is steel.
            let [bore, out] = ["d", "D"].map(|s| d.dimension(s).unwrap());
            let room = std::f64::consts::FRAC_PI_4 * (out * out - bore * bore) * width;
            let part = volume(&choice) / room;
            assert!((0.4..0.9).contains(&part), "{size}: {part}");
        }
    }
}

/// 6204 has eight balls, 6205 nine, 6308 eight.
#[test]
fn deep_groove_bearings_have_the_usual_count_of_balls() {
    for (size, balls) in [("6204", 8), ("6205", 9), ("6000", 7), ("6308", 8)] {
        let made = shape(&Choice::new("deep_groove_bearing", size)).unwrap();
        assert_eq!(made.solid.lumps.len(), balls + 2, "{size}");
    }
}

/// Against values three makers publish, which differ by up to 12 % among
/// themselves; kN.
#[test]
fn estimated_ratings_are_near_published_ones() {
    for (id, size, dynamic, at_rest) in [
        ("deep_groove_bearing", "6000", 4.75, 1.97),
        ("deep_groove_bearing", "6204", 13.5, 6.6),
        ("deep_groove_bearing", "6205", 14.6, 7.85),
        ("deep_groove_bearing", "6310", 62.0, 38.0),
        ("angular_contact_bearing", "7204B", 13.8, 7.65),
        ("angular_contact_bearing", "7210B", 41.0, 27.0),
    ] {
        let d = data(&Choice::new(id, size)).unwrap();
        let [c, c0] = [0, 1].map(|k| d.ratings[k].force / 1000.0);
        println!("{size}: {c:.1} {c0:.1} kN, published {dynamic} {at_rest}");
        assert!((c - dynamic).abs() < 0.15 * dynamic, "{size}: C {c}");
        assert!((c0 - at_rest).abs() < 0.15 * at_rest, "{size}: C0 {c0}");
        assert!(d.ratings.iter().all(|r| r.estimated));
    }
}

/// The distance of the pressure centre as published for 7204 B to 7220 B.
#[test]
fn pressure_centres_of_angular_contact_bearings() {
    for (size, a) in [("7204B", 21.0), ("7208B", 34.0), ("7220B", 76.0)] {
        let d = data(&Choice::new("angular_contact_bearing", size)).unwrap();
        assert!((d.dimension("a").unwrap() - a).abs() < 0.6, "{size}");
    }
}

#[test]
fn a_shaft_and_a_number_find_their_bearing() {
    assert_eq!(find("6204")[0], Choice::new("deep_groove_bearing", "6204"));
    assert_eq!(find("nu 205").len(), 0);
    let thrust = family("thrust_ball_bearing").unwrap();
    assert_eq!(size_for(thrust, "", 20.0), Some("51104"));
    assert_eq!(size_for(thrust, "", 23.0), None);
}

/// What is told of the inside is what is drawn: so many balls or rollers.
#[test]
fn the_row_inside_is_the_one_drawn() {
    for (id, size, length) in [
        ("deep_groove_bearing", "6205", false),
        ("angular_contact_bearing", "7204B", false),
        ("cylindrical_roller_bearing", "NU205", true),
        ("needle_bearing", "HK2016", true),
    ] {
        let family = family(id).unwrap();
        let row = family.rolling_row(size).unwrap();
        let made = shape(&Choice::new(id, size)).unwrap();
        // One ring of a needle cup, two of the others.
        let rings = made.solid.lumps.len() - row.count;
        assert_eq!(rings, if id == "needle_bearing" { 1 } else { 2 }, "{size}");
        assert_eq!(row.length.is_some(), length);
        assert!(row.element < row.circle);
    }
    let tapered = family("tapered_roller_bearing").unwrap();
    assert_eq!(tapered.rolling_row(tapered.sizes()[0]), None);
}
