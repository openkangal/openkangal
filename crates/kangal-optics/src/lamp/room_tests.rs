// SPDX-License-Identifier: AGPL-3.0-or-later
//! Measured lamps, planes to measure on, daylight, milk and colours, with
//! known answers.

use super::measured::tests::made;
use super::tests::{ball, block, disc, lit, near, order, point, wall};
use super::*;
use crate::glass::Medium;
use glam::DVec3;
use std::f64::consts::PI;
use std::sync::Arc;

fn sheet(at: DVec3, half: f64, count: usize) -> Sheet {
    Sheet {
        name: "Table".into(),
        corner: at - DVec3::new(half, half, 0.0),
        side: DVec3::X,
        up: DVec3::Y,
        cell: [2.0 * half / count as f64; 2],
        count: [count; 2],
        counts: vec![true; count * count],
    }
}

/// A plane in the open under a measured lamp stops nothing and gets I/h².
#[test]
fn a_measured_lamp_over_a_plane_in_the_open() {
    let table = Measured::of(&made()).unwrap();
    let lumens = table.lumens();
    let floor = wall("Floor", disc(DVec3::ZERO, 4000.0, 1.0), Finish::BLACK);
    let mut lamp = point(DVec3::Z * 3000.0, DVec3::NEG_Z, Pattern::Even);
    lamp.pattern = Pattern::Measured {
        table: Arc::new(table),
        zero: DVec3::X,
    };
    lamp.lumens = lumens;
    let mut order = order(400_000);
    order.cell = 1000.0;
    // Under the lamp, and beside it where the plane 0 and the plane 90 go.
    let up = DVec3::Z * 1000.0;
    order.sheets = vec![
        sheet(up, 200.0, 1),
        sheet(up + DVec3::X * 2000.0, 200.0, 1),
        sheet(up + DVec3::Y * 2000.0, 200.0, 1),
    ];
    let lit = lit(&[floor], 0.0, lamp, &order);
    // 2 m below the lamp 1000 cd straight down in the mean over all planes
    // about the axis; beside it 45 degrees and 1/(8 m²) by the cosine.
    let cos = 0.5f64.sqrt();
    let side = |part: f64| 1000.0 * cos * part * cos / 8.0;
    for (i, want) in [(0, 250.0), (1, side(1.5)), (2, side(0.5))] {
        let own = &lit.sheets[i];
        let area = order.sheets[i].area();
        let mean = Counted {
            value: own.all.value / area,
            error: own.all.error / area,
        };
        near(mean, want, 0.08);
        assert!((own.lux[0] - mean.value).abs() < 1e-9 * want);
        assert!((own.by_source[0] - own.all.value).abs() < 1e-9);
    }
}

/// More rays are sent until the sums are as sure as asked for.
#[test]
fn a_run_goes_on_until_it_is_good_enough() {
    let table = wall("Table", disc(DVec3::ZERO, 500.0, 1.0), Finish::BLACK);
    let lamp = point(DVec3::Z * 1000.0, DVec3::NEG_Z, Pattern::Cone(1.0));
    let mut order = order(2000);
    let short = lit(&[table.clone()], 0.0, lamp.clone(), &order);
    assert_eq!(short.rays, 2000);
    (order.wanted, order.most_rays) = (0.01, 400_000);
    let long = lit(&[table.clone()], 0.0, lamp.clone(), &order);
    assert!(long.unsure <= 0.01 && long.rays > 2000, "{}", long.rays);
    order.most_rays = 3000;
    assert_eq!(lit(&[table], 0.0, lamp, &order).rays, 3000);
}

/// 1000 lx of an even sky, and a sun, on a plate that lies flat.
#[test]
fn daylight_on_a_plate() {
    let front = disc(DVec3::ZERO, 500.0, 1.0);
    let plate = wall("Plate", front.clone(), Finish::BLACK);
    let area = 1e-6 * PI * 500.0f64.powi(2);
    let to = DVec3::new(1.0, 0.0, 1.0).normalize();
    let sky = Sky::new(5, DVec3::Z, DVec3::Z, 1000.0).unwrap();
    for (pattern, lux, want) in [
        (Pattern::Sky(sky), 0.0, 1000.0),
        (Pattern::Sun(to), 800.0, 800.0 * 0.5f64.sqrt()),
    ] {
        let lumens = Source::from_outside(&pattern, &front, lux);
        assert!((lumens / area / want - 1.0).abs() < 2e-3, "{lumens}");
        let daylight = Source {
            shape: Shape::Into(front.clone()),
            lumens,
            ..point(DVec3::ZERO, DVec3::Z, pattern)
        };
        let lit = lit(&[plate.clone()], 0.0, daylight, &order(20_000));
        near(lit.falls[0], lumens, 0.01);
    }
}

/// Without loss all light comes out of milk again, and some of it backwards.
#[test]
fn milk_throws_light_back() {
    let milk = |free: f64| Body {
        name: "Opal".into(),
        medium: Some(Medium::constant("opal", 1.0)),
        milk: Some(Milk { free, forward: 0.0 }),
        faces: block(
            DVec3::new(-500.0, -500.0, 0.0),
            DVec3::new(500.0, 500.0, 4.0),
        ),
    };
    let above = || wall("Above", disc(DVec3::Z * 50.0, 900.0, -1.0), Finish::BLACK);
    let lamp = point(DVec3::Z * -5.0, DVec3::Z, Pattern::Cone(0.02));
    let thin = lit(&[milk(400.0), above()], 0.0, lamp.clone(), &order(100_000));
    // 1 % is thrown once, half of it back.
    near(thin.leaves, 1000.0 * 0.5 * (1.0 - (-0.01f64).exp()), 0.1);
    let thick = lit(&[milk(1.0), above()], 0.0, lamp, &order(20_000));
    assert!(thick.leaves.value > 500.0, "{:?}", thick.leaves);
}

/// A red wall throws back red light only.
#[test]
fn a_coloured_wall_colours_the_light() {
    let mut red = wall("Red", disc(DVec3::ZERO, 500.0, 1.0), Finish::matt(1.0));
    red.faces[0].tint = Some(vec![[590.0, 0.0], [600.0, 0.8]]);
    let lamp = Source {
        spectrum: Spectrum::Even,
        ..point(DVec3::Z * 50.0, DVec3::NEG_Z, Pattern::Cone(0.5))
    };
    let lit = lit(&[red], 0.0, lamp, &order(20_000));
    let [x, _] = lit.thrown_colours[0].chart().unwrap();
    assert!(x > 0.6, "{x}");
    let thrown: f64 = (lit.thrown.iter().zip(&lit.grid.areas))
        .map(|(v, a)| 1e-6 * v * a)
        .sum();
    assert!((thrown / lit.leaves.value - 1.0).abs() < 1e-3);
}

/// Also a lamp in a hollow ball of 90 % with 2 % of holes would do; here the
/// wall is closed, and an eye in it sees the same all around.
#[test]
fn an_eye_in_a_white_hollow() {
    let hollow = wall(
        "Hollow",
        ball(DVec3::ZERO, 100.0, 24, true),
        Finish::matt(0.8),
    );
    let lamp = point(DVec3::X * 40.0, DVec3::Z, Pattern::Even);
    let bodies = [hollow];
    let scene = Scene::new(&bodies, 0.0).unwrap();
    let found = run(&scene, &[lamp.clone()], &order(100_000), &|_| true).unwrap();
    let eye = Eye {
        at: DVec3::ZERO,
        along: DVec3::Y,
        up: DVec3::Z,
    };
    let view = View {
        wide: 1.0,
        pixels: [12, 8],
        each: 1,
    };
    let seen = look(&scene, &[lamp], &found, &eye, &view, 1, &|| true).unwrap();
    // 5000 lm on the wall in all, of which 80 % go on.
    let level = 0.8 * 5000.0 / (4.0 * PI * 0.01) / PI;
    assert!((seen.lux / (PI * level) - 1.0).abs() < 0.03, "{}", seen.lux);
    assert_eq!(seen.unified, None);
    assert_eq!(seen.picture.len(), 96);
}
