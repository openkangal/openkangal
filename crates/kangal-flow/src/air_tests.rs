// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;

fn near(a: f64, b: f64, off: f64) {
    assert!((a - b).abs() <= off, "{a} is not {b}");
}

/// Pressures of the steam tables at 0 and 20 °C within half a percent: 611.2 and 2338.8 Pa.
#[test]
fn air_holds_so_much_vapour() {
    near(saturated(0.0), 608.89, 0.01);
    near(saturated(20.0), 2337.22, 0.01);
    near(saturated(100.0), 101_819.64, 0.01);
    for (t, humid, vapour, holds, dew) in [
        (22.0, 0.5, 1321.6, 0.00822, 11.121),
        (35.0, 0.6, 3374.2, 0.02143, 26.066),
    ] {
        let own = humid * saturated(t);
        near(own, vapour, 0.1);
        near(moisture(own, 101_325.0), holds, 1e-5);
        near(dew_point(own).unwrap(), dew, 1e-3);
        let share = share_of(own, 101_325.0);
        near(share / (1.0 - share), holds, 1e-5);
        near(relative(share, t, 101_325.0), humid, 1e-12);
    }
    assert_eq!(dew_point(0.0), None);
}

/// Three rooms of the tables of ISO 7730.
#[test]
fn people_feel_warm_or_cold() {
    let room = |t: f64, speed, humid, met, clo| {
        let c = Comfort {
            air: t,
            walls: t,
            speed,
            vapour: 0.0,
            met,
            work: 0.0,
            clo,
        };
        c.with_humidity(humid).felt().unwrap()
    };
    let first = room(25.0, 0.22, 0.5, 1.4, 0.5);
    near(first.vote, 0.1713, 0.01);
    near(first.dissatisfied, 5.61, 0.1);
    near(first.clothes, 29.552, 0.01);
    assert!(first.within);
    let second = room(22.0, 0.10, 0.5, 1.2, 1.0);
    near(second.vote, 0.0970, 0.01);
    near(second.dissatisfied, 5.19, 0.1);
    let third = room(27.0, 0.30, 0.6, 1.2, 0.5);
    near(third.vote, 0.4337, 0.01);
    near(third.dissatisfied, 8.92, 0.1);
    assert!(!room(35.0, 0.1, 0.5, 1.2, 0.5).within);
}

#[test]
fn a_draught_troubles_people() {
    for (t, speed, swings, of) in [
        (22.0, 0.15, 40.0, 16.123),
        (22.0, 0.25, 40.0, 31.323),
        (20.0, 0.30, 20.0, 33.260),
    ] {
        near(draught(t, speed, swings, Draught::Usual).unwrap(), of, 1e-3);
    }
    assert_eq!(draught(22.0, 0.04, 40.0, Draught::Usual), Some(0.0));
    assert_eq!(draught(28.0, 0.2, 40.0, Draught::Usual), None);
    near(speed_felt(0.1, 1.2), 0.16, 1e-12);
}

/// Steam at 100 °C on a wall 10 K colder and 100 mm high, computed apart.
#[test]
fn a_film_runs_down_a_cold_wall() {
    let water = Condensate {
        liquid: 971.8,
        vapour: 0.597,
        viscosity: 3.55e-4,
        conductivity: 0.670,
        heat_capacity: 4200.0,
        latent: 2_257_000.0,
    };
    let own = water.on_wall(0.1, 10.0).unwrap();
    near(own.film, 10_910.90, 1.0);
    near(own.runs, 0.004774, 1e-6);
    near(1e3 * own.thick, 0.08189, 1e-4);
    assert!(own.remark().is_some_and(|r| r.contains("wavy")));
    assert!(water.on_wall(0.1, 0.0).is_none());
}
