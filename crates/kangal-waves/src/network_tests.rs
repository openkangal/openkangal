// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tables of networks against answers worked out in two ways outside this
//! program.

use super::*;
use crate::touchstone::Table;
use crate::vector::J;

fn near(found: c64, re: f64, im: f64) {
    let off = (found - c64::new(re, im)).norm();
    assert!(off < 1e-5, "{found} for {re} {im}");
}

fn turned(size: f64, degrees: f64) -> c64 {
    c64::from_polar(size, degrees.to_radians())
}

fn two(all: [c64; 4]) -> Matrix {
    Matrix::of(2, |i, j| all[2 * i + j])
}

#[test]
fn a_reference_changes_without_impedances() {
    let c = c64::new;
    let z = two([c(60.0, 10.0), c(20.0, 0.0), c(20.0, 0.0), c(40.0, -5.0)]);
    let s = from_impedances(&z, &[50.0; 2]).unwrap();
    near(s.at(0, 0), 0.060772, 0.086778);
    near(s.at(1, 0), 0.209143, -0.007665);
    near(s.at(1, 1), -0.154120, -0.062414);
    let other = referred(&s, &[50.0; 2], &[75.0, 30.0]).unwrap();
    assert!(other.off(&from_impedances(&z, &[75.0, 30.0]).unwrap()) < 1e-12);
    near(other.at(0, 0), -0.153611, 0.085587);
    // A through has no impedances and yet another reference.
    let through = line(50.0, 0.0, 50.0);
    let same = referred(&through, &[50.0; 2], &[75.0; 2]).unwrap();
    assert!(same.off(&through) < 1e-14);
    assert!(referred(&s, &[50.0; 2], &[0.0; 2]).is_none());
}

fn table(s: impl Fn(f64) -> Matrix, at: &[f64]) -> Table {
    Table {
        resistance: 50.0,
        points: at.iter().map(|f| (*f, s(*f))).collect(),
    }
}

#[test]
fn fixtures_are_put_on_and_taken_out() {
    let at = [1e9, 1.5e9, 2e9];
    let fixture = table(|f| line(60.0, 0.7e-9 * f, 50.0), &at);
    let own = table(|f| line(75.0, 1.1e-9 * f, 50.0), &at);
    let whole = chained(&chained(&fixture, &own).unwrap(), &fixture).unwrap();
    near(whole.points[0].1.at(0, 0), 0.185648, -0.235429);
    near(whole.points[0].1.at(1, 0), -0.749110, -0.590714);
    let back = taken_out(&fixture, &whole, &fixture).unwrap();
    near(back.table.points[0].1.at(0, 0), 0.315071, 0.148025);
    for (a, b) in back.table.points.iter().zip(&own.points) {
        assert!(a.1.off(&b.1) < 1e-12);
    }
    assert!((1.0..2.0).contains(&back.worst), "{}", back.worst);
}

/// Between its points a delay is read as one.
#[test]
fn tables_meet_on_common_frequencies() {
    let long = |f: f64| line(50.0, 9e-9 * f, 50.0);
    let fine: Vec<f64> = (0..=20).map(|i| 1e9 + 1e8 * f64::from(i)).collect();
    let coarse = [0.5e9, 1.23e9, 1.77e9, 2.61e9, 3.5e9];
    let [a, b] = on_common(&table(long, &fine), &table(long, &coarse)).unwrap();
    let at: Vec<f64> = a.points.iter().map(|p| p.0).collect();
    assert_eq!(at, coarse[1..4]);
    for ((f, a), (_, b)) in a.points.iter().zip(&b.points) {
        assert!(a.off(&long(*f)) < 1e-12 && b.off(&long(*f)) < 1e-12);
    }
    assert!(on_common(&table(long, &[1e9]), &table(long, &[2e9])).is_none());
}

/// Closing a port and joining two is the same as a chain.
#[test]
fn ports_are_closed_and_joined() {
    let (a, b) = (line(75.0, 1.1, 50.0), line(30.0, 0.4, 50.0));
    let row = in_a_row(&a, &b).unwrap();
    let both = looped(&beside(&a, &b), 1, 2).unwrap();
    assert!(both.off(&row) < 1e-14);
    // A line of 75 ohm with an open end: -j 75 cot(1.1).
    let open = closed(&a, 1, ONE).unwrap();
    let z = -J * 75.0 / 1.1f64.tan();
    assert!((open.at(0, 0) - (z - 50.0) / (z + 50.0)).norm() < 1e-12);
    assert!(closed(&open, 0, ONE).is_none() && looped(&a, 0, 1).is_none());
}

#[test]
fn samples_are_held_to_what_goes_in() {
    let s = two([ONE * 0.6, ONE * 0.9, ONE * 0.9, ONE * -0.55]);
    assert!(largest_out(&s) > 1.0);
    let mended = held(&s, 1.0);
    assert!((largest_out(&mended) - 1.0).abs() < 1e-12);
    let quiet = two([ONE * 0.1, J * 0.5, J * 0.5, ONE * 0.2]);
    assert!(held(&quiet, 1.0).off(&quiet) < 1e-14);
    // What loses nothing sends out all.
    assert!((largest_out(&line(75.0, 1.1, 50.0)) - 1.0).abs() < 1e-12);
}

#[test]
fn a_transistor_that_can_swing_by_itself() {
    let s = two([
        turned(0.9, -60.0),
        turned(0.02, 60.0),
        turned(3.1, 120.0),
        turned(0.8, -30.0),
    ]);
    let t = Transistor::of(&s).unwrap();
    assert!((t.k() - 0.582613).abs() < 1e-5 && (t.mu() - 0.848523).abs() < 1e-5);
    let c = t.at_load().unwrap();
    assert!((c.middle.norm() - 1.375035).abs() < 1e-5);
    assert!((c.middle.arg().to_degrees() - 50.158).abs() < 1e-2);
    assert!((c.radius - 0.526512).abs() < 1e-5);
    for turn in [0.0, 1.0, 2.5] {
        let end = c.middle + c64::from_polar(c.radius, turn);
        let seen = s.at(0, 0) + s.at(0, 1) * s.at(1, 0) * end / (ONE - s.at(1, 1) * end);
        assert!((seen.norm() - 1.0).abs() < 1e-12);
    }
    assert_eq!(t.best(), None);
}

#[test]
fn a_steady_transistor_has_a_best_match() {
    let polar = c64::from_polar;
    let s = two([
        polar(0.6, -2.6),
        polar(0.05, 0.4),
        polar(2.5, 1.3),
        polar(0.5, -1.0),
    ]);
    let t = Transistor::of(&s).unwrap();
    assert!((t.k() - 1.816188).abs() < 1e-5);
    let m = t.best().unwrap();
    assert!((m.source - turned(0.684126, 155.095)).norm() < 1e-4);
    assert!((m.load - turned(0.609018, 67.090)).norm() < 1e-4);
    assert!((10.0 * m.gain.log10() - 11.76228).abs() < 1e-4);
}

#[test]
fn a_load_is_matched_by_two_parts() {
    use crate::filters::Element;
    let all = in_two_parts(c64::new(200.0, -100.0), 50.0, 1e9);
    assert_eq!(all.len(), 2, "{all:?}");
    let sizes = |t: &TwoParts| match (t.first.element, t.second.element) {
        (Element::Coil(l), Element::Capacitor(c)) => (1e9 * l, 1e12 * c, true),
        (Element::Capacitor(c), Element::Coil(l)) => (1e9 * l, 1e12 * c, false),
        other => panic!("{other:?}"),
    };
    let (l, c, first) = sizes(&all[0]);
    assert!(first && (l - 15.9155).abs() < 1e-3 && (c - 0.954930).abs() < 1e-5);
    let (l, c, first) = sizes(&all[1]);
    assert!(!first && (l - 15.9155).abs() < 1e-3 && (c - 1.591549).abs() < 1e-5);
    assert!(in_two_parts(J * 10.0, 50.0, 1e9).is_empty());
    // 50 ohm with 2 pF across over 2 GHz.
    assert!((best_over_band(1e-10, 2e9) - 0.082085).abs() < 1e-6);
}

/// 1 ns of 75 ohm between 50 ohm, up to 20 GHz.
#[test]
fn a_change_is_found_along_a_line() {
    let at: Vec<f64> = (0..=2000).map(|i| 1e7 * f64::from(i)).collect();
    let t = table(|f| line(75.0, std::f64::consts::TAU * f * 1e-9, 50.0), &at);
    let seen = along(&t, 0).unwrap();
    let z = |time: f64| {
        let near = seen.points.iter().find(|p| p[0] >= time - 1e-15);
        near.unwrap()[1]
    };
    assert!((z(1e-9) - 75.0).abs() < 0.01, "{}", z(1e-9));
    // What is left of the step behind the piece.
    assert!((z(3e-9) - 50.0 * 1.008 / 0.992).abs() < 0.02, "{}", z(3e-9));
    assert!((seen.melts - 5e-11).abs() < 1e-15);
}
