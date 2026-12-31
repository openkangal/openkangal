// SPDX-License-Identifier: AGPL-3.0-or-later
//! Against closed forms and sums worked out apart from this code.

use crate::line::Line;
use crate::pile::{most, wide, Pile};
use crate::sea::{wave_number, Sea};
use crate::train::{Law, Train};
use crate::{bending, Craft, FloatError, Heeling, Loaded, Skin, Tank};
use glam::DVec3;
use std::f64::consts::{PI, TAU};

fn boxed(low: [f64; 3], high: [f64; 3]) -> Skin {
    let at = |i: usize| {
        let pick = |k: usize| {
            if (i >> (2 - k)) & 1 == 1 {
                high[k]
            } else {
                low[k]
            }
        };
        DVec3::new(pick(0), pick(1), pick(2))
    };
    let sides = [
        [0, 1, 3, 2],
        [4, 6, 7, 5],
        [0, 4, 5, 1],
        [2, 3, 7, 6],
        [0, 2, 6, 4],
        [1, 5, 7, 3],
    ];
    let two = |s: &[usize; 4]| {
        let [a, b, c, d] = s.map(at);
        [[a, b, c], [a, c, d]]
    };
    Skin {
        triangles: sides.iter().flat_map(two).collect(),
    }
}

/// 100 x 20 x 10, 4 deep, its weight 6 over the bottom.
fn barge() -> Craft {
    Craft {
        hull: boxed([0.0, -10.0, 0.0], [100.0, 10.0, 10.0]),
        density: 1.0,
        mass: 8000.0,
        middle: DVec3::new(50.0, 0.0, 6.0),
        tanks: Vec::new(),
    }
}

fn heeling(craft: &Craft) -> Heeling<'_> {
    Heeling {
        craft,
        up: DVec3::Z,
        along: DVec3::X,
        trims: true,
    }
}

#[track_caller]
fn near(got: f64, want: f64, off: f64) {
    assert!((got - want).abs() < off, "{got} for {want}");
}

#[test]
fn a_box_lies_as_the_book_says() {
    let craft = barge();
    near(craft.hull.volume(), 20_000.0, 1e-8);
    assert!(craft.hull.gap() < 1e-14);
    let rest = craft.rest(DVec3::Z).unwrap();
    near(rest.level, 4.0, 1e-10);
    near(rest.below.volume, 8000.0, 1e-7);
    near(rest.below.middle.z, 2.0, 1e-10);
    near(rest.below.area, 2000.0, 1e-8);
    near(rest.holds[0], 2.0 + 8.333_333_333 - 6.0, 1e-8);
    near(rest.holds[1], 210.333_333_333 - 6.0, 1e-7);
    // The least one is across it.
    near(rest.ways[0].y.abs(), 1.0, 1e-9);
    assert!(rest.stands());
}

#[test]
fn the_arm_over_the_heel() {
    let craft = barge();
    let of = heeling(&craft);
    let want = [
        (5.0, 0.380_455),
        (10.0, 0.774_971),
        (20.0, 1.670_874),
        (30.0, 2.456_505),
        (40.0, 2.588_852),
        (50.0, 2.185_392),
        (60.0, 1.526_336),
        (70.0, 0.732_559),
        (80.0, -0.126_614),
        (90.0, -1.0),
    ];
    let heels: Vec<f64> = want.iter().map(|w| f64::to_radians(w.0)).collect();
    let arms = of.over(&heels).unwrap();
    for (arm, (_, want)) in arms.iter().zip(want) {
        near(arm.arm, want, 1e-5);
        near(arm.trim, 0.0, 1e-9);
    }
    let gone = of.between(&arms[7], &arms[8], |a| a.arm).unwrap();
    near(gone.heel.to_degrees(), 78.549_5, 1e-4);
    // The edge of the deck goes under. The far edge of the bottom is out of the water since
    // 21.8 degrees, so what is wet of 80 m² is a triangle up the side: `10² / (2 tan) = 80`.
    let deck = DVec3::new(50.0, 10.0, 10.0);
    let wet = of.between(&arms[2], &arms[4], |a| a.depth(deck)).unwrap();
    near(wet.heel.to_degrees(), 0.625f64.atan().to_degrees(), 1e-6);
    let steps: Vec<f64> = (0..=40).map(|d| f64::from(d).to_radians()).collect();
    let arms = of.over(&steps).unwrap();
    let area: f64 = (arms.windows(2))
        .map(|w| 0.5 * (w[0].arm + w[1].arm) * 1f64.to_radians())
        .sum();
    near(area, 1.098_12, 1e-5);
}

#[test]
fn loose_liquid_takes_from_what_holds() {
    let mut craft = barge();
    let tank = boxed([40.0, -8.0, 0.0], [60.0, 8.0, 4.0]);
    let volume = 20.0 * 16.0 * 2.0;
    // The weight as a whole stays where it was.
    craft.middle =
        (craft.middle * 8000.0 - DVec3::new(50.0, 0.0, 1.0) * volume) / (8000.0 - volume);
    craft.mass -= volume;
    craft.tanks.push(Tank {
        skin: tank,
        volume,
        density: 1.0,
    });
    let rest = craft.rest(DVec3::Z).unwrap();
    near(rest.middle.z, 6.0, 1e-10);
    near(rest.holds[0], 4.333_333_333 - 0.853_333_333, 1e-8);
    let heels = [5.0, 10.0, 20.0, 30.0].map(f64::to_radians);
    let arms = heeling(&craft).over(&heels).unwrap();
    for (arm, want) in arms
        .iter()
        .zip([0.305_797, 0.624_488, 1.402_630, 2.168_245])
    {
        near(arm.arm, want, 1e-5);
    }
}

/// A square log, 1 thick and 4 long.
fn log(density: f64) -> Craft {
    Craft {
        hull: boxed([0.0, -0.5, 0.0], [4.0, 0.5, 1.0]),
        density: 1.0,
        mass: 4.0 * density,
        middle: DVec3::new(2.0, 0.0, 0.5),
        tanks: Vec::new(),
    }
}

#[test]
fn a_square_log_turns_until_it_stands() {
    for (density, stands) in [(0.21, true), (0.213, false), (0.787, false), (0.79, true)] {
        let rest = log(density).rest(DVec3::Z).unwrap();
        assert_eq!(rest.stands(), stands, "{density}");
    }
    let heel = |density: f64| {
        let rest = log(density).settles(DVec3::Z).unwrap();
        assert!(rest.stands());
        rest.up.y.abs().atan2(rest.up.z.abs()).to_degrees()
    };
    let quarter = heel(0.25);
    near(quarter.min(90.0 - quarter), 26.565_05, 1e-4);
    near(heel(0.5), 45.0, 1e-4);
}

#[test]
fn a_load_beside_the_middle_trims_and_heels() {
    let mut craft = barge();
    craft.middle = (craft.middle * 8000.0 + DVec3::new(70.0, 3.0, 10.0) * 500.0) / 8500.0;
    craft.mass = 8500.0;
    let rest = craft.rest(DVec3::Z).unwrap();
    near(rest.up.x, -0.006_121_17, 1e-7);
    near(rest.up.y, -0.047_065_64, 1e-7);
    near(rest.up.z, 0.998_873_04, 1e-7);
    let corners = [(0.0, -10.0), (0.0, 10.0), (100.0, -10.0), (100.0, 10.0)];
    for ((x, y), want) in corners
        .iter()
        .zip([3.468_496, 4.409_809, 4.080_612, 5.021_925])
    {
        near(rest.depth(DVec3::new(*x, *y, 0.0)), want, 1e-5);
    }
    near(rest.holds[0], 3.766_89, 1e-4);
    near(rest.holds[1], 192.204_50, 1e-3);
    let settled = craft.settles(DVec3::Z).unwrap();
    assert!((settled.up - rest.up).length() < 1e-8);
}

#[test]
fn what_cannot_float_is_refused() {
    let mut heavy = barge();
    heavy.mass = 20_001.0;
    assert_eq!(heavy.rest(DVec3::Z).unwrap_err(), FloatError::Sinks);
    let mut open = barge();
    open.hull.triangles.pop();
    assert_eq!(open.rest(DVec3::Z).unwrap_err(), FloatError::Open);
    let mut full = barge();
    full.tanks.push(Tank {
        skin: boxed([1.0, 1.0, 1.0], [2.0, 2.0, 2.0]),
        volume: 1.5,
        density: 1.0,
    });
    assert_eq!(full.rest(DVec3::Z).unwrap_err(), FloatError::BadInput);
}

#[test]
fn a_hollow_that_is_shut_keeps_water_out() {
    let mut skin = boxed([0.0; 3], [2.0; 3]);
    let inner = boxed([0.5; 3], [1.5; 3]);
    let turned = inner.triangles.iter().map(|[a, b, c]| [*a, *c, *b]);
    skin.triangles.extend(turned);
    near(skin.volume(), 7.0, 1e-12);
    let outside = skin.outside(1e-6);
    near(outside.volume(), 8.0, 1e-12);
    assert_eq!(outside.triangles.len(), 12);
}

#[test]
fn a_barge_with_its_load_in_the_middle_sags() {
    let craft = Craft {
        middle: DVec3::new(50.0, 0.0, 5.0),
        ..barge()
    };
    // 2000 even, 6000 even on the middle half.
    let own = boxed([0.0, -10.0, 0.0], [100.0, 10.0, 10.0]);
    let load = boxed([25.0, -10.0, 0.0], [75.0, 10.0, 10.0]);
    let loaded = Loaded {
        bodies: vec![(&own, 0.1), (&load, 0.6)],
        points: Vec::new(),
    };
    let rest = craft.rest(DVec3::Z).unwrap();
    let cuts = bending(&craft, &rest, &loaded, DVec3::X, 40).unwrap();
    let most = kangal_field::largest(cuts.iter().map(|c| c.shear.abs()));
    near(most, 1500.0, 1e-6);
    near(cuts[20].moment.abs(), 37_500.0, 1e-5);
    near(cuts[40].shear, 0.0, 1e-6);
    near(cuts[40].moment, 0.0, 1e-4);
    // More water than weight at the ends: they are pushed up, the middle hangs.
    assert!(cuts[20].moment < 0.0);
    // The same load as masses at places.
    let step = |i: usize| (6000.0 / 50.0, DVec3::new(25.5 + i as f64, 0.0, 5.0));
    let loaded = Loaded {
        bodies: vec![(&own, 0.1)],
        points: (0..50).map(step).collect(),
    };
    let cuts = bending(&craft, &rest, &loaded, DVec3::X, 40).unwrap();
    near(cuts[20].moment, -37_500.0, 40.0);
    assert!(bending(&craft, &rest, &loaded, DVec3::Z, 40).is_none());
}

#[test]
fn waves_and_seas() {
    let long = |period: f64, deep: f64| TAU / wave_number(TAU / period, deep, 9.81);
    near(long(10.0, 20.0), 121.236_91, 1e-4);
    near(long(10.0, 1000.0), 156.131_00, 1e-4);
    near(long(6.0, 20.0), 55.049_54, 1e-4);
    near(long(15.0, 5.0), 103.485_59, 1e-4);
    let want = [
        (1.0, 0.004_554_85, 0.710_65, 0.771_79),
        (3.3, 0.002_986_89, 0.777_64, 0.834_34),
        (5.0, 0.002_450_92, 0.805_51, 0.858_35),
    ];
    for (sharp, size, crossing, mean) in want {
        let sea = Sea {
            height: 3.0,
            peak: 10.0,
            sharp,
        };
        let w = sea.waves(9.81);
        near(w.size / size, 1.0, 1e-3);
        near(w.crossing / 10.0 / crossing, 1.0, 1e-3);
        near(w.mean / 10.0 / mean, 1.0, 1e-3);
    }
}

/// The water summed over an upright pile gives what the closed form does, and a bar that
/// lies along the wave feels only what goes up and down.
#[test]
fn a_wave_passes_bars() {
    let pile = Pile {
        diameter: 1.0,
        deep: 20.0,
        height: 5.0,
        period: 10.0,
        density: 1025.0,
        drag: 1.05,
        inertia: 1.2,
        g: 9.81,
    };
    let train = Train {
        deep: pile.deep,
        height: pile.height,
        period: pile.period,
        g: pile.g,
    };
    let law = Law {
        density: pile.density,
        drag: pile.drag,
        inertia: pile.inertia,
    };
    let k = train.wave_number();
    let on = |axis: DVec3, up: f64, turn: f64| {
        let w = train.at(k, up, turn);
        let of = |v: [f64; 2]| DVec3::X * v[0] + DVec3::Z * v[1];
        law.push(pile.diameter, axis, of(w.speed), of(w.change))
    };
    let known = pile.pushed();
    for turn in [0.0, 0.4, PI / 2.0, 2.5] {
        let part = pile.deep / 2000.0;
        let all = (0..2000).map(|i| on(DVec3::Z, -(i as f64 + 0.5) * part, turn) * part);
        let whole: DVec3 = all.sum();
        let (c, s) = (turn.cos(), turn.sin());
        let want = known.drag[0] * c * c.abs() + known.inertia[0] * s;
        near(whole.x, want, 0.05);
        near(whole.z, 0.0, 1e-9);
    }
    // At the crest the water stands still upwards and falls soonest.
    let lying = on(DVec3::X, -5.0, 0.0);
    let omega = TAU / pile.period;
    let up = (k * 15.0).sinh() / (k * 20.0).sinh();
    let falls = -omega * omega * 0.5 * pile.height * up;
    near(lying.z, 1025.0 * 1.2 * PI / 4.0 * falls, 1e-6);
    near(lying.x, 0.0, 1e-9);
    // Nothing moves above the level or in the ground.
    assert_eq!(on(DVec3::Z, 0.1, 0.0), DVec3::ZERO);
    assert_eq!(on(DVec3::Z, -20.1, 0.0), DVec3::ZERO);
    assert!(!train.breaks());
    assert!(Train {
        height: 16.0,
        ..train
    }
    .breaks());
}

#[test]
fn a_pile_in_waves() {
    let pile = Pile {
        diameter: 1.0,
        deep: 20.0,
        height: 5.0,
        period: 10.0,
        density: 1025.0,
        drag: 1.05,
        inertia: 1.2,
        g: 9.81,
    };
    let p = pile.pushed();
    near(p.drag[0], 25_239.912, 0.01);
    near(p.drag[1], 293_781.04, 0.1);
    near(p.inertia[0], 18_397.115, 0.01);
    near(p.inertia[1], 198_846.01, 0.1);
    let [force, turn] = most(p.drag[0], p.inertia[0]);
    near(force, 28_592.279, 0.01);
    near(turn.to_degrees(), 21.373, 1e-3);
    assert_eq!(most(1.0, 3.0), [3.0, PI / 2.0]);
    // In deep water nothing grows too large.
    let far = Pile {
        deep: 5000.0,
        ..pile
    };
    assert!(far.pushed().drag.iter().all(|v| v.is_finite()));
    for (turn, want) in [
        (0.05, 2.006_537),
        (0.1, 2.019_181),
        (0.5, 2.005_632),
        (1.0, 1.371_616),
        (2.0, 0.560_834),
    ] {
        near(wide(turn).unwrap(), want, 2e-6);
    }
    assert!(wide(2.4).is_none());
}

#[test]
fn a_line_partly_on_the_ground() {
    let line = Line {
        length: 500.0,
        weight: 1000.0,
        height: 100.0,
    };
    let want = [
        (1e5, 173.205_1, 458.490_7, 6163.05),
        (2e5, 223.606_8, 468.877_9, 14_706.65),
        (5e5, 331.662_5, 479.518_7, 51_706.80),
    ];
    for (pull, hanging, away, stiff) in want {
        let h = line.hangs(pull).unwrap();
        near(h.hanging, hanging, 1e-4);
        near(h.away, away, 1e-4);
        near(h.stiff, stiff, 0.01);
        near(h.pull, pull + 1e5, 1e-6);
        near(line.pulled(h.away).unwrap(), pull, 1e-3);
    }
    assert!(line.hangs(line.most() * 1.01).is_none());
    assert!(line.pulled(350.0).is_none() && line.pulled(495.0).is_none());
}
