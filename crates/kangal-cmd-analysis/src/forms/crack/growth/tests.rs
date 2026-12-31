// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the settings become and what is said of the result.

use super::*;
use crate::analysis::{Filled, FormValues, Weight};
use kangal_crack::growth::{Block, Growing, Law, Slowing};
use kangal_crack::Spot;
use loads::Repeat;

const LIMIT: Limit = Limit {
    toughness: 2000.0,
    strength: None,
};

fn settings(set: &[(&str, f64)]) -> Settings {
    let usual = Filled::usual(&CRACK_GROWTH);
    let all = set.iter().fold(usual, |f, (id, v)| f.with(id, *v).unwrap());
    all.settings
}

fn place() -> Place {
    Place {
        spot: Spot {
            point: glam::DVec3::ZERO,
            inwards: -glam::DVec3::Z,
        },
        opens: glam::DVec3::X,
        along: glam::DVec3::Y,
        thickness: 8.0,
        width: 50.0,
        stress: Stress::Course(vec![[0.0, 90.0], [8.0, 10.0]]),
    }
}

#[test]
fn the_wall_is_measured_unless_it_is_typed() {
    let wall = |set: &[(&str, f64)]| case(&settings(set), Some(&place()), LIMIT).unwrap().wall;
    assert_eq!((wall(&[]).thickness, wall(&[]).width), (8.0, 50.0));
    let own = wall(&[("measured", 0.0), ("thickness", 12.0)]);
    assert_eq!((own.thickness, own.width), (12.0, 100.0));
    // From the side the crack runs along what was measured inwards.
    let side = case(&settings(&[("shape", 6.0)]), Some(&place()), LIMIT).unwrap();
    assert_eq!((side.wall.thickness, side.wall.width), (50.0, 8.0));
    assert_eq!(side.stress, Stress::even(90.0));
    // The formulas at a hole know its stress themselves.
    assert!(case(&settings(&[("shape", 3.0)]), Some(&place()), LIMIT).is_err());
}

fn found(set: &[(&str, f64)], limit: Limit) -> FormValues {
    let s = settings(set);
    let case = case(&s, None, limit).unwrap();
    let growing = Growing {
        blocks: vec![Block {
            most: 1.0,
            ratio: 0.0,
            cycles: 1.0,
        }],
        ..Growing::steady(Law::paris(1.65e-11, 3.0), 0.0)
    };
    let found = Found {
        case: &case,
        place: None,
        answer: case.answer().unwrap(),
        history: Some(grow(&case, &growing).unwrap()),
        repeat: None,
        wanted: s.get("wanted"),
        start: None,
    };
    found.values()
}

#[test]
fn numbers_tables_and_charts_are_those_of_the_form() {
    let strength = Some(kangal_crack::Strength {
        yields: 355.0,
        tensile: 470.0,
        young: 210_000.0,
    });
    let v = found(&[("wanted", 1000.0)], Limit { strength, ..LIMIT });
    assert!(v.fits(&CRACK_GROWTH));
    assert!(v.tables["growth"].len() <= 24 && v.tables["front"].len() == 19);
    assert_eq!(v.charts["diagram"].len(), 3);
    assert!(v.numbers["life"][0] > v.numbers["through"][0]);
    assert_eq!(v.said[0].weight, Weight::Good);
    // A straight crack has no front to draw, one without strength no diagram.
    let straight = found(&[("shape", 5.0)], LIMIT);
    assert!(!straight.tables.contains_key("front") && !straight.charts.contains_key("diagram"));
}

#[test]
fn too_few_cycles_and_too_much_load_are_critical() {
    let weights = |set: &[(&str, f64)]| -> Vec<Weight> {
        found(set, LIMIT).said.iter().map(|s| s.weight).collect()
    };
    let short = weights(&[("wanted", 1e12)]);
    assert_eq!(short[0], Weight::Good);
    assert!(short.contains(&Weight::Critical));
    assert_eq!(weights(&[("pull", 5000.0)])[0], Weight::Critical);
}

/// Unlike loads are told as repeats, with the largest of them and with what
/// slows them.
#[test]
fn unlike_loads_say_what_counts() {
    let case = case(&settings(&[]), None, LIMIT).unwrap();
    let of = |most, cycles| Block {
        most,
        ratio: 0.0,
        cycles,
    };
    let repeat = Repeat {
        growing: Growing {
            blocks: vec![of(1.5, 1.0), of(0.5, 99.0)],
            slowing: Some(Slowing {
                exponent: 1.3,
                yields: 355.0,
            }),
            ..Growing::steady(Law::paris(1.65e-11, 3.0), 0.0)
        },
        mixed: Some([100.0, 0.0]),
    };
    let found = Found {
        case: &case,
        place: None,
        answer: case.answer().unwrap(),
        history: Some(grow(&case, &repeat.growing).unwrap()),
        repeat: Some(&repeat),
        wanted: 0.0,
        start: None,
    };
    let v = found.values();
    let says = |what: &str| v.said.iter().any(|s| s.text.contains(what));
    assert!(says("repeats of 100 cycles") && says("1.500 times"));
    assert!(v
        .said
        .iter()
        .any(|s| s.weight == Weight::Warning && s.text.contains("slow down")));
}

/// A start is asked for with a strength, at a place of the part, and stands
/// beside what is said of the crack.
#[test]
fn a_start_is_told_when_it_is_asked_for() {
    let mut at = place();
    at.stress = Stress::even(100.0);
    let of = |smooth: f64| start(&settings(&[("smooth", smooth)]), Some(&at), LIMIT);
    assert_eq!(of(0.0).unwrap(), None);
    // 2000 MPa·√mm and 1000 MPa: 1.273 mm, and twice that in a wall of 8.
    let own = of(1000.0).unwrap().unwrap();
    assert!((own.length - 1.27324).abs() < 1e-4 && (own.by_stress - 10.0).abs() < 1e-9);
    assert!(of(600.0).is_err());
    assert_eq!(
        start(&settings(&[("smooth", 1000.0)]), None, LIMIT).unwrap(),
        None
    );
    let case = case(&settings(&[]), Some(&at), LIMIT).unwrap();
    let found = Found {
        case: &case,
        place: Some(&at),
        answer: case.answer().unwrap(),
        history: None,
        repeat: None,
        wanted: 0.0,
        start: Some(own),
    };
    let v = found.values();
    assert!(v.fits(&CRACK_GROWTH));
    assert!(v.numbers["starts_at"][0] >= 10.0 - 1e-9);
    assert!(v.said.iter().any(|s| s.text.contains("Without a crack")));
}
