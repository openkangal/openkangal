// SPDX-License-Identifier: AGPL-3.0-or-later
//! A car by hand: work over a course, coasting, a battery.

use kangal_vehicle::{over, Asked, Battery, Drive, Engine, Road, Source};

fn close(a: f64, b: f64, part: f64) {
    assert!((a / b - 1.0).abs() < part, "{a} is not {b}");
}

fn car() -> Road {
    Road::new([1500.0, 50.0], 0.010, 0.0, [0.65, 1.2], 0.0)
}

const COURSE: [[f64; 2]; 7] = [
    [0.0, 0.0],
    [15.0, 15.0],
    [75.0, 15.0],
    [85.0, 5.0],
    [105.0, 5.0],
    [110.0, 0.0],
    [130.0, 0.0],
];

fn electric(resistance: f64) -> Asked {
    Asked {
        road: car(),
        drive: Drive {
            through: 0.90 * 0.95,
            back: 0.60,
            most_power: None,
            most_force: None,
            others: 300.0,
        },
        source: Source::Battery(Battery {
            voltage: 350.0,
            resistance,
        }),
    }
}

#[test]
fn the_road_at_a_steady_speed() {
    let v = 100.0 / 3.6;
    let force = car().force(v, 0.0);
    close(force, 448.025_676, 1e-8);
    close(force * v, 12_445.158, 1e-7);
}

#[test]
fn work_over_a_course_is_exact_however_it_is_cut() {
    let r = over(&COURSE, &electric(0.0)).unwrap();
    close(r.wheels.way, 1225.0, 1e-12);
    close(r.wheels.drive, 422_909.409_375, 1e-12);
    close(r.wheels.brake, 152_890.340_625, 1e-12);
    let road = r.wheels.rolling + r.wheels.air + r.wheels.slope;
    close(road, 270_019.068_75, 1e-12);
    close(r.battery, 441_896.683_783, 1e-11);
    let lost = road + r.in_drive + r.in_brakes + r.others + r.in_battery;
    close(r.battery, lost, 1e-9);

    let mut fine = Vec::new();
    for p in COURSE.windows(2) {
        let cut = |k: i32| {
            let x = f64::from(k) / 1000.0;
            [
                p[0][0] + x * (p[1][0] - p[0][0]),
                p[0][1] + x * (p[1][1] - p[0][1]),
            ]
        };
        fine.extend((0..1000).map(cut));
    }
    fine.push(COURSE[6]);
    let own = over(&fine, &electric(0.0)).unwrap();
    close(own.wheels.drive, r.wheels.drive, 1e-9);
    close(own.wheels.brake, r.wheels.brake, 1e-9);
}

#[test]
fn a_battery_with_a_resistance_pays_for_it() {
    let b = Battery {
        voltage: 350.0,
        resistance: 0.1,
    };
    close(b.current(3e4).unwrap(), 87.922_986, 1e-7);
    close(b.current(-3e4).unwrap(), -83.712_082, 1e-7);
    close(b.most(), 306.25e3, 1e-12);
    assert!(b.current(3.1e5).is_none());
    let (none, some) = (
        over(&COURSE, &electric(0.0)).unwrap(),
        over(&COURSE, &electric(0.1)).unwrap(),
    );
    assert!(some.in_battery > 0.0);
    close(some.battery - some.in_battery, none.battery, 1e-6);
}

#[test]
fn coasting_to_rest_is_the_closed_form() {
    let (v, own) = (100.0 / 3.6, car());
    let c = own.coasted(v).unwrap();
    close(c.time, 196.585_615, 1e-7);
    close(c.way, 2213.200_517, 1e-7);
    assert!(Road { slope: -1e3, ..own }.coasted(v).is_none());
}

#[test]
fn what_cannot_be_met_is_told_with_its_time() {
    let mut asked = electric(0.0);
    asked.drive.most_power = Some(2e4);
    let why = over(&COURSE, &asked).unwrap_err().to_string();
    assert!(why.contains("15 s") && why.contains("lacks"), "{why}");
    asked.drive.most_power = Some(1e6);
    // A limit that is never reached changes nothing.
    let own = over(&COURSE, &asked).unwrap();
    close(own.battery, 441_896.7, 1e-6);
    let jump = [[0.0, 0.0], [0.0, 5.0], [1.0, 5.0]];
    assert!(over(&jump, &asked)
        .unwrap_err()
        .to_string()
        .contains("jump"));
}

#[test]
fn both_sources_take_less_than_the_engine_alone() {
    let engine = Engine {
        idle: 5000.0,
        by_power: 2.2,
        by_square: 1.5e-5,
        rests: false,
    };
    let Source::Battery(battery) = electric(0.1).source else {
        unreachable!()
    };
    let asked = Asked {
        source: Source::Both(battery, engine),
        ..electric(0.1)
    };
    let r = over(&COURSE, &asked).unwrap();
    assert!(r.fuel < r.alone.unwrap());
    assert!(r.charge.abs() < 1.0, "{}", r.charge);
}

/// An engine that rests, standing for 100 s with 10 kW asked of it, and a battery
/// that loses nothing. By hand: the engine runs where it makes a J with the least
/// fuel, at sqrt(5000 / 1.5e-5) = 18 257.4 W, for 54.772 s, and is off for the
/// rest; a J takes 2.2 + 2 sqrt(5000 * 1.5e-5) = 2.747 723 J of fuel.
#[test]
fn an_engine_that_rests_goes_on_and_off_and_leaves_the_battery_as_it_was() {
    let engine = Engine {
        idle: 5000.0,
        by_power: 2.2,
        by_square: 1.5e-5,
        rests: true,
    };
    let both = |resistance: f64, others: f64| {
        let mut asked = electric(resistance);
        let Source::Battery(battery) = asked.source else {
            unreachable!()
        };
        asked.source = Source::Both(battery, engine);
        asked.drive.others = others;
        asked
    };
    let r = over(&[[0.0, 0.0], [100.0, 0.0]], &both(0.0, 1e4)).unwrap();
    close(r.fuel, 2_747_722.6, 1e-6);
    close(r.worth.unwrap(), 2.747_722_6, 1e-6);
    close(r.alone.unwrap(), 2.85e6, 1e-9);
    assert!(r.charge.abs() < 1e-6, "{}", r.charge);

    // The course: a search over a grid of powers of each moment gives 1.224 MJ.
    let r = over(&COURSE, &both(0.1, 300.0)).unwrap();
    close(r.fuel, 1.224e6, 5e-3);
    assert!(r.charge.abs() < 1e-3, "{}", r.charge);
}
