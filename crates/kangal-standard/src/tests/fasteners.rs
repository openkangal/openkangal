// SPDX-License-Identifier: AGPL-3.0-or-later
//! Screws, nuts and washers fit each other, their holes and what a user
//! types.

use crate::catalogue::{all, data};
use crate::family::{Choice, Group};
use crate::part::Matching;
use crate::search::find;

fn size_of(family: &str, size: &str, symbol: &str) -> f64 {
    let d = data(&Choice::new(family, size)).unwrap();
    d.dimension(symbol)
        .unwrap_or_else(|| panic!("{family} {size} {symbol}"))
}

/// Each table rises from row to row in every dimension it gives.
#[test]
fn the_tables_rise_with_the_size() {
    let same_length = ["l", "b", "b2"];
    for family in all()
        .iter()
        .filter(|f| [Group::Screws, Group::Nuts, Group::Washers].contains(&f.about().group))
    {
        let id = family.about().id;
        let rows: Vec<_> = family
            .sizes()
            .iter()
            .map(|s| data(&Choice::new(id, s)).unwrap().dimensions)
            .collect();
        for w in rows.windows(2) {
            for (a, b) in w[0].iter().zip(&w[1]) {
                assert_eq!(a.symbol, b.symbol);
                let rises = a.value <= b.value || same_length.contains(&a.symbol);
                assert!(rises, "{id}: {} {} {}", a.symbol, a.value, b.value);
            }
        }
    }
}

#[test]
fn heads_cover_their_holes_and_washers_go_over_the_shank() {
    for (family, head) in [
        ("hexagon_screw", "s"),
        ("hexagon_bolt", "s"),
        ("socket_head_screw", "dk"),
        ("low_head_screw", "dk"),
        ("countersunk_screw", "dk"),
        ("button_head_screw", "dk"),
        ("hexagon_nut", "s"),
        ("coupling_nut", "s"),
    ] {
        let sizes = crate::catalogue::family(family).unwrap().sizes();
        for size in sizes {
            let d = data(&Choice::new(family, size)).unwrap();
            let thread = d.thread.as_ref().unwrap();
            let holes = thread
                .clearance
                .unwrap_or_else(|| panic!("holes of {size}"));
            assert!(holes[0] > thread.size.diameter && holes[0] < holes[1] && holes[1] < holes[2]);
            assert!(d.dimension(head).unwrap() > holes[1], "{family} {size}");
            assert!(thread.tap_drill < thread.size.diameter);
            for m in &d.matching {
                if let Matching::Washer(w) = m {
                    let inner = size_of(&w.family, &w.size, "d1");
                    let outer = size_of(&w.family, &w.size, "d2");
                    assert!(inner > thread.size.diameter, "{size}");
                    assert!(outer > holes[1], "{size}");
                }
            }
        }
    }
}

/// Sockets are not deeper than the head and leave a wall around them.
#[test]
fn sockets_stay_inside_their_heads() {
    for family in [
        "socket_head_screw",
        "low_head_screw",
        "countersunk_screw",
        "button_head_screw",
    ] {
        for size in crate::catalogue::family(family).unwrap().sizes() {
            let of = |symbol| size_of(family, size, symbol);
            assert!(of("t") < of("k"), "{family} {size}");
            assert!(1.1548 * of("s") < 0.92 * of("dk"), "{family} {size}");
        }
    }
}

#[test]
fn designations_read_as_on_an_order() {
    let d = data(&Choice::new("hexagon_screw", "M8").long(30.0)).unwrap();
    assert_eq!(d.designation, "Hexagon head screw ISO 4017 - M8 x 30 - 8.8");
    let nut = Matching::Nut(Choice::new("hexagon_nut", "M8").class("8"));
    assert!(d.matching.contains(&nut));
}

#[test]
fn typed_words_find_the_part() {
    let hex = find("M8x30 hex");
    assert_eq!(hex[0], Choice::new("hexagon_screw", "M8").long(30.0));
    assert!(hex.iter().all(|c| c.size == "M8" && c.length == Some(30.0)));
    let cap = find("socket m6 20 12.9");
    assert_eq!(
        cap[0],
        Choice::new("socket_head_screw", "M6")
            .long(20.0)
            .class("12.9")
    );
    assert_eq!(find("din 912")[0].family, "socket_head_screw");
    assert_eq!(find("4032 M10")[0], Choice::new("hexagon_nut", "M10"));
    // Too long for this size: no hit instead of a wrong one.
    assert!(find("M8x3000").is_empty());
    assert!(find("").is_empty() && find("teapot").is_empty());
}
