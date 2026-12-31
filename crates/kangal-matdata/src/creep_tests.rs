// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the creep rupture data of a material.

use crate::curve::CurveAt;
use crate::*;

pub(crate) fn master() -> MasterCurve {
    MasterCurve {
        constant: 20.0,
        unit: Unit::MPa,
        points: vec![[100.0, 28_000.0], [500.0, 23_000.0]],
        temperatures: [900.0, 1100.0],
        scatter: 0.0,
        quality: Quality::Typical,
        source: "A report".into(),
        note: String::new(),
    }
}

fn tests() -> RuptureTests {
    RuptureTests {
        unit: Unit::Ksi,
        curves: vec![
            CurveAt::at(1000.0, &[[10.0, 60.0], [1000.0, 40.0]]),
            CurveAt::at(1100.0, &[[120.0, 25.0]]),
        ],
        constant: None,
        scatter: 0.0,
        quality: Quality::Measured,
        source: "Our tests".into(),
        note: String::new(),
    }
}

fn with(creep: CreepRupture) -> Material {
    Material {
        creep_rupture: creep,
        ..Material::new("Hot", Family::Metal)
    }
}

fn why(m: &Material, t: f64) -> DataError {
    m.try_at(Property::CreepRupture, t).unwrap_err().error
}

#[test]
fn colder_than_the_tests_is_allowed_hotter_is_not() {
    let m = with(CreepRupture {
        master: Some(master()),
        tests: None,
    });
    assert_eq!(m.first_error(), None);
    assert_eq!(m.try_at(Property::CreepRupture, 300.0), Ok(()));
    let hot = DataError::HotterThanTests {
        at: 1200.0,
        max: 1100.0,
    };
    assert_eq!(why(&m, 1200.0), hot);
    let needs = Needs::of(StudyKind::Creep);
    let room = TemperatureRange::between(300.0, 1100.0).unwrap();
    let r = m.check_for(&needs, room);
    assert!(r.is_ready(), "{r:?}");
    assert_eq!(r.notes, [Note::Without(Property::CreepRate)]);
}

#[test]
fn tests_alone_are_enough_and_one_a_temperature() {
    let m = with(CreepRupture {
        tests: Some(tests()),
        master: None,
    });
    assert_eq!(m.first_error(), None);
    let all = m.creep_rupture.tests.as_ref().unwrap().all();
    assert_eq!(all.len(), 3);
    assert_eq!((all[2][0], all[2][2]), (1100.0, 120.0));
    assert!((all[2][1] - 25.0 * 6.894_757).abs() < 1e-4, "{all:?}");
    let mut without = tests();
    without.curves = vec![CurveAt::any(&[[10.0, 60.0]])];
    assert_eq!(without.check(), Err(DataError::TestTemperature));
}

#[test]
fn a_master_curve_that_makes_no_sense_is_refused() {
    let check = |change: fn(&mut MasterCurve)| {
        let mut m = master();
        change(&mut m);
        m.check().unwrap_err()
    };
    assert_eq!(check(|m| m.constant = 0.0), DataError::NotPositive(0.0));
    assert_eq!(check(|m| m.points[1][1] = 29e3), DataError::LifeRises);
    assert_eq!(check(|m| m.scatter = -1.0), DataError::Negative(-1.0));
    let turned = check(|m| m.temperatures.reverse());
    assert_eq!(turned, DataError::TemperaturesNotRising);
    let unit = check(|m| m.unit = Unit::Percent);
    assert!(matches!(unit, DataError::WrongUnit { .. }));
}
