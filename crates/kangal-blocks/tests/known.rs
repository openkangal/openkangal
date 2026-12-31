// SPDX-License-Identifier: AGPL-3.0-or-later
//! Diagrams with answers that are known.

use kangal_blocks::joints::{
    BrushMotor, Damper, Friction, Ground, HardStop, InductionMotor, Meter, Push, Ratio, SoftStop,
    Speed, Spring, Stored,
};
use kangal_blocks::signals::{
    Bent, Compare, Controller, Course, Delay, Hold, Integral, Logic, Pulses, Relay,
    SampledController, Sensor, Step, Switch, Through, Transfer, Weighted,
};
use kangal_blocks::{run, BlockError, Diagram, Domain, Feed, Ran, Standing, Times};
use std::f64::consts::PI;
use Domain::{Sliding, Turning, Warm};
use Feed::{From, Value};

fn go(d: Diagram, watched: &[(usize, usize)], stop: f64, rel: f64) -> (Ran, Standing) {
    let times = Times {
        start: 0.0,
        stop,
        longest: None,
        rel,
    };
    run(d, watched, times, &mut |_| true).unwrap()
}

fn refused(d: Diagram) -> String {
    let times = Times {
        start: 0.0,
        stop: 1.0,
        longest: None,
        rel: 1e-6,
    };
    match run(d, &[], times, &mut |_| true) {
        Err(e) => e.to_string(),
        Ok(_) => panic!("it is refused"),
    }
}

fn last(r: &Ran, line: usize) -> f64 {
    *r.lines[line].last().unwrap()
}

fn close(a: f64, b: f64, within: f64) {
    assert!((a - b).abs() <= within, "{a} is not {b}");
}

/// When `what` happened.
fn when(r: &Ran, what: &str) -> Vec<f64> {
    let all = r.moments.iter().filter(|m| m.what == what);
    all.map(|m| m.t).collect()
}

/// `x'' + 0.4 x' + x = 1` from rest.
fn swing() -> Diagram {
    let mut d = Diagram::default();
    let one = d.add(
        "one",
        Weighted {
            weights: vec![],
            plus: 1.0,
        },
        &[],
    );
    d.add(
        "G",
        Transfer::new(&[1.0], &[1.0, 0.4, 1.0]).unwrap(),
        &[From(one, 0)],
    );
    d
}

#[test]
fn a_step_of_the_second_order_swings_over_by_the_known_share() {
    let mut off = Vec::new();
    for rel in [1e-4, 1e-6, 1e-8] {
        let (r, _) = go(swing(), &[(1, 0)], 5.0, rel);
        let exact = 1.005_544_45;
        off.push((last(&r, 0) - exact).abs());
        assert!(off.last().unwrap() < &(200.0 * rel).max(1e-8), "{off:?}");
    }
    let (r, _) = go(swing(), &[(1, 0)], PI / 0.96f64.sqrt(), 1e-8);
    close(last(&r, 0), 1.0 + (-0.2 * PI / 0.96f64.sqrt()).exp(), 1e-6);
}

/// The same as a mass at a spring: 1 kg, 1 N/m, 0.4 N s/m, 1 N.
#[test]
fn a_mass_at_a_spring_is_the_same_as_its_equation() {
    let mut d = Diagram::default();
    let mass = d.add("mass", Stored::new(Sliding, 1.0, 0.0), &[]);
    let wall = d.add("wall", Ground([Sliding]), &[]);
    let force = d.add("force", Push([Sliding]), &[Value(1.0)]);
    let spring = Spring {
        of: [Sliding; 2],
        stiffness: 1.0,
        stretched: 0.0,
    };
    let spring = d.add("spring", spring, &[]);
    let damper = Damper {
        of: [Sliding; 2],
        size: 0.4,
    };
    let damper = d.add("damper", damper, &[]);
    for own in [spring, damper] {
        d.join((mass, 0), (own, 0));
        d.join((own, 1), (wall, 0));
    }
    d.join((force, 0), (mass, 0));
    let (r, _) = go(d, &[(spring, 1)], 5.0, 1e-8);
    close(last(&r, 0), 1.005_544_45, 1e-6);
}

/// `x' = -1000 (x - s)`, `0 = x + s - 2 cos t` by a loop without a store.
#[test]
fn a_loop_without_a_store_is_solved_at_each_moment() {
    let mut d = Diagram::default();
    // y = 1 - y / 2.
    d.add(
        "y",
        Weighted {
            weights: vec![-0.5],
            plus: 1.0,
        },
        &[From(0, 0)],
    );
    let (r, _) = go(d, &[(0, 0)], 1.0, 1e-6);
    close(last(&r, 0), 2.0 / 3.0, 1e-12);

    let mut d = Diagram::default();
    let cos = kangal_blocks::signals::Sine {
        mean: 0.0,
        size: 2.0,
        hz: 0.5 / PI,
        phase: 0.5 * PI,
    };
    let cos = d.add("cos", cos, &[]);
    let x = d.add("x", Integral::endless(1.0), &[From(3, 0)]);
    let s = d.add("s", Weighted::of(&[1.0, -1.0]), &[From(cos, 0), From(x, 0)]);
    d.add(
        "x'",
        Weighted::of(&[-1000.0, 1000.0]),
        &[From(x, 0), From(s, 0)],
    );
    let (r, _) = go(d, &[(x, 0)], 3.0, 1e-8);
    close(last(&r, 0), -0.989_921_69, 1e-6);
}

/// `10 T' = 40 u - T`, on below 19, off above 21.
#[test]
fn a_relay_with_a_band_switches_at_the_known_times() {
    let mut d = Diagram::default();
    let relay = Relay::new(19.0, 21.0, [40.0, 0.0], false).unwrap();
    let relay = d.add("relay", relay, &[From(1, 0)]);
    d.add("room", Transfer::lag(10.0).unwrap(), &[From(relay, 0)]);
    let (r, _) = go(d, &[(1, 0)], 11.0, 1e-8);
    let times: Vec<f64> = r.moments.iter().map(|m| m.t).collect();
    let exact = [7.444_405, 8.445_239, 9.446_074, 10.446_909];
    assert_eq!(times.len(), 4, "{times:?}");
    for (t, e) in times.iter().zip(exact) {
        close(*t, e, 1.5e-6);
    }
}

fn ball() -> Diagram {
    let mut d = Diagram::default();
    let mass = d.add("ball", Stored::new(Sliding, 2.0, 0.0), &[]);
    let weight = d.add("weight", Push([Sliding]), &[Value(-2.0 * 9.81)]);
    let floor = HardStop::new(Sliding, [0.0, 10.0], 0.7, 0.1, 1.0).unwrap();
    let floor = d.add("floor", floor, &[]);
    let meter = Meter {
        of: [Sliding],
        plus: 0.0,
        start: 1.0,
    };
    let meter = d.add("meter", meter, &[]);
    for own in [weight, floor, meter] {
        d.join((mass, 0), (own, 0));
    }
    d
}

#[test]
fn a_ball_bounces_and_comes_to_rest() {
    let exact = [
        (0.5, 0.138_780, 2.625_060),
        (1.0, 0.225_060, -2.279_940),
        (2.0, 0.042_434, -0.546_359),
        (3.0, 0.0, 0.0),
    ];
    for (t, h, v) in exact {
        let (r, _) = go(ball(), &[(2, 0), (3, 0), (2, 1)], t, 1e-8);
        close(last(&r, 0), h, 3e-6);
        close(last(&r, 1), v, 3e-6);
        if t == 3.0 {
            let hits = when(&r, "hits its end");
            for (t, e) in hits.iter().zip([0.451_524, 1.083_657, 1.526_150]) {
                close(*t, e, 1e-6);
            }
            assert_eq!(when(&r, "rests at its end").len(), 1);
            // The floor carries it.
            close(last(&r, 2), 2.0 * 9.81, 1e-9);
        }
    }
}

/// Two wheels, 1 and 3 kg m2, at 40 and 0 rad/s, pressed with 5 N m.
#[test]
fn a_clutch_locks_at_the_known_moment_and_opens_again() {
    let mut d = Diagram::default();
    let one = d.add("one", Stored::new(Turning, 1.0, 40.0), &[]);
    let two = d.add("two", Stored::new(Turning, 3.0, 0.0), &[]);
    let load = d.add("load", Push([Turning]), &[From(4, 0)]);
    let friction = Friction {
        of: [Turning; 2],
        holds: 1.2,
    };
    let clutch = d.add("clutch", friction, &[Value(5.0)]);
    // From 10 s on more than it holds: it carries 3/4 of what turns one.
    let step = Step {
        at: 10.0,
        before: 0.0,
        after: 8.1,
    };
    d.add("step", step, &[]);
    let meter = |of| Meter {
        of: [of],
        plus: 0.0,
        start: 0.0,
    };
    let m = d.add("speed", meter(Turning), &[]);
    let n = d.add("other speed", meter(Turning), &[]);
    d.join((one, 0), (clutch, 0));
    d.join((clutch, 1), (two, 0));
    d.join((load, 0), (one, 0));
    d.join((m, 0), (one, 0));
    d.join((n, 0), (two, 0));
    let (r, _) = go(d, &[(m, 0), (n, 0), (clutch, 0)], 12.0, 1e-8);
    let locks = 40.0 / (5.0 * (1.0 + 1.0 / 3.0));
    close(when(&r, "sticks")[0], locks, 1e-7);
    let at = r.times.iter().position(|t| *t > 9.0).unwrap();
    close(r.lines[0][at], 10.0, 1e-6);
    close(r.lines[1][at], 10.0, 1e-6);
    close(r.lines[2][at], 0.0, 1e-6);
    let slides = when(&r, "slides");
    close(*slides.last().unwrap(), 10.0, 1e-9);
    // 5 N m on the second wheel for two seconds, the rest on the first.
    close(last(&r, 1), 10.0 + 2.0 * 5.0 / 3.0, 1e-6);
    close(last(&r, 0), 10.0 + 2.0 * 3.1, 1e-6);
}

/// 1 kg on a belt of 0.1 m/s at a spring of 10 N/m, holds 3 N, slides 2 N.
#[test]
fn a_thing_on_a_belt_sticks_and_slides_in_turn() {
    let mut d = Diagram::default();
    let mass = d.add("thing", Stored::new(Sliding, 1.0, 0.1), &[]);
    // So heavy that nothing slows it.
    let belt = d.add("belt", Stored::new(Sliding, 1e12, 0.1), &[]);
    let wall = d.add("wall", Ground([Sliding]), &[]);
    let spring = Spring {
        of: [Sliding; 2],
        stiffness: 10.0,
        stretched: 0.1,
    };
    let spring = d.add("spring", spring, &[]);
    let friction = Friction {
        of: [Sliding; 2],
        holds: 1.5,
    };
    let friction = d.add("friction", friction, &[Value(2.0)]);
    d.join((mass, 0), (spring, 0));
    d.join((spring, 1), (wall, 0));
    d.join((mass, 0), (friction, 0));
    d.join((friction, 1), (belt, 0));
    let (r, _) = go(d, &[(spring, 1)], 12.0, 1e-9);
    // It begins stuck at 0.1 m and has 0.2 m to go.
    let slides = when(&r, "slides");
    let sticks = when(&r, "sticks");
    close(slides[0], 2.0, 1e-6);
    let sticks: Vec<f64> = sticks.into_iter().filter(|t| *t > 2.0).collect();
    close(sticks[0] - slides[0], 1.187_166, 1e-5);
    close(slides[1] - slides[0], 3.187_166, 1e-5);
    let most = r.lines[0].iter().copied().fold(0.0, f64::max);
    let least = r.lines[0].iter().copied().fold(1.0, f64::min);
    // It goes on a little when it breaks away, and so at the other end.
    close(most, 0.2 + 0.011f64.sqrt(), 1e-3);
    close(least, 0.2 - 0.011f64.sqrt(), 1e-3);
}

#[test]
fn a_controller_that_follows_its_limit_does_not_run_over() {
    let of = |follow: bool, beat: Option<f64>| {
        let mut own = Controller::new(5.0, 2.0, 0.0, [0.0, 1.5]).unwrap();
        if !follow {
            own.follow = f64::INFINITY;
        }
        let mut d = Diagram::default();
        let inputs = [Value(1.0), From(1, 0)];
        match beat {
            Some(beat) => {
                let own = SampledController::new(own, beat).unwrap();
                d.add("controller", own, &inputs)
            }
            None => d.add("controller", own, &inputs),
        };
        d.add("plant", Transfer::lag(10.0).unwrap(), &[From(0, 0)]);
        let (r, _) = go(d, &[(1, 0)], 60.0, 1e-7);
        r.lines[0].iter().copied().fold(0.0, f64::max)
    };
    close(of(false, None), 1.3753, 0.005);
    close(of(true, None), 1.0494, 0.005);
    close(of(true, Some(0.01)), 1.0494, 0.005);
    close(of(false, Some(0.01)), 1.3753, 0.005);
}

/// The loop `over / under` held together by a minus.
fn cut(over: &[f64], under: &[f64], late: Option<f64>) -> Standing {
    let mut d = Diagram::default();
    let sum = d.add("sum", Weighted::of(&[1.0, -1.0]), &[Value(0.0), From(2, 0)]);
    let plant = d.add(
        "plant",
        Transfer::new(over, under).unwrap(),
        &[From(sum, 0)],
    );
    let from = if late.is_some() { 3 } else { plant };
    d.add("cut", Through { mark: true }, &[From(from, 0)]);
    if let Some(by) = late {
        d.add("late", Delay::new(by, 0.0).unwrap(), &[From(plant, 0)]);
    }
    go(d, &[], 10.0, 1e-6).1
}

#[test]
fn the_margins_of_a_loop_are_the_known_ones() {
    // 2 / (s (s + 1) (s + 2)).
    let mut own = cut(&[2.0], &[1.0, 3.0, 2.0, 0.0], None);
    assert_eq!(own.marks(), [2]);
    let bode = own.bode(2, 10.0).unwrap();
    let (gain, at) = bode.margins.gain.unwrap();
    close(gain, 3.0, 1e-5);
    close(at, 2f64.sqrt(), 1e-5);
    let (phase, at) = bode.margins.phase.unwrap();
    close(phase, 32.6131, 1e-3);
    close(at, 0.749_368, 1e-5);
    assert!(bode.phase[0] > -95.0 && bode.phase.last().unwrap() < &-250.0);

    // 4 / (s + 1)^3, whose gain at rest is 4.
    let bode = cut(&[4.0], &[1.0, 3.0, 3.0, 1.0], None).bode(2, 10.0);
    let m = bode.unwrap().margins;
    close(m.gain.unwrap().0, 2.0, 1e-5);
    close(m.phase.unwrap().0, 27.141_63, 1e-3);

    // A delay takes off w T: 1 / s reaches 1 at 1 rad/s with 90 degrees.
    let m = cut(&[1.0], &[1.0, 0.0], Some(0.5)).bode(2, 10.0);
    let m = m.unwrap().margins;
    close(m.phase.unwrap().0, 90.0 - 0.5f64.to_degrees(), 1e-3);
    close(m.gain.unwrap().0, PI, 1e-4);
}

#[test]
fn a_brush_motor_settles_at_the_known_speed() {
    let mut d = Diagram::default();
    let motor = BrushMotor::new(1.0, 1e-3, 0.05, 1e-4).unwrap();
    let motor = d.add("motor", motor, &[Value(24.0)]);
    let load = d.add("load", Push([Turning]), &[Value(-0.1)]);
    let meter = Meter {
        of: [Turning],
        plus: 0.0,
        start: 0.0,
    };
    let meter = d.add("speed", meter, &[]);
    d.join((motor, 0), (load, 0));
    d.join((motor, 0), (meter, 0));
    let (r, _) = go(d, &[(motor, 0), (meter, 0)], 2.0, 1e-7);
    close(last(&r, 0), 2.0, 1e-5);
    close(last(&r, 1), 440.0, 1e-3);
}

fn induction() -> InductionMotor {
    let turns = 120.0 * PI;
    let leaks = [0.34 / turns, 0.33 / turns];
    InductionMotor::new(3, [0.06, 0.055], leaks, 10.6 / turns, 0.5).unwrap()
}

#[test]
fn an_induction_motor_has_its_known_torque_and_start() {
    let supply = [Value(230.0), Value(60.0)];
    let full = 40.0 * PI;
    let mut d = Diagram::default();
    let motor = d.add("motor", induction(), &supply);
    let speed = Speed {
        of: [Turning],
        plus: 0.0,
    };
    let speed = d.add("speed", speed, &[Value(0.97 * full)]);
    d.join((motor, 0), (speed, 0));
    let (r, _) = go(d, &[(motor, 0), (motor, 1)], 3.0, 1e-7);
    close(last(&r, 0), 95.0482, 1e-3);
    close(last(&r, 1), 180.8557, 2e-3);

    let mut d = Diagram::default();
    let motor = d.add("motor", induction(), &supply);
    let meter = Meter {
        of: [Turning],
        plus: 0.0,
        start: 0.0,
    };
    let meter = d.add("speed", meter, &[]);
    d.join((motor, 0), (meter, 0));
    let (r, _) = go(d, &[(motor, 0), (motor, 1), (meter, 0)], 1.2, 1e-7);
    let most = |line: usize| r.lines[line].iter().copied().fold(0.0, f64::max);
    close(most(0), 449.31, 0.005 * 449.31);
    close(most(1), 289.67, 0.005 * 289.67);
    let at = r.lines[2].iter().position(|v| *v >= 0.95 * full).unwrap();
    close(r.times[at], 0.796, 0.005);
}

#[test]
fn heat_goes_from_one_store_to_the_other() {
    let mut d = Diagram::default();
    let a = d.add("a", Stored::new(Warm, 1.0, 100.0), &[]);
    let b = d.add("b", Stored::new(Warm, 2.0, 0.0), &[]);
    let wall = Damper {
        of: [Warm; 2],
        size: 1.0,
    };
    let wall = d.add("wall", wall, &[]);
    d.join((a, 0), (wall, 0));
    d.join((wall, 1), (b, 0));
    let meter = |plus| Meter {
        of: [Warm],
        plus,
        start: 0.0,
    };
    let m = d.add("at a", meter(0.0), &[]);
    let n = d.add("at b", meter(0.0), &[]);
    d.join((m, 0), (a, 0));
    d.join((n, 0), (b, 0));
    let (r, _) = go(d, &[(m, 0), (n, 0)], 2.0, 1e-8);
    close(last(&r, 0), 36.652_471, 1e-5);
    close(last(&r, 1), 31.673_764, 1e-5);
}

/// 10 N m on a wheel of 1 kg m2 behind a gear of 1 : 4, with 2 kg m2 beyond:
/// w' = 10 / (1 + 2 / 16), and a rod on a wheel of 0.5 m.
#[test]
fn gears_and_racks_carry_inertia_over() {
    let mut d = Diagram::default();
    let small = d.add("small", Stored::new(Turning, 1.0, 0.0), &[]);
    let large = d.add("large", Stored::new(Turning, 2.0, 0.0), &[]);
    let gear = d.add("gear", Ratio::gear(-4.0), &[]);
    let push = d.add("push", Push([Turning]), &[Value(10.0)]);
    let meter = Meter {
        of: [Turning],
        plus: 0.0,
        start: 0.0,
    };
    let meter = d.add("speed", meter, &[]);
    d.join((small, 0), (gear, 0));
    d.join((gear, 1), (large, 0));
    d.join((push, 0), (small, 0));
    d.join((meter, 0), (large, 0));
    let (r, _) = go(d, &[(meter, 0)], 3.0, 1e-8);
    close(last(&r, 0), -3.0 * 10.0 / 1.125 / 4.0, 1e-8);

    let mut d = Diagram::default();
    let wheel = d.add("wheel", Stored::new(Turning, 1.0, 0.0), &[]);
    let car = d.add("car", Stored::new(Sliding, 4.0, 0.0), &[]);
    let rack = d.add("rack", Ratio::rack(0.5).unwrap(), &[]);
    let push = d.add("push", Push([Sliding]), &[Value(6.0)]);
    let meter = Meter {
        of: [Sliding],
        plus: 0.0,
        start: 0.0,
    };
    let meter = d.add("way", meter, &[]);
    d.join((wheel, 0), (rack, 0));
    d.join((rack, 1), (car, 0));
    d.join((push, 0), (car, 0));
    d.join((meter, 0), (car, 0));
    // The wheel counts as 1 / 0.5^2 = 4 kg.
    let (r, _) = go(d, &[(meter, 1)], 2.0, 1e-8);
    close(last(&r, 0), 0.5 * 6.0 / 8.0 * 4.0, 1e-7);
}

/// A thing of 1 kg at 2 m/s runs into a soft end of 100 N/m without a damper
/// and comes back as fast after half a swing.
#[test]
fn a_soft_end_gives_back_what_it_took() {
    let mut d = Diagram::default();
    let mass = d.add("thing", Stored::new(Sliding, 1.0, 2.0), &[]);
    let wall = d.add("wall", Ground([Sliding]), &[]);
    let stop = SoftStop {
        of: [Sliding; 2],
        ends: [-9.0, 1.0],
        stiffness: 100.0,
        damping: 0.0,
        start: 0.0,
    };
    let stop = d.add("stop", stop, &[]);
    d.join((mass, 0), (stop, 0));
    d.join((stop, 1), (wall, 0));
    let (r, _) = go(d, &[(stop, 0)], 1.0 + PI / 10.0, 1e-9);
    close(when(&r, "hits its end")[0], 0.5, 1e-8);
    close(when(&r, "leaves its end")[0], 0.5 + PI / 10.0, 1e-6);
    close(last(&r, 0), 0.0, 1e-6);
    let most = r.lines[0].iter().copied().fold(0.0, f64::max);
    assert!((1.19..=1.200_001).contains(&most), "{most}");
}

#[test]
fn sources_and_pieces_break_off_where_they_should() {
    let mut d = Diagram::default();
    let rows = vec![[1.0, 0.0], [2.0, 4.0], [2.0, 1.0]];
    let course = d.add("course", Course::new(rows).unwrap(), &[]);
    let sum = d.add("sum", Integral::endless(0.0), &[From(course, 0)]);
    let limit = d.add("limit", Bent::limit(0.0, 1.0).unwrap(), &[From(course, 0)]);
    let part = d.add("part", Integral::endless(0.0), &[From(limit, 0)]);
    let pulses = Pulses::new(0.0, 1.0, 0.5, 0.2).unwrap();
    let pulses = d.add("pulses", pulses, &[]);
    let up = d.add("up", Integral::endless(0.0), &[From(pulses, 0)]);
    let late = d.add("late", Delay::new(0.7, -1.0).unwrap(), &[From(pulses, 0)]);
    let later = d.add("later", Integral::endless(0.0), &[From(late, 0)]);
    let stops = d.add(
        "stops",
        Integral::new(0.0, [0.0, 0.3]).unwrap(),
        &[From(pulses, 0)],
    );
    let watched = [sum, part, up, later, stops].map(|p| (p, 0));
    let (r, _) = go(d, &watched, 3.0, 1e-8);
    close(last(&r, 0), 3.0, 1e-9);
    close(last(&r, 1), 0.25 * 0.5 + 0.75 + 1.0, 1e-9);
    close(last(&r, 2), 0.6, 1e-9);
    // -1 for 0.7 s, then five whole periods less 0.2 s of nothing.
    close(last(&r, 3), -0.7 + 0.5, 1e-8);
    close(last(&r, 4), 0.3, 1e-9);
}

#[test]
fn yes_and_no_follow_their_inputs() {
    // A ramp t; yes above 1 and not above 2.
    let mut d = Diagram::default();
    let ramp = d.add("t", Integral::endless(0.0), &[Value(1.0)]);
    let a = d.add("above 1", Compare, &[From(ramp, 0), Value(1.0)]);
    let b = d.add("above 2", Compare, &[From(ramp, 0), Value(2.0)]);
    let not = d.add("not", Logic::Not, &[From(b, 0)]);
    let and = d.add("and", Logic::And, &[From(a, 0), From(not, 0)]);
    let which = d.add(
        "which",
        Switch { at: 0.5 },
        &[Value(5.0), Value(1.0), From(and, 0)],
    );
    let sum = d.add("sum", Integral::endless(0.0), &[From(which, 0)]);
    let held = d.add("held", Hold::new(0.4).unwrap(), &[From(ramp, 0)]);
    let (r, _) = go(d, &[(sum, 0), (held, 0)], 3.0, 1e-8);
    close(last(&r, 0), 5.0 + 2.0, 1e-8);
    close(last(&r, 1), 2.8, 1e-9);
}

#[test]
fn a_sensor_is_late_and_off_and_goes_in_steps() {
    let own = Sensor {
        lag: 0.5,
        offset: 0.2,
        drift: 0.1,
        step: 0.05,
        every: 0.25,
        ..Sensor::default()
    };
    let mut d = Diagram::default();
    let step = Step {
        at: 0.0,
        before: 0.0,
        after: 1.0,
    };
    let ramp = d.add("t", Integral::endless(0.0), &[Value(1.0)]);
    d.add("unused", step, &[]);
    let sensor = d.add("sensor", own.check().unwrap(), &[From(ramp, 0)]);
    let (r, _) = go(d, &[(sensor, 0)], 2.1, 1e-8);
    // At the beat at 2 s: t - 0.5 (1 - e^(-4)), 0.2 and 0.2, in steps.
    let exact: f64 = 2.0 - 0.5 * (1.0 - (-4.0f64).exp()) + 0.4;
    close(last(&r, 0), 0.05 * (exact / 0.05).round(), 1e-9);
}

#[test]
fn what_cannot_be_computed_is_named() {
    let mut d = Diagram::default();
    let a = d.add("one", Stored::new(Turning, 1.0, 1.0), &[]);
    let b = d.add("two", Stored::new(Turning, 1.0, 0.0), &[]);
    d.join((a, 0), (b, 0));
    assert!(refused(d).contains("another speed"));

    let mut d = Diagram::default();
    let a = d.add("one", Stored::new(Turning, 1.0, 1.0), &[]);
    let b = d.add("two", Stored::new(Sliding, 1.0, 0.0), &[]);
    d.join((a, 0), (b, 0));
    assert!(refused(d).contains("cannot be joined"));

    // A push with nothing that gives way.
    let mut d = Diagram::default();
    d.add("push", Push([Turning]), &[Value(1.0)]);
    let why = refused(d);
    assert!(
        why.contains("the joint of push") && why.contains("nothing decides"),
        "{why}"
    );

    // y = 1 - y through a relay without room to settle.
    let mut d = Diagram::default();
    d.add(
        "relay",
        Relay::new(0.4, 0.6, [1.0, 0.0], false).unwrap(),
        &[From(0, 0)],
    );
    let why = refused(d);
    assert!(why.contains("relay") && why.contains("band"), "{why}");

    let mut d = Diagram::default();
    let a = d.add("gear", Ratio::gear(2.0), &[]);
    let b = d.add("other gear", Ratio::gear(3.0), &[]);
    d.join((a, 0), (b, 0));
    d.join((a, 1), (b, 1));
    assert!(refused(d).contains("blocks itself"));

    assert!(Transfer::new(&[1.0, 0.0, 0.0], &[1.0, 1.0]).is_err());
}

#[test]
fn a_run_can_be_stopped() {
    let times = Times {
        start: 0.0,
        stop: 1.0,
        longest: None,
        rel: 1e-6,
    };
    let out = run(swing(), &[], times, &mut |_| false);
    assert!(matches!(out, Err(BlockError::Stopped)));
}
