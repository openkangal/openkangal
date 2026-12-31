// SPDX-License-Identifier: AGPL-3.0-or-later
//! Steel profiles against published areas and masses.

use super::volume;
use crate::catalogue::mass;
use crate::family::Choice;

fn check(id: &str, published: &[(&str, f64)], part: f64, value: impl Fn(&Choice) -> f64) {
    for (size, expected) in published {
        let found = value(&Choice::new(id, size).long(1000.0));
        let off = (found - expected).abs() / expected;
        println!("{id} {size}: {found:.2}, published {expected}");
        assert!(off < part, "{id} {size}: {found} instead of {expected}");
    }
}

/// cm².
fn area(choice: &Choice) -> f64 {
    volume(choice) / 1e5
}

fn kilograms(choice: &Choice) -> f64 {
    mass(choice).unwrap()
}

/// The areas pin down the radii as well.
#[test]
fn beams_have_their_published_area() {
    let ipe = [
        ("80", 7.64),
        ("100", 10.32),
        ("160", 20.09),
        ("200", 28.48),
        ("240", 39.12),
        ("330", 62.61),
        ("400", 84.46),
    ];
    check("beam_ipe", &ipe, 0.002, area);
    let hea = [("300", 88.3)];
    check("beam_hea", &hea, 0.01, kilograms);
    let heb = [
        ("100", 20.4),
        ("120", 26.7),
        ("140", 33.7),
        ("160", 42.6),
        ("180", 51.2),
        ("200", 61.3),
        ("220", 71.5),
        ("240", 83.2),
        ("260", 93.0),
        ("280", 103.0),
        ("300", 117.0),
        ("320", 127.0),
        ("340", 134.0),
    ];
    check("beam_heb", &heb, 0.006, kilograms);
    let upn = [
        ("80", 11.0),
        ("100", 13.5),
        ("120", 17.0),
        ("160", 24.0),
        ("200", 32.2),
        ("300", 58.8),
        ("320", 75.8),
        ("350", 77.3),
        ("400", 91.5),
    ];
    check("channel_upn", &upn, 0.01, area);
}

#[test]
fn angles_and_tees() {
    let angles = [
        ("20x20x3", 1.12),
        ("25x25x3", 1.42),
        ("25x25x4", 1.85),
        ("40x40x4", 3.08),
        ("50x50x5", 4.80),
        ("50x50x6", 5.69),
        ("60x60x8", 9.03),
        ("80x80x8", 12.3),
        ("100x100x10", 19.2),
        ("120x120x12", 27.5),
        ("150x150x15", 43.0),
        ("200x200x20", 76.3),
    ];
    check("angle_equal", &angles, 0.006, area);
    // Published with 2 % for rolling.
    let tees = [("40", 3.02), ("60", 6.35), ("80", 10.9), ("100", 16.7)];
    check("tee_equal", &tees, 0.02, |c| 1.02 * kilograms(c));
}

#[test]
fn hollow_sections() {
    let square = [
        ("50x50x2", 3.737),
        ("50x50x5", 8.356),
        ("80x80x4", 11.75),
        ("100x100x6", 21.63),
        ("200x200x5", 38.36),
    ];
    check("tube_square", &square, 0.002, area);
    let rectangular = [
        ("60x40x3", 5.408),
        ("100x50x4", 10.95),
        ("200x100x6", 33.63),
    ];
    check("tube_rectangular", &rectangular, 0.002, area);
}

/// Published areas and the middles worked out by hand, from the back of each
/// leg.
#[test]
fn unequal_angles() {
    let areas = [("80x40x6", 6.89), ("100x50x8", 11.5), ("100x50x10", 14.1)];
    check("angle_unequal", &areas, 0.005, area);
    let middles = [
        ("80x40x6", [2.854, 0.884]),
        ("100x50x8", [3.587, 1.125]),
        ("100x50x10", [3.673, 1.204]),
    ];
    for (size, [up, along]) in middles {
        let choice = Choice::new("angle_unequal", size).long(1000.0);
        let shape = crate::catalogue::shape(&choice).unwrap();
        let middle = kangal_kernel::measure::solid_properties(&shape.solid)
            .unwrap()
            .centroid;
        let of = |s| {
            crate::catalogue::data(&choice)
                .unwrap()
                .dimension(s)
                .unwrap()
        };
        // The section is drawn about the middle of its rectangle; cm.
        let found = [
            0.1 * (middle.y + 0.5 * of("h")),
            0.1 * (middle.x + 0.5 * of("b")),
        ];
        assert!((found[0] - up).abs() < 0.001, "{size} {found:?}");
        assert!((found[1] - along).abs() < 0.001, "{size} {found:?}");
    }
}

#[test]
fn pipes_and_bars() {
    let pipes = [
        ("21.3x2.77", 1.27),
        ("33.4x3.38", 2.50),
        ("60.3x3.91", 5.44),
        ("114.3x6.02", 16.08),
    ];
    check("pipe_schedule_40", &pipes, 0.005, kilograms);
    check("bar_hexagon", &[("17", 2.502_813)], 1e-6, area);
    check("bar_square", &[("20", 3.14)], 1e-6, kilograms);
}
