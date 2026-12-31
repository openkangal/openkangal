// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lit scenes whose answers are known.

use super::*;
use crate::glass::Medium;
use crate::surface::Coating;
use glam::DVec3;
use std::f64::consts::{PI, TAU};
use std::sync::Arc;

/// A ball of `n` times `2n` patches about `at`; `inwards` turns its faces to
/// the middle: the wall of a hollow.
pub(super) fn ball(at: DVec3, radius: f64, n: usize, inwards: bool) -> Vec<[DVec3; 3]> {
    let point = |i: usize, k: usize| {
        let (st, ct) = (PI * i as f64 / n as f64).sin_cos();
        let (sp, cp) = (TAU * k as f64 / (2 * n) as f64).sin_cos();
        at + DVec3::new(st * cp, st * sp, ct) * radius
    };
    let mut out = Vec::new();
    for i in 0..n {
        for k in 0..2 * n {
            let [a, b, c, d] = [
                point(i, k),
                point(i + 1, k),
                point(i + 1, k + 1),
                point(i, k + 1),
            ];
            if i + 1 < n {
                out.push([a, b, c]);
            }
            if i > 0 {
                out.push([a, c, d]);
            }
        }
    }
    if inwards {
        out.iter_mut().for_each(|t| t.swap(1, 2));
    }
    out
}

/// A disc square to z about `at`, seen from the side `up` (1 or -1).
pub(super) fn disc(at: DVec3, radius: f64, up: f64) -> Vec<[DVec3; 3]> {
    let rim = |k: usize| {
        let (s, c) = (TAU * k as f64 / 96.0).sin_cos();
        at + DVec3::new(c, up * s, 0.0) * radius
    };
    (0..96).map(|k| [at, rim(k), rim(k + 1)]).collect()
}

/// A box from `low` to `high`.
pub(super) fn block(low: DVec3, high: DVec3) -> Vec<Face> {
    let at = |i: usize| {
        let pick = |bit: usize, a: f64, b: f64| if i & bit == 0 { a } else { b };
        DVec3::new(
            pick(1, low.x, high.x),
            pick(2, low.y, high.y),
            pick(4, low.z, high.z),
        )
    };
    let sides = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    let face = |s: [usize; 4]| {
        let [a, b, c, d] = s.map(at);
        polished(vec![[a, b, c], [a, c, d]])
    };
    sides.into_iter().map(face).collect()
}

fn polished(triangles: Vec<[DVec3; 3]>) -> Face {
    Face {
        triangles,
        exact: None,
        finish: Finish::POLISHED,
        tint: None,
    }
}

pub(super) fn wall(name: &str, triangles: Vec<[DVec3; 3]>, finish: Finish) -> Body {
    Body {
        name: name.into(),
        medium: None,
        milk: None,
        faces: vec![Face {
            triangles,
            exact: None,
            finish,
            tint: None,
        }],
    }
}

pub(super) fn point(at: DVec3, axis: DVec3, pattern: Pattern) -> Source {
    Source {
        name: "Lamp".into(),
        shape: Shape::Point { at, axis },
        pattern,
        lumens: 1000.0,
        spectrum: Spectrum::Line(555.0),
    }
}

pub(super) fn order(rays: usize) -> Order {
    Order {
        rays,
        parts: 20,
        seed: 1,
        axis: DVec3::Z,
        side: DVec3::X,
        cell: 5.0,
        most_cells: 40,
        ways: 0,
        sheets: Vec::new(),
        wanted: 0.0,
        most_rays: 0,
    }
}

pub(super) fn lit(bodies: &[Body], gap: f64, source: Source, order: &Order) -> Lit {
    let scene = Scene::new(bodies, gap).unwrap();
    let lit = run(&scene, &[source], order, &|_| true).unwrap();
    // Light is neither made nor lost.
    let kept: f64 = lit.kept.iter().map(|k| k.value).sum();
    let all = kept + lit.leaves.value + lit.lost.value;
    assert!((all / lit.sent - 1.0).abs() < 0.01, "{all}");
    assert!(lit.lost.value < 1e-3 * lit.sent, "{:?}", lit.lost);
    lit
}

/// Within five deviations and not by a wide error.
pub(super) fn near(got: Counted, want: f64, wide: f64) {
    let off = (got.value - want).abs();
    let allowed = 5.0 * got.error + 2e-3 * want;
    assert!(off < allowed && got.error < wide * want, "{got:?} {want}");
}

/// Under a small lamp stand I/h² lx, and beside it I·cos³/h².
#[test]
fn a_lamp_over_a_table() {
    let table = wall("Table", disc(DVec3::ZERO, 500.0, 1.0), Finish::BLACK);
    let lamp = point(DVec3::Z * 1000.0, DVec3::NEG_Z, Pattern::Cone(1.0));
    let mut order = order(400_000);
    (order.cell, order.most_cells) = (100.0, 12);
    let lit = lit(&[table], 0.0, lamp, &order);
    let candela = 1000.0 / (TAU * (1.0 - 1f64.cos()));
    // Each cd gives 2π·(1 - cos) lm up to the angle of the rim.
    let rim = 0.5f64.atan();
    near(lit.falls[0], candela * TAU * (1.0 - rim.cos()), 0.02);
    let mut worst: f64 = 0.0;
    for (at, (v, e)) in lit
        .grid
        .nodes
        .iter()
        .zip(lit.lux.iter().zip(&lit.lux_error))
    {
        let r = at.x.hypot(at.y);
        // At the rim a cell reaches past the disc of the polygon.
        if r < 400.0 && r > 50.0 {
            let cos = 1000.0 / 1000f64.hypot(r);
            let want = candela * cos.powi(3);
            worst = worst.max((v - want).abs() / (e + 0.01 * want));
        }
    }
    assert!(worst < 6.0, "{worst}");
}

/// The part of the light a matt disc sends to another one on its axis
/// (J. Howell, Catalog of Radiation Heat Transfer Configuration Factors,
/// C-41).
#[test]
fn a_matt_disc_lights_another_one() {
    let (r1, r2, h) = (30.0f64, 50.0, 40.0);
    let target = wall("Target", disc(DVec3::Z * h, r2, -1.0), Finish::BLACK);
    let source = Source {
        shape: Shape::Faces(disc(DVec3::ZERO, r1, 1.0)),
        ..point(DVec3::ZERO, DVec3::Z, Pattern::Matt)
    };
    let lit = lit(&[target], 0.0, source, &order(200_000));
    let (a, b) = (r1 / h, r2 / h);
    let s = 1.0 + (1.0 + b * b) / (a * a);
    let part = 0.5 * (s - (s * s - 4.0 * (r2 / r1).powi(2)).sqrt());
    near(lit.falls[0], 1000.0 * part, 0.01);
}

/// In a matt hollow of the reflectance ρ all walls together get Φ/(1 - ρ)
/// (A. Ulbricht 1900).
#[test]
fn a_white_hollow_gathers_light() {
    let hollow = wall(
        "Hollow",
        ball(DVec3::ZERO, 100.0, 24, true),
        Finish::matt(0.8),
    );
    let lamp = point(DVec3::X * 40.0, DVec3::Z, Pattern::Even);
    let lit = lit(&[hollow], 0.0, lamp, &order(60_000));
    near(lit.falls[0], 1000.0 / (1.0 - 0.8), 0.01);
    near(lit.kept[0], 1000.0, 0.01);
}

/// A pane of index 1.5 lets (1 - R)/(1 + R) through with all reflections
/// between its faces, R = 0.04.
#[test]
fn a_pane_of_glass() {
    let pane = Body {
        name: "Pane".into(),
        medium: Some(Medium::constant("glass", 1.5)),
        milk: None,
        faces: block(DVec3::new(-50.0, -50.0, 0.0), DVec3::new(50.0, 50.0, 4.0)),
    };
    let wall = wall("Wall", disc(DVec3::Z * 50.0, 60.0, -1.0), Finish::BLACK);
    let lamp = point(DVec3::Z * -50.0, DVec3::Z, Pattern::Cone(0.02));
    let lit = lit(&[pane, wall], 0.0, lamp, &order(100_000));
    near(lit.falls[6], 1000.0 * 0.96 / 1.04, 0.01);
}

/// Light that starts inside a rod within the angle of total reflection comes
/// out of its end alone.
#[test]
fn a_rod_guides_light() {
    let rod = Body {
        name: "Rod".into(),
        medium: Some(Medium::constant("acrylic", 1.49)),
        milk: None,
        faces: block(DVec3::new(-5.0, -5.0, 0.0), DVec3::new(5.0, 5.0, 300.0)),
    };
    let end = wall("End", disc(DVec3::Z * 300.5, 30.0, -1.0), Finish::BLACK);
    // The angle to the side is at least 90 - 45 degrees; total reflection
    // starts at asin(1/1.49) = 42.2.
    let lamp = point(DVec3::new(1.0, 0.5, 10.0), DVec3::Z, Pattern::Cone(0.5));
    let mut bodies = vec![rod.clone(), end];
    let through = lit(&bodies, 0.0, lamp.clone(), &order(40_000));
    // What the end reflects goes back and out of the other end.
    let out = through.falls[6].value + through.leaves.value;
    assert!((out - 1000.0).abs() < 5.0, "{out}");
    assert!(through.falls[6].value > 900.0);
    // Its sides painted black: only what goes straight gets there.
    for f in &mut bodies[0].faces[2..] {
        f.finish = Finish::BLACK;
    }
    let dark = lit(&bodies, 0.0, lamp, &order(40_000));
    assert!(dark.falls[6].value < 10.0, "{:?}", dark.falls[6]);
}

struct Round(DVec3, f64);

impl Exact for Round {
    fn nearest(&self, p: DVec3) -> (DVec3, DVec3) {
        let n = (p - self.0).normalize_or(DVec3::Z);
        (self.0 + n * self.1, n)
    }
}

/// A ball lens of index 1.5 has the focal length 1.5·R from its middle: what
/// stands at 3·R is imaged at 3·R. Coarse triangles alone would miss it.
#[test]
fn a_ball_lens_images_by_its_exact_face() {
    let radius = 20.0;
    let ball = Body {
        name: "Ball".into(),
        medium: Some(Medium::constant("glass", 1.5)),
        milk: None,
        faces: vec![Face {
            triangles: ball(DVec3::ZERO, radius, 12, false),
            exact: Some(Arc::new(Round(DVec3::ZERO, radius))),
            finish: Finish::Clear {
                coating: Coating::Given {
                    reflects: 0.0,
                    absorbs: 0.0,
                },
                rough: 0.0,
            },
            tint: None,
        }],
    };
    let screen = wall("Screen", disc(DVec3::Z * 60.0, 30.0, -1.0), Finish::BLACK);
    let lamp = point(DVec3::Z * -60.0, DVec3::Z, Pattern::Cone(0.03));
    let gap = radius * (1.0 - (PI / 24.0).cos());
    let mut order = order(4000);
    order.ways = 50;
    let lit = lit(&[ball, screen], gap, lamp, &order);
    assert_eq!(lit.ways.len(), 50);
    for w in &lit.ways {
        let last = w.points[w.points.len() - 1];
        assert_eq!(w.points.len(), 4);
        assert!((last.z - 60.0).abs() < 1e-9);
        assert!(last.x.hypot(last.y) < 0.05, "{last}");
    }
}

#[test]
fn the_same_seed_gives_the_same_numbers() {
    let make = |seed: u64| {
        let hollow = wall(
            "Hollow",
            ball(DVec3::ZERO, 50.0, 8, true),
            Finish::matt(0.5),
        );
        let scene = Scene::new(&[hollow], 0.0).unwrap();
        let lamp = point(DVec3::ZERO, DVec3::Z, Pattern::Matt);
        let mut order = order(5000);
        order.seed = seed;
        run(&scene, &[lamp], &order, &|_| true).unwrap()
    };
    let (a, b, c) = (make(4), make(4), make(5));
    assert_eq!(a.lux, b.lux);
    assert_eq!(a.falls, b.falls);
    assert_ne!(a.lux, c.lux);
}

/// The intensity of a bare lamp is what its pattern says.
#[test]
fn light_that_leaves_is_told_by_angle() {
    let speck = wall("Speck", disc(DVec3::Z * -1000.0, 0.01, 1.0), Finish::BLACK);
    let lamp = point(DVec3::ZERO, DVec3::Z, Pattern::Matt);
    let lit = lit(&[speck], 0.0, lamp, &order(200_000));
    // 1000 lm by the cosine: 1000/π cd ahead.
    let ahead = 1000.0 / PI;
    for (i, c) in lit.candela.iter().enumerate().take(16) {
        let (a, b) = (PI * i as f64 / 36.0, PI * (i + 1) as f64 / 36.0);
        let mean = 0.5 * (a.cos() + b.cos());
        assert!(
            (c.value - ahead * mean).abs() < 5.0 * c.error + 1.0,
            "{i} {c:?}"
        );
    }
    assert!(lit.candela[20].value < 1e-9);
}

#[test]
fn colours_travel_with_the_light() {
    let table = wall("Table", disc(DVec3::ZERO, 500.0, 1.0), Finish::BLACK);
    let lamp = Source {
        spectrum: Spectrum::Glow(3000.0),
        ..point(DVec3::Z * 100.0, DVec3::NEG_Z, Pattern::Cone(1.0))
    };
    let lit = lit(&[table], 0.0, lamp, &order(50_000));
    let t = lit.colours[0].kelvin().unwrap();
    assert!((t - 3000.0).abs() < 60.0, "{t}");
}

#[test]
fn a_run_can_be_stopped_and_needs_light() {
    let table = wall("Table", disc(DVec3::ZERO, 5.0, 1.0), Finish::BLACK);
    let scene = Scene::new(&[table], 0.0).unwrap();
    let lamp = point(DVec3::Z, DVec3::Z, Pattern::Even);
    let stopped = run(&scene, &[lamp.clone()], &order(100), &|_| false);
    assert_eq!(stopped.err(), Some(crate::OpticsError::Stopped));
    let dark = Source {
        lumens: 0.0,
        ..lamp
    };
    let none = run(&scene, &[dark], &order(100), &|_| true);
    assert_eq!(none.err(), Some(crate::OpticsError::Dark));
}
