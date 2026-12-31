// SPDX-License-Identifier: AGPL-3.0-or-later
//! What critical speeds are held against.

use super::*;

fn at(speed: f64, damping: f64) -> CriticalValue {
    CriticalValue {
        speed,
        sense: 1.0,
        damping,
        order: 1.0,
    }
}

fn wished() -> Speeds {
    Speeds {
        running: 10_000.0,
        running_to: 12_000.0,
        apart: 0.2,
        harmless: 3.0,
        ..Speeds::USUAL
    }
}

#[test]
fn a_critical_speed_is_judged_by_its_distance_and_its_peak() {
    let v = RotorValues::default();
    let judged = |c: CriticalValue| v.judged(&c, &wished());
    assert_eq!(judged(at(7_900.0, 0.0)), Some(Judged::Far));
    assert_eq!(judged(at(8_100.0, 0.0)), Some(Judged::Near));
    assert_eq!(judged(at(11_000.0, 0.01)), Some(Judged::Near));
    assert_eq!(judged(at(14_300.0, 0.01)), Some(Judged::Near));
    assert_eq!(judged(at(14_500.0, 0.01)), Some(Judged::Far));
    // 1 / (2 * 0.2): two and a half times.
    assert_eq!(judged(at(11_000.0, 0.2)), Some(Judged::Flat));
    let against = CriticalValue {
        sense: -1.0,
        ..at(11_000.0, 0.0)
    };
    assert_eq!(judged(against), Some(Judged::Idle));
    assert_eq!(v.judged(&at(1.0, 0.0), &Speeds::USUAL), None);
}

#[test]
fn the_nearest_one_is_measured_from_the_range() {
    let v = RotorValues {
        criticals: vec![at(5_000.0, 0.0), at(15_000.0, 0.0)],
        ..RotorValues::default()
    };
    assert_eq!(v.nearest([10_000.0, 12_000.0]), Some((15_000.0, 0.25)));
    assert_eq!(v.nearest([10_000.0, 10_000.0]), Some((5_000.0, 0.5)));
    assert_eq!(v.nearest([4_000.0, 6_000.0]), Some((5_000.0, 0.0)));
    assert_eq!(v.nearest([0.0, 0.0]), None);
}

/// One motion goes with the root of the stiffness: `speed = 100 sqrt(k)`,
/// through 8000 at 6400 and through 14400 at 20736.
#[test]
fn bearings_are_clear_of_what_the_range_shuts() {
    let line = |by: f64| -> Vec<[f64; 2]> {
        let stiffness = (0..=8).map(|i| 10f64.powf(1.0 + 0.5 * f64::from(i)));
        stiffness.map(|k| [k, by * k.sqrt()]).collect()
    };
    let v = |map| RotorValues {
        map,
        ..RotorValues::default()
    };
    let clear = v(vec![line(100.0)]).clear(&wished()).unwrap();
    assert_eq!(clear.len(), 2);
    let near = |got: f64, want: f64| assert!((got / want - 1.0).abs() < 1e-9, "{got} {want}");
    near(clear[0][0], 10.0);
    near(clear[0][1], 6400.0);
    near(clear[1][0], 20_736.0);
    near(clear[1][1], 1e5);
    // A second motion shuts more; one far above shuts nothing.
    let two = v(vec![line(50.0), line(100.0)]).clear(&wished()).unwrap();
    near(two[0][1], 6400.0);
    // Between them the first is above and the second still below.
    assert_eq!(two.len(), 3);
    near(two[1][0], 20_736.0);
    near(two[1][1], 4.0 * 6400.0);
    near(two[2][0], 4.0 * 20_736.0);
    let far = v(vec![line(1e6)]).clear(&wished()).unwrap();
    assert_eq!(far.len(), 1);
    assert_eq!(v(vec![line(1.0)]).clear(&Speeds::USUAL), None);
    assert_eq!(v(Vec::new()).clear(&wished()), None);
}
