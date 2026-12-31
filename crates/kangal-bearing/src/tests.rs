// SPDX-License-Identifier: AGPL-3.0-or-later
//! Whole bearings against open reports: NASA TM-2012-217115 (stiffness of
//! rolling bearings, a 210 ball and a 210 roller bearing) and NASA
//! TN D-7870 (a 120 mm bearing at high speed, table III).

use crate::*;
use std::f64::consts::PI;

fn near(got: f64, want: f64, within: f64) {
    assert!((got / want - 1.0).abs() < within, "{got} for {want}");
}

/// rad/s of 1/min.
fn turning(speed: f64) -> f64 {
    speed * PI / 30.0
}

fn steel(young: f64) -> Solid {
    Solid { young, ..STEEL }
}

/// The 210 ball bearing of the report.
fn balls() -> Rolling {
    Rolling {
        kind: Kind::Balls {
            grooves: [0.52; 2],
            angle: 0.0,
        },
        diameter: 12.7,
        circle: 70.0,
        count: 10,
        clearance: 0.0145,
        crown: 0.0,
        element: steel(205_900.0),
        rings: steel(205_900.0),
    }
}

/// Its 210 roller bearing.
fn rollers() -> Rolling {
    Rolling {
        kind: Kind::Rollers { length: 11.05 },
        diameter: 13.0,
        circle: 70.65,
        count: 14,
        clearance: 0.045,
        ..balls()
    }
}

/// The 120 mm bearing: its pitch circle is not in the report and is taken
/// midway between bore and outside. 190 GPa: the steel is at 478 K.
fn fast(angle: f64) -> Rolling {
    Rolling {
        kind: Kind::Balls {
            grooves: [0.54, 0.52],
            angle: angle.to_radians(),
        },
        diameter: 20.638,
        circle: 155.0,
        count: 15,
        clearance: 0.0,
        crown: 0.0,
        element: steel(190_000.0),
        rings: steel(190_000.0),
    }
}

fn radial(radial: f64) -> Working {
    Working {
        radial,
        ..Working::default()
    }
}

fn thrust(axial: f64) -> Working {
    Working {
        axial,
        ..Working::default()
    }
}

/// The largest force over the mean one: Stribeck's number.
fn most(b: &Rolling, load: f64) -> f64 {
    b.at(&radial(load), 0.0).unwrap().most_loaded()[0] * b.count as f64 / load
}

#[test]
fn the_most_loaded_ball_and_roller_are_those_of_the_report() {
    near(most(&balls(), 627.0), 5.499, 0.03);
    near(most(&rollers(), 6940.0), 5.876, 0.012);
    let tight = |b: Rolling| Rolling {
        clearance: 0.0,
        ..b
    };
    near(most(&tight(balls()), 627.0), 4.37, 0.01);
    near(most(&tight(rollers()), 6940.0), 4.08, 0.01);
}

#[test]
fn the_balls_together_carry_the_load() {
    let work = Working {
        radial: 3000.0,
        axial: 2000.0,
        ..Working::default()
    };
    let b = fast(24.0);
    let s = b.at(&work, turning(12_000.0)).unwrap();
    let sum = |of: &dyn Fn(&Element) -> f64| s.elements.iter().map(of).sum::<f64>();
    near(sum(&|e| e.forces[0] * e.angles[0].sin()), 2000.0, 1e-5);
    let along = sum(&|e| e.forces[0] * e.angles[0].cos() * e.around.cos());
    near(along, 3000.0, 1e-5);
    // Each ball is held against its pull outward by the outer race.
    for e in &s.elements {
        let out = e.forces;
        let more = out[1] * e.angles[1].cos() - out[0] * e.angles[0].cos();
        near(more, s.thrown, 1e-5);
    }
}

/// Table III: contact angles in degrees and pressures in MPa, outer race
/// first.
#[test]
fn a_fast_bearing_is_that_of_the_report() {
    let rows = [
        (24.0, 12_000.0, 6672.0, [14.0, 30.0], [1344.0, 1351.0]),
        (24.0, 12_000.0, 22_240.0, [23.0, 31.0], [1731.0, 2048.0]),
        (24.0, 25_000.0, 6672.0, [5.0, 34.0], [1862.0, 1310.0]),
        (24.0, 25_000.0, 22_240.0, [12.0, 34.0], [2096.0, 1965.0]),
        (20.0, 12_000.0, 6672.0, [13.0, 26.0], [1365.0, 1420.0]),
        (20.0, 25_000.0, 22_240.0, [12.0, 30.0], [2110.0, 2041.0]),
    ];
    for (angle, speed, load, angles, pressures) in rows {
        let s = fast(angle).at(&thrust(load), turning(speed)).unwrap();
        let e = s.elements[0];
        for (own, race) in [(0, 1), (1, 0)] {
            let got = e.angles[race].to_degrees();
            assert!((got - angles[own]).abs() < 2.3, "{got} for {}", angles[own]);
            near(e.pressures[race], pressures[own], 0.05);
        }
    }
}

/// A 218 bearing with 17 800 N along its axis: 41.5 degrees by the textbook
/// equation cos(a)/cos(a0) = 1 - d/A.
#[test]
fn the_contact_angle_grows_under_thrust() {
    let b = Rolling {
        kind: Kind::Balls {
            grooves: [0.5232; 2],
            angle: 40.0_f64.to_radians(),
        },
        diameter: 22.225,
        circle: 125.26,
        count: 16,
        clearance: 0.0,
        crown: 0.0,
        element: STEEL,
        rings: STEEL,
    };
    let e = b.at(&thrust(17_800.0), 0.0).unwrap().elements[0];
    assert!((e.angles[0].to_degrees() - 41.6).abs() < 0.3);
    near(e.forces[0], 1679.0, 0.005);
}

/// What the ring is pushed with, for small steps, is what the stiffness says.
#[test]
fn the_stiffness_is_the_slope_of_the_load() {
    let b = fast(24.0);
    let speed = turning(20_000.0);
    let at = |axial: f64, radial: f64| {
        let work = Working {
            radial,
            axial,
            ..Working::default()
        };
        b.at(&work, speed).unwrap()
    };
    let (low, high) = (at(8000.0, 0.0), at(8080.0, 0.0));
    let step = high.moved[0] - low.moved[0];
    near(80.0 / step, low.axial_stiffness, 0.01);
    // Pure thrust: the same all round.
    let k = low.answer.stiffness;
    near(k[0][0], k[1][1], 1e-6);
    assert!(k[0][1].abs() < 1e-6 * k[0][0]);
    // A load across pushes the ring along too, so this one is held.
    let held = Working {
        preload: 8000.0,
        fixed: true,
        ..Working::default()
    };
    let one = b.at(&held, speed).unwrap();
    let two = b
        .at(
            &Working {
                radial: 50.0,
                ..held
            },
            speed,
        )
        .unwrap();
    near(50.0 / two.moved[1], one.answer.stiffness[0][0], 0.01);
}

#[test]
fn speed_loosens_a_sprung_bearing_and_loads_a_held_one() {
    let b = fast(24.0);
    let at = |fixed: bool, speed: f64| {
        let work = Working {
            preload: 3000.0,
            fixed,
            ..Working::default()
        };
        b.at(&work, turning(speed)).unwrap()
    };
    let (rest, sprung, held) = (at(false, 0.0), at(false, 20_000.0), at(true, 20_000.0));
    assert!(sprung.axial_stiffness < 0.8 * rest.axial_stiffness);
    near(sprung.axial, 3000.0, 1e-5);
    assert!(held.axial > 1.1 * 3000.0, "{}", held.axial);
    // Ceramic balls are thrown less: 3.2 over 7.8 of the mass.
    let light = Rolling {
        element: CERAMIC,
        ..b
    };
    near(light.thrown(100.0) / b.thrown(100.0), 3.2 / 7.8, 1e-9);
}

/// The ratings of the reports' bearings, which are those of catalogues.
#[test]
fn the_ratings_are_near_those_of_catalogues() {
    near(balls().dynamic(), 35_083.0, 0.06);
    near(balls().at_rest(), 23_162.0, 0.12);
    near(rollers().dynamic(), 75_464.0, 0.12);
}

#[test]
fn a_life_by_the_balls_is_that_by_the_usual_equation() {
    let b = Rolling {
        clearance: 0.0,
        ..balls()
    };
    let s = b.at(&radial(2000.0), turning(3000.0)).unwrap();
    let life = b.life(&s, None).unwrap();
    near(life.turns, (b.dynamic() / 2000.0).powi(3), 0.03);
    near(life.hours.unwrap(), life.turns * 1e6 / 180_000.0, 1e-9);
    // Another rating shifts it with its third power.
    let twice = b.life(&s, Some(2.0 * b.dynamic())).unwrap();
    near(twice.turns, 8.0 * life.turns, 1e-9);
    near(twice.equivalent, life.equivalent, 1e-9);
    assert_eq!(
        b.life(&b.at(&radial(9.0), 0.0).unwrap(), None)
            .unwrap()
            .hours,
        None
    );
}

/// 1 N·mm at 1000 rad/s is 1 W; the parts by hand for the 210 bearing at
/// 3000 1/min with oil of 20 mm²/s: 1e-7 · 2 · 60000^(2/3) · 70³.
#[test]
fn friction_makes_heat() {
    let b = balls();
    let speed = turning(3000.0);
    let s = b.at(&radial(2000.0), speed).unwrap();
    let f = b.friction(&s, 2000.0, 20.0, Oil::Bath).unwrap();
    near(f.of_oil, 105.1, 0.005);
    assert!(f.of_load > 20.0 && f.of_load < 60.0, "{}", f.of_load);
    near(f.heat, 1e-3 * f.moment() * speed, 1e-9);
    let less = b.friction(&s, 2000.0, 20.0, Oil::Little).unwrap();
    near(less.of_oil, 0.65 * f.of_oil, 1e-9);
}

#[test]
fn springs_in_a_row_and_a_film_that_damps() {
    let hard = Answer {
        stiffness: [[2e5, 0.0], [0.0, 1e5]],
        damping: [[0.0; 2]; 2],
    };
    let mut seat = Support {
        stiffness: 1e4,
        ..Support::default()
    };
    let both = seat.with(&hard, 500.0).unwrap();
    near(both.stiffness[0][0], 1.0 / (1.0 / 2e5 + 1e-4), 1e-9);
    near(both.stiffness[1][1], 1.0 / (1e-5 + 1e-4), 1e-9);
    // One damped spring behind a plain one, by complex numbers.
    seat.damping = 10.0;
    let (w, k) = (500.0, 2e5);
    let (re, im) = (1e4, 10.0 * w);
    let below = (k + re) * (k + re) + im * im;
    let both = seat.with(&hard, w).unwrap();
    near(
        both.stiffness[0][0],
        k * (re * (k + re) + im * im) / below,
        1e-9,
    );
    near(both.damping[0][0], k * k * 10.0 / below, 1e-9);
    // A film with the ring in its middle: pi/2 mu R (L/c)³, twice when whole.
    let film = Squeeze {
        diameter: 60.0,
        length: 20.0,
        gap: 0.1,
        viscosity: 10.0,
        reach: 0.0,
        whole: false,
    };
    let (k, c) = film.short(w);
    assert_eq!(k, 0.0);
    near(c, 0.5 * PI * 1e-8 * 30.0 * 8e6, 1e-9);
    near(
        Squeeze {
            whole: true,
            ..film
        }
        .short(w)
        .1,
        2.0 * c,
        1e-9,
    );
}

#[test]
fn what_cannot_be_is_refused_by_name() {
    let refused = |b: Rolling, w: Working| b.at(&w, 0.0).unwrap_err();
    let crowded = Rolling {
        count: 40,
        ..balls()
    };
    assert!(matches!(
        refused(crowded, radial(1.0)),
        BearingError::BadInput(what) if what.contains("do not fit")
    ));
    assert!(matches!(
        refused(rollers(), thrust(1.0)),
        BearingError::BadInput(what) if what.contains("rollers")
    ));
    assert!(matches!(
        refused(fast(24.0), radial(1.0)),
        BearingError::BadInput(what) if what.contains("contact angle")
    ));
    assert!(balls().at(&radial(f64::NAN), 0.0).is_err());
}
