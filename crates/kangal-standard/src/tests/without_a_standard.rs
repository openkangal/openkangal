// SPDX-License-Identifier: AGPL-3.0-or-later
//! Stand-offs, sleeves, rivets, rivet nuts, inserts and grommets: volumes
//! against formulas of their own, the size that belongs to a hole, the values
//! a user gives.

use super::volumes::{compare, corners, cylinder, frustum, hexagon, shank};
use crate::catalogue::{all, complete, data, family, resized, shape, size_for};
use crate::family::Choice;
use crate::part::{Data, Reach};
use crate::search::find;
use crate::thread::metric;

fn of(d: &Data, symbol: &str) -> f64 {
    d.dimension(symbol).unwrap()
}

/// Bore and mouth of a thread inside, and the height of the sink between.
fn inside(size: &str) -> [f64; 3] {
    let t = metric(size).unwrap();
    let (bore, mouth) = (t.minor_internal(), 1.04 * t.diameter);
    [bore, mouth, 0.5 * (mouth - bore)]
}

fn through(size: &str, h: f64) -> f64 {
    let [bore, mouth, sink] = inside(size);
    cylinder(bore, h - 2.0 * sink) + 2.0 * frustum(bore, mouth, sink)
}

/// `depth` of thread, a turn more of hole and the tip of the drill.
fn blind(size: &str, depth: f64) -> f64 {
    let [bore, mouth, sink] = inside(size);
    let straight = depth + metric(size).unwrap().pitch - sink;
    frustum(bore, mouth, sink) + cylinder(bore, straight) + frustum(bore, 0.0, tip(size))
}

fn tip(size: &str) -> f64 {
    0.5 * inside(size)[0] / 59f64.to_radians().tan()
}

#[test]
fn stand_offs() {
    compare("stand_off", |d, c| {
        let (s, l, b) = (of(d, "s"), of(d, "l"), of(d, "b"));
        let deepest = if c.size == "M2" {
            6.0
        } else if c.size == "M6" {
            12.0
        } else {
            10.0
        };
        let drilled = deepest + metric(&c.size).unwrap().pitch + tip(&c.size);
        let holes = if 2.0 * drilled + 1.0 > l {
            through(&c.size, l)
        } else {
            2.0 * blind(&c.size, b)
        };
        hexagon(s, l) - 2.0 * corners(s) - holes
    });
    compare("stand_off_stud", |d, c| {
        let (s, l) = (of(d, "s"), of(d, "l"));
        hexagon(s, l) - 2.0 * corners(s) + shank(of(d, "d"), &c.size, of(d, "b1"))
            - blind(&c.size, of(d, "b"))
    });
}

#[test]
fn sleeves_and_grommets() {
    compare("spacer_sleeve", |d, _| {
        cylinder(of(d, "d2"), of(d, "l")) - cylinder(of(d, "d1"), of(d, "l"))
    });
    compare("rubber_grommet", |d, _| {
        let [hole, t, bore, outer, h] = ["dh", "t", "d1", "D", "H"].map(|s| of(d, s));
        let flange = 0.5 * (h - t);
        let edge = 0.3 * flange.min(0.5 * (outer - hole));
        let ring = cylinder(outer, flange - edge) + frustum(outer, outer - 2.0 * edge, edge);
        2.0 * ring + cylinder(hole, t) - cylinder(bore, h)
    });
}

#[test]
fn rivets_rivet_nuts_and_inserts() {
    compare("blind_rivet", |d, _| {
        let [body, l, dk, k, dm] = ["d", "l", "dk", "k", "dm"].map(|s| of(d, s));
        let (low, up) = (0.3 * k, 0.7 * k);
        let (a, b) = (0.5 * dk, 0.5 * dm);
        let dome = std::f64::consts::PI * up / 6.0 * (3.0 * (a * a + b * b) + up * up);
        cylinder(body, l) + cylinder(dk, low) + dome - cylinder(dm, l + k)
    });
    compare("rivet_nut", |d, c| {
        let [hole, dk, k, l, b] = ["dh", "dk", "k", "l", "b"].map(|s| of(d, s));
        let wide = d.thread.as_ref().unwrap().clearance.unwrap()[0];
        cylinder(dk, k) + cylinder(hole - 0.1, l)
            - cylinder(wide, k + l - b)
            - cylinder(inside(&c.size)[0], b)
    });
    compare("heat_set_insert", |d, c| {
        let [hole, outer, l] = ["dh", "D", "l"].map(|s| of(d, s));
        cylinder(outer, 0.7 * l) + cylinder(hole - 0.1, 0.3 * l) - through(&c.size, l)
    });
}

#[test]
fn a_hole_proposes_the_size() {
    let size = |id: &str, diameter| size_for(family(id).unwrap(), "", diameter);
    assert_eq!(size("stand_off", 3.4), Some("M3"));
    assert_eq!(size("spacer_sleeve", 4.5), Some("M4"));
    assert_eq!(size("blind_rivet", 3.3), Some("3.2"));
    assert_eq!(size("blind_rivet", 5.0), Some("4.8"));
    assert_eq!(size("rivet_nut", 7.0), Some("M5"));
    // The hole of the insert, not that of its screw.
    assert_eq!(size("heat_set_insert", 4.0), Some("M3"));
    assert_eq!(size("heat_set_insert", 3.4), None);
    assert_eq!(size("rubber_grommet", 12.0), Some("12"));
}

#[test]
fn typed_words_find_them() {
    let first = |text: &str| find(text).first().map(|c| c.family.clone());
    for (text, id) in [
        ("stand-off", "stand_off"),
        ("standoff m3", "stand_off"),
        ("stand-off stud M4x20", "stand_off_stud"),
        ("spacer sleeve", "spacer_sleeve"),
        ("pop rivet", "blind_rivet"),
        ("rivnut m5", "rivet_nut"),
        ("heat-set M3x5", "heat_set_insert"),
        ("grommet", "rubber_grommet"),
    ] {
        assert_eq!(first(text).as_deref(), Some(id), "{text}");
    }
}

/// A rounded edge of radius r on a radius R, by the theorem of Pappus.
#[test]
fn round_cells() {
    compare("round_cell", |d, _| {
        let (radius, l, r) = (0.5 * of(d, "d"), of(d, "l"), 0.8);
        let pi = std::f64::consts::PI;
        let square = 2.0 * pi * r * r * (radius - 0.5 * r);
        let quarter = 2.0 * pi * 0.25 * pi * r * r * (radius - r + 4.0 * r / (3.0 * pi));
        cylinder(2.0 * radius, l) - 2.0 * (square - quarter)
    });
    let d = data(&Choice::new("round_cell", "18650")).unwrap();
    assert!(d.designation.contains("18650"));
}

/// The hole each is given by Make the holes fit.
#[test]
fn the_holes_to_make() {
    let hole = |id: &str, size: &str| {
        let d = data(&Choice::new(id, size)).unwrap();
        d.hole_to_make()
    };
    assert_eq!(hole("hexagon_screw", "M3"), Some(3.4));
    assert_eq!(hole("stand_off_stud", "M3"), Some(3.4));
    assert_eq!(hole("spacer_sleeve", "M3"), Some(3.4));
    assert_eq!(hole("heat_set_insert", "M3"), Some(4.0));
    assert_eq!(hole("rivet_nut", "M6"), Some(9.0));
    assert_eq!(hole("blind_rivet", "4"), Some(4.1));
    assert_eq!(hole("parallel_pin", "6"), Some(6.0));
    assert_eq!(hole("deep_groove_bearing", "6204"), None);
}

/// What a user gave stays with another size, the usual values follow it.
#[test]
fn free_values_follow_the_size() {
    let c = Choice::new("heat_set_insert", "M3")
        .with("hole", 4.0)
        .with("outer", 5.0);
    let to = resized(&c, "M4");
    assert_eq!((to.values["hole"], to.values["outer"]), (5.3, 5.0));
    // The kept diameter is too small now, and that is said.
    let why = shape(&to).unwrap_err().to_string();
    assert!(why.contains("wider than its hole"), "{why}");
    let d = data(&Choice::new("heat_set_insert", "M3").with("hole", 4.2)).unwrap();
    assert_eq!(d.hole_to_make(), Some(4.2));
}

#[test]
fn values_that_make_no_part_are_refused() {
    for (id, size, key, value) in [
        ("stand_off", "M3", "across", 3.0),
        ("stand_off_stud", "M3", "stud", 0.2),
        ("spacer_sleeve", "M3", "outer", 3.2),
        ("rivet_nut", "M5", "hole", 5.5),
        ("rivet_nut", "M5", "head", 6.0),
        ("heat_set_insert", "M3", "hole", 3.0),
        ("rubber_grommet", "10", "bore", 10.0),
        ("rubber_grommet", "10", "panel", 7.0),
    ] {
        let c = Choice::new(id, size).with(key, value);
        assert!(data(&c).is_err() && shape(&c).is_err(), "{c:?}");
    }
}

/// The free values are among the dimensions, and where there is no standard
/// they can be changed.
#[test]
fn parts_without_a_standard_have_free_values() {
    for f in all().iter().filter(|f| f.about().standard.is_empty()) {
        for size in f.sizes() {
            let inputs = f.inputs(size);
            assert!(!inputs.is_empty(), "{} {size}", f.about().id);
            let d = data(&Choice::new(f.about().id, size)).unwrap();
            for i in &inputs {
                let shown = d.dimensions.iter().any(|x| x.value == i.usual);
                assert!(shown, "{} {size} {}", f.about().id, i.key);
            }
        }
    }
}

/// From thin to thick without a gap a rivet of every size holds the sheets.
#[test]
fn the_grips_of_rivets_follow_each_other() {
    let f = family("blind_rivet").unwrap();
    for size in f.sizes() {
        let c = Choice::new("blind_rivet", size);
        let mut end = None;
        for l in f.lengths(&c).unwrap().usual {
            let reach = data(&c.clone().long(l)).unwrap().reach;
            let Reach::Grip([least, most]) = reach else {
                panic!("{size} x {l}");
            };
            assert!(least < most && most < l, "{size} x {l}");
            assert!(end.is_none_or(|e| e == least), "{size} x {l}");
            end = Some(most);
        }
    }
}

/// Longer than the standard goes, as sold; the length taken first stays.
#[test]
fn screws_are_had_in_the_lengths_sold() {
    let first = |id: &str, size: &str| complete(&Choice::new(id, size)).unwrap().1.length;
    for (id, size, longest, usual) in [
        ("socket_head_screw", "M3", 50.0, 12.0),
        ("socket_head_screw", "M8", 150.0, 45.0),
        ("hexagon_screw", "M8", 200.0, 45.0),
        ("countersunk_screw", "M3", 40.0, 16.0),
        ("button_head_screw", "M3", 30.0, 10.0),
    ] {
        let f = family(id).unwrap();
        let c = Choice::new(id, size);
        let l = f.lengths(&c).unwrap();
        assert_eq!(l.usual.last(), Some(&longest), "{id} {size}");
        assert_eq!(first(id, size), Some(usual), "{id} {size}");
        assert!(data(&c.long(longest)).is_ok());
    }
}
