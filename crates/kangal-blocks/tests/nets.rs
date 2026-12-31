// SPDX-License-Identifier: AGPL-3.0-or-later
//! A car that coasts, wires, fuses, solar cells, store capacitors and bits,
//! with answers that are known.

use kangal_blocks::joints::{Friction, Ground, Meter, Road, Stored};
use kangal_blocks::signals::{
    pull_of_gap, Counter, Course, Digits, Fuse, IronMemory, Latch, PullMagnet, Pulses, SolarCell,
    StoreCapacitor, Wire,
};
use kangal_blocks::{run, Diagram, Domain::Sliding, Feed, Ran, Times};
use Feed::{From, Value};

fn go(d: Diagram, watched: &[(usize, usize)], stop: f64) -> Ran {
    let times = Times {
        start: 0.0,
        stop,
        longest: None,
        rel: 1e-9,
    };
    run(d, watched, times, &mut |_| true).unwrap().0
}

fn last(r: &Ran, line: usize) -> f64 {
    *r.lines[line].last().unwrap()
}

fn close(a: f64, b: f64, within: f64) {
    assert!((a - b).abs() <= within, "{a} is not {b}");
}

/// The value at `t` once all was settled there.
fn at(r: &Ran, line: usize, t: f64) -> f64 {
    let k = r.times.iter().rposition(|u| *u <= t + 1e-9).unwrap();
    r.lines[line][k]
}

/// 1500 kg and 50 kg of turning parts from 100 km/h: 196.585615 s and
/// 2213.200517 m, by the closed form.
#[test]
fn a_car_coasts_to_rest() {
    let mut d = Diagram::default();
    let car = d.add("car", Stored::new(Sliding, 1550.0, 100.0 / 3.6), &[]);
    let ground = d.add("ground", Ground([Sliding]), &[]);
    let rolling = Friction {
        of: [Sliding; 2],
        holds: 1.0,
    };
    let rolling = d.add("rolling", rolling, &[Value(1500.0 * 9.806_65 * 0.010)]);
    let air = Road::new(1500.0, 0.65, 1.2).unwrap();
    let air = d.add("air", air, &[Value(0.0), Value(0.0)]);
    let meter = Meter {
        of: [Sliding],
        plus: 0.0,
        start: 0.0,
    };
    let meter = d.add("meter", meter, &[]);
    d.join((car, 0), (rolling, 0));
    d.join((rolling, 1), (ground, 0));
    d.join((car, 0), (air, 0));
    d.join((car, 0), (meter, 0));
    let r = go(d, &[(meter, 1)], 250.0);
    close(last(&r, 0), 2213.200_517, 0.2);
    let rests: Vec<f64> = (r.moments.iter())
        .filter(|m| m.what == "sticks")
        .map(|m| m.t)
        .collect();
    close(*rests.last().unwrap(), 196.585_615, 0.02);
}

fn wire() -> Wire {
    let own = Wire {
        section: 1.5e-6,
        across: 3e-3,
        length: 1.0,
        resistivity: 1.72e-8,
        grows: 0.003_93,
        reference: 20.0,
        heat: 3.45e6,
        film: 30.0,
        room: 20.0,
    };
    own.check().unwrap()
}

#[test]
fn a_wire_warms_as_its_equation_says() {
    let mut d = Diagram::default();
    let own = d.add("wire", wire(), &[Value(20.0)]);
    let r = go(d, &[(own, 0)], 60.0);
    close(last(&r, 0), 36.521_7, 1e-3);
    let mut d = Diagram::default();
    let own = d.add("wire", wire(), &[Value(20.0)]);
    close(last(&go(d, &[(own, 0)], 1000.0), 0), 37.326_6, 1e-3);
    close(wire().runs_away(), 79.210_2, 1e-3);
}

/// Half of its time at 20 A and half of that at 60 A: it blows then.
#[test]
fn parts_of_the_time_of_a_fuse_add_up() {
    let curve = vec![[15.0, 600.0], [20.0, 10.0], [60.0, 0.1]];
    let fuse = Fuse::new(curve, 60.0).unwrap();
    assert_eq!((fuse.bears(20.0), fuse.bears(14.0)), (Some(10.0), None));
    let mut d = Diagram::default();
    let current = Course::new(vec![[0.0, 20.0], [5.0, 20.0], [5.0, 60.0], [9.0, 60.0]]).unwrap();
    let current = d.add("current", current, &[]);
    let own = d.add("fuse", fuse, &[From(current, 0)]);
    let r = go(d, &[(own, 0)], 6.0);
    assert_eq!(last(&r, 0), 0.0);
    let blows = r.moments.iter().find(|m| m.what == "blows").unwrap();
    close(blows.t, 5.05, 1e-4);
}

#[test]
fn a_solar_cell_follows_sun_and_warmth() {
    let own = SolarCell {
        light: 8.0,
        by_warmth: 0.004,
        dark: 1e-9,
        in_row: 0.005,
        beside: 20.0,
        ideal: 1.2,
        cells: 1.0,
    };
    let own = own.check().unwrap();
    let cases = [
        (1000.0, 25.0, [7.998, 0.702_897, 4.336_665]),
        (1000.0, 65.0, [8.157_96, 0.589_834, 3.473_925]),
        (200.0, 25.0, [1.599_92, 0.653_286, 0.838_263]),
    ];
    for (sun, warm, [short, open, best]) in cases {
        close(own.current(0.0, sun, warm), short, 2e-6);
        close(own.current(open, sun, warm), 0.0, 1e-4);
        let power = |k: i32| {
            let v = f64::from(k) * 1e-4;
            v * own.current(v, sun, warm)
        };
        let most = (0..7500).map(power).fold(0.0, f64::max);
        close(most, best, 2e-6);
    }
    assert_eq!(own.current(0.5, 0.0, 25.0), 0.0);
}

#[test]
fn a_store_capacitor_gives_its_power_as_long_as_known() {
    let own = StoreCapacitor {
        size: 100.0,
        resistance: 0.005,
        start: 2.7,
    };
    let mut d = Diagram::default();
    let own = d.add("store", own.check().unwrap(), &[Value(200.0)]);
    let r = go(d, &[(own, 0)], 0.560_847);
    close(last(&r, 0), 1.35, 1e-4);
}

#[test]
fn bits_are_counted_and_kept() {
    let mut d = Diagram::default();
    let beat = Pulses::new(0.0, 1.0, 1.0, 0.5).unwrap();
    let beat = d.add("beat", beat, &[]);
    let count = d.add("count", Counter::new(2.0).unwrap(), &[From(beat, 0)]);
    let four = d.add("latch", Latch, &[From(count, 0), Value(0.0)]);
    let digits = Digits::new(8.0, 5.0, 0.5).unwrap();
    let digits = d.add("digits", digits, &[Value(3.3)]);
    let r = go(d, &[(count, 0), (four, 0), (digits, 0), (digits, 1)], 4.2);
    for (t, n) in [(0.0, 1.0), (1.0, 2.0), (2.0, 3.0), (3.0, 0.0), (4.0, 1.0)] {
        assert_eq!(at(&r, 0, t + 0.1), n, "at {t} s");
        // It came on at 0 s and stays.
        assert_eq!(at(&r, 1, t + 0.1), 1.0);
    }
    assert_eq!(last(&r, 2), 168.0);
    close(last(&r, 3), 3.294_118, 1e-6);
}

/// It lets go when the pull is that of its spring, `-L / R ln(1 - i R / U)`
/// after the voltage, and lands after 4.37339 ms with 0.85 m/s.
#[test]
fn a_pull_magnet_lands_as_known() {
    let own = PullMagnet {
        pull: pull_of_gap(1000.0, 1e-4, 1e-3, 5e-5),
        resistance: 60.0,
        mass: 0.01,
        load: -2.0,
        stiffness: 2000.0,
        damping: 0.0,
        ends: [0.0, 0.9e-3],
        back: 0.0,
        rests: 1e-3,
    };
    let mut d = Diagram::default();
    let own = d.add("magnet", own.check().unwrap(), &[Value(24.0)]);
    let r = go(d, &[(own, 0), (own, 2)], 0.05);
    let when = |what: &str| r.moments.iter().find(|m| m.what == what).unwrap().t;
    close(when("leaves its end"), 1.062_543_756e-3, 1e-9);
    let lands = when("rests at its end");
    close(lands, 4.373_39e-3, 4.4e-6);
    // Linkage and way do not jump, so the current does not either.
    close(at(&r, 1, lands), 0.0751, 5e-4);
    close(last(&r, 0), 0.9e-3, 1e-12);
    // It fills on with the gap as it is then, `L = 0.50265 H`, and is not quite full after
    // 50 ms: `0.4 - (0.4 - 0.0751) exp(-(50 - 4.37339) ms R / L)`.
    close(last(&r, 1), 0.398_599, 1e-5);
}

/// One cell from fresh, field to 100 A/m and round: the top is that of the
/// curve at 29 A/m, and a loop heats with four times 71 A/m times that.
#[test]
fn iron_that_remembers_heats_by_its_loop() {
    let iron = IronMemory::new(38.0, 1.54, vec![[71.0, 1.0]]).unwrap();
    let mut d = Diagram::default();
    let rows = [
        [0.0, 0.0],
        [1.0, 100.0],
        [3.0, -100.0],
        [5.0, 100.0],
        [6.0, 0.0],
    ];
    let field = d.add("field", Course::new(rows.to_vec()).unwrap(), &[]);
    let own = d.add("iron", iron, &[From(field, 0)]);
    let r = go(d, &[(own, 0), (own, 2)], 6.0);
    close(at(&r, 0, 1.0), 0.639_088_86, 1e-6);
    close(at(&r, 0, 5.0), 0.639_088_86, 1e-6);
    close(at(&r, 1, 5.0) - at(&r, 1, 1.0), 181.501_24, 1e-3);
    // The field is gone, and it is still magnetic.
    close(last(&r, 0), 0.639_088_86, 1e-6);
}
