// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the settings become and what is said of the result. The computation
//! itself is held against closed forms in kangal-verify.

use super::super::ROOT_OF_METRE;
use super::*;
use crate::analysis::{Filled, FormValues, Weight};
use glam::DVec3;
use kangal_analysis::structure::crack::FrontLine;
use kangal_crack::{Limit, Place, Spot, Strength, Stress};

fn set(of: &[(&str, f64)]) -> Settings {
    let usual = Filled::usual(&CRACK_CASE);
    let all = of.iter().fold(usual, |f, (id, v)| f.with(id, *v).unwrap());
    all.settings
}

fn place() -> Place {
    Place {
        spot: Spot {
            point: DVec3::new(5.0, 6.0, 7.0),
            inwards: DVec3::NEG_Z,
        },
        opens: DVec3::X,
        along: DVec3::Y,
        thickness: 8.0,
        width: 50.0,
        stress: Stress::even(100.0),
    }
}

fn point(way: f64, k: [f64; 3], spread: f64) -> FrontPoint {
    FrontPoint {
        place: DVec3::new(5.0, 6.0 + way, 6.0),
        out: DVec3::NEG_Z,
        along: way,
        way,
        k,
        j: 0.1,
        spread,
    }
}

/// A front with these K, in MPa·√m, under a toughness of 60 MPa·√m.
fn values(s: &Settings, ks: &[[f64; 3]], spread: f64, ends: End) -> FormValues {
    let of = |(i, k): (usize, &[f64; 3])| point(i as f64, k.map(|k| k * ROOT_OF_METRE), spread);
    let points: Vec<FrontPoint> = ks.iter().enumerate().map(of).collect();
    let largest = points.iter().map(|p| p.as_one(0.3)).fold(0.0, f64::max);
    let contour = flat(s).at(&place(), Turned::default()).unwrap();
    let step = |repeats: f64, moved: f64, factor: f64| Grown {
        repeats,
        contour: contour.clone(),
        moved,
        largest: factor * largest,
        points: points.clone(),
    };
    let mut steps = vec![step(0.0, 0.0, 1.0)];
    if s.is_on("repeats") {
        steps.push(step(5e4, 0.3, 1.2));
    }
    let front = FrontLine {
        points: points.clone(),
        closed: false,
    };
    let found = Found {
        s,
        limit: Limit {
            toughness: 60.0 * ROOT_OF_METRE,
            strength: Some(Strength {
                yields: 355.0,
                tensile: 470.0,
                young: 210_000.0,
            }),
        },
        place: &place(),
        poisson: 0.3,
        front: &[front],
        area: 6.0,
        history: &GrownHistory { steps, end: ends },
        rising: None,
        slowly: None,
        stretched: None,
    };
    found.values()
}

fn says(v: &FormValues, weight: Weight, part: &str) -> bool {
    let mut said = v.said.iter();
    said.any(|s| s.weight == weight && s.text.contains(part))
}

#[test]
fn numbers_tables_and_charts_are_those_of_the_form() {
    let s = set(&[("repeats", 1.0), ("wanted", 1e5)]);
    let ks = [[20.0, 0.0, 0.0], [30.0, 0.0, 0.0], [20.0, 0.0, 0.0]];
    let v = values(&s, &ks, 0.01, End::Breaks);
    assert!(v.fits(&CRACK_CASE));
    assert!((v.numbers["largest_k"][0] - 30.0).abs() < 1e-9);
    assert!((v.numbers["k1"][0] - 30.0).abs() < 1e-9);
    assert!((v.numbers["safety"][0] - 2.0).abs() < 1e-9);
    assert_eq!(v.numbers["life"], [5e4]);
    assert_eq!((v.tables["front"].len(), v.tables["growth"].len()), (3, 2));
    assert_eq!(v.charts["front"].len(), 3);
    assert!(says(&v, Weight::Good, "holds with this crack"));
    assert!(says(&v, Weight::Critical, "less than the 1.000e5 wanted"));
    // The strength is judged only against a stress that was given.
    assert!(!v.numbers.contains_key("strength_used"));
    let given = values(&set(&[("reference", 200.0)]), &ks, 0.01, End::Lasts);
    assert!(given.numbers["strength_used"][0] > 0.5);
    assert!(given.numbers["safety"][0] < 2.0);
}

#[test]
fn what_makes_it_less_certain_is_said() {
    let s = set(&[]);
    let v = values(&s, &[[20.0, 15.0, 0.0], [-5.0, 0.0, 0.0]], 0.2, End::Lasts);
    assert!(says(&v, Weight::Warning, "do not agree"));
    assert!(says(&v, Weight::Warning, "turn by"));
    assert!(says(&v, Weight::Warning, "pressed together"));
    // One that may turn is followed there.
    let s = set(&[("repeats", 1.0)]);
    let v = values(&s, &[[20.0, 15.0, 0.0]; 2], 0.0, End::Turns);
    assert!(says(&v, Weight::Warning, "does not stay in its plane"));
    let s = set(&[("repeats", 1.0), ("turning", 1.0)]);
    let v = values(&s, &[[20.0, 15.0, 9.0]; 2], 0.0, End::Lasts);
    assert!(says(&v, Weight::Note, "turns by") && says(&v, Weight::Warning, "a guess"));
    let v = values(&s, &[[70.0, 0.0, 0.0]; 2], 0.0, End::Lasts);
    assert!(says(&v, Weight::Critical, "does not hold"));
    assert!(!says(&v, Weight::Warning, ""));
}

/// Under loads that come and go the metal is elastic, whatever was chosen
/// before.
#[test]
fn the_metal_is_asked_for_only_under_one_load() {
    assert_eq!(metal(&set(&[("metal", 1.0)])), "yields");
    assert_eq!(metal(&set(&[("metal", 1.0), ("repeats", 1.0)])), "elastic");
    assert_eq!(steps(&set(&[("metal", 2.0), ("tear_steps", 5.0)])), 6);
}

#[test]
fn each_shape_takes_its_own_sizes() {
    let shape = |n: f64| flat(&set(&[("shape", n), ("depth", 3.0), ("length", 4.0)]));
    let half_length = 4.0;
    assert_eq!(
        shape(0.0),
        Flat::Round {
            depth: 3.0,
            half_length
        }
    );
    assert!(matches!(shape(1.0), Flat::Inside { below, .. } if below == 5.0));
    assert_eq!(shape(2.0), Flat::Through { half_length });
    assert_eq!(shape(3.0), Flat::Side { depth: 3.0 });
    // The elements go by the smallest measure, here the wall.
    let long = Flat::Through { half_length: 20.0 };
    assert_eq!(long.smallest(&place()), 8.0);
}
