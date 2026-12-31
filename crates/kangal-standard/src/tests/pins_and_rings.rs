// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pins, retaining rings, keys, O-rings: volumes, fits, the size that
//! belongs to a hole or shaft.

use super::{choices, volume};
use crate::catalogue::{data, family, size_for};
use crate::family::Choice;
use crate::part::{Data, Groove};
use std::f64::consts::PI;

fn each(id: &str, look: impl Fn(&Choice, &Data)) {
    for choice in choices(family(id).unwrap()) {
        look(&choice, &data(&choice).unwrap());
    }
}

fn of(d: &Data, symbol: &str) -> f64 {
    d.dimension(symbol).unwrap()
}

fn same(found: f64, expected: f64, part: f64, choice: &Choice) {
    let off = (found - expected).abs() / expected;
    assert!(off < part, "{choice:?}: {found} instead of {expected}");
}

#[test]
fn spring_pins_and_parallel_pins() {
    each("spring_pin", |c, d| {
        let (outer, wall) = (of(d, "d"), of(d, "s"));
        let ring = PI * (outer - wall) * wall;
        let slot = 0.08 * outer * wall;
        same(volume(c), (ring - slot) * of(d, "l"), 0.002, c);
        // It has to be pressed into its hole.
        let before = &d.dimensions[1];
        let least = before.value + before.limits.unwrap()[1];
        assert!(least > outer + d.dimensions[0].limits.unwrap()[0], "{c:?}");
    });
    each("parallel_pin", |c, d| {
        let full = PI / 4.0 * of(d, "d").powi(2) * of(d, "l");
        let part = volume(c) / full;
        assert!((0.93..1.0).contains(&part), "{c:?}: {part}");
        // m6 is above the nominal diameter: a tight fit in H7.
        assert!(d.dimensions[0].limits.unwrap()[1] > 0.0, "{c:?}");
    });
}

#[test]
fn keys_fill_their_keyways() {
    each("parallel_key", |c, d| {
        let (b, h, l) = (of(d, "b"), of(d, "h"), of(d, "l"));
        let outline = b * (l - b) + PI / 4.0 * b * b;
        same(volume(c), outline * h, 1e-6, c);
        // A little air above the key.
        let air = of(d, "t1") + of(d, "t2") - h;
        assert!((0.1..=0.45).contains(&air), "{c:?}: {air}");
    });
    each("disc_key", |c, d| {
        let (r, h) = (0.5 * of(d, "d"), of(d, "h"));
        let half = (1.0 - h / r).acos();
        let segment = r * r * (half - half.sin() * half.cos());
        same(volume(c), segment * of(d, "b"), 1e-6, c);
        let chord = 2.0 * r * half.sin();
        // The published length is that of the longest line, a little more
        // than the edge at the top when the key is lower than the radius.
        assert!(
            of(d, "l") <= 2.0 * r && chord <= of(d, "l") + 0.35,
            "{c:?}: {chord}"
        );
        let air = of(d, "t1") + of(d, "t2") - h;
        assert!((0.1..=0.3).contains(&air), "{c:?}: {air}");
    });
}

#[test]
fn rings_sit_in_their_grooves() {
    for (id, bore) in [("shaft_ring", false), ("bore_ring", true)] {
        let mut last = 0.0;
        each(id, |c, d| {
            let (d1, d2, d3) = (of(d, "d1"), of(d, "d2"), of(d, "d3"));
            // Sprung: narrower than its groove on a shaft, wider in a bore.
            let deep = if bore {
                d2 > d1 && d3 > d2
            } else {
                d2 < d1 && d3 < d2
            };
            assert!(deep, "{c:?}");
            assert!(of(d, "m") > of(d, "s"), "{c:?}");
            // The hole for the pliers leaves a wall in the ear.
            assert!(of(d, "d5") < 0.7 * of(d, "a"), "{c:?}");
            // It reaches out of the groove.
            let wide = of(d, "b");
            assert!(wide > 0.5 * (d1 - d2).abs(), "{c:?}");
            let ring = PI * (d2 + if bore { -wide } else { wide }) * wide * of(d, "s");
            let part = volume(c) / ring;
            assert!((0.6..1.5).contains(&part), "{c:?}: {part}");
        });
        for choice in choices(family(id).unwrap()) {
            let d1 = of(&data(&choice).unwrap(), "d1");
            assert!(d1 > last);
            last = d1;
        }
    }
}

#[test]
fn o_rings_are_tori_and_their_grooves_squeeze_them() {
    each("o_ring", |c, d| {
        let (d1, d2) = (of(d, "d1"), of(d, "d2"));
        same(volume(c), PI * PI / 4.0 * d2 * d2 * (d1 + d2), 1e-6, c);
        let [t, b] = [of(d, "t"), of(d, "b1")];
        // Squeezed by 15 to 30 %, the groove at most 90 % full.
        assert!((0.7..0.85).contains(&(t / d2)), "{c:?}");
        assert!(PI / 4.0 * d2 * d2 < 0.9 * t * b, "{c:?}");
    });
    // Published grooves of resting seals: depth and width, mm.
    for (section, t, b) in [
        ("1.78", 1.295, 2.41),
        ("2.62", 2.085, 3.61),
        ("3.53", 2.845, 4.80),
        ("5.33", 4.355, 7.19),
        ("6.99", 5.78, 9.58),
    ] {
        let d = data(&Choice::new("o_ring", section)).unwrap();
        assert!((of(&d, "t") - t).abs() < 0.03 * t, "{section}");
        assert!((of(&d, "b1") - b).abs() < 0.03 * b, "{section}");
    }
}

#[test]
fn a_hole_or_shaft_proposes_the_size() {
    let size = |id: &str, diameter| size_for(family(id).unwrap(), "", diameter);
    // A clearance hole and a tapped one.
    assert_eq!(size("hexagon_screw", 9.0), Some("M8"));
    assert_eq!(size("socket_head_screw", 6.8), Some("M8"));
    assert_eq!(size("plain_washer", 12.0), Some("M12"));
    assert_eq!(size("parallel_key", 25.0), Some("8x7"));
    assert_eq!(size("shaft_ring", 20.0), Some("20"));
    assert_eq!(size("shaft_ring", 47.0), Some("48"));
    let d = data(&Choice::new("shaft_ring", "20")).unwrap();
    let groove = Groove::Round {
        floor: 19.0,
        width: 1.3,
        to_end: 1.5,
    };
    assert_eq!(d.grooves, vec![groove]);
}
