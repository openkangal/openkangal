// SPDX-License-Identifier: AGPL-3.0-or-later
//! What changes on its way: films over time and temperature, melting, heat of
//! friction, a moving spot.

mod common;

use common::*;
use kangal_heat::*;
use std::f64::consts::PI;

const STEEL: f64 = 3.6;

fn all_around(name: &str, action: FaceAction) -> Condition {
    let sets = ["x0", "x1", "y0", "y1", "z0", "z1"];
    Condition {
        name: name.into(),
        faces: sets.iter().map(|s| Face::new(0, *s)).collect(),
        action,
    }
}

/// A block that conducts so well that it has one temperature.
fn small(conditions: Vec<Condition>) -> HeatModel<'static> {
    let mesh = block([0.0; 3], [10.0; 3], [2, 2, 2], true);
    let material = HeatMaterial::new(1e5).with_capacity(STEEL);
    HeatModel {
        bodies: vec![body("Block", mesh, material)],
        conditions,
        ..HeatModel::default()
    }
}

/// The film falls evenly with time, once as a table and once as fields.
#[test]
fn a_film_that_falls() {
    let (first, end) = (0.2, 60.0);
    let table = Amount::Table(vec![[0.0, first], [end, 0.0]]);
    let field = |h: f64| FilmField::new(move |_, _| Some([h, 300.0]));
    let ways = [
        FaceAction::Convection {
            film: Coefficient::Both(table, 1.0.into()),
            around: 300.0.into(),
        },
        FaceAction::ConvectionOver(vec![(0.0, field(first)), (end, field(0.0))]),
    ];
    for way in ways {
        let h = run(&small(vec![all_around("Air", way)]), &span(end, 500.0));
        let exact = |t: f64| {
            let sum = first * (t - 0.5 * t * t / end);
            300.0 + 200.0 * (-0.6 * sum / STEEL).exp()
        };
        let off = h.steps.iter().map(|s| (s.lowest - exact(s.time)).abs());
        let off = off.fold(0.0, f64::max);
        println!(
            "on a falling film: off by {off:.3} K in {} steps",
            h.steps.len()
        );
        assert!(off < 0.5, "{off}");
    }
}

#[test]
fn a_block_finds_its_own_film() {
    let surface = Surface::Upright { height: 10.0 };
    let still = FaceAction::NaturalConvection {
        surface,
        fluid: Fluid::air(),
        around: 293.0.into(),
    };
    let mut heater = all_around("Heater", FaceAction::Flow(500.0.into()));
    heater.faces.truncate(1);
    let state = solve(&small(vec![heater, all_around("Air", still)]));
    let (mut low, mut high) = (293.0, 1000.0);
    for _ in 0..60 {
        let t = 0.5 * (low + high);
        if 600.0 * surface.film(&Fluid::air(), t, 293.0) * (t - 293.0) < 500.0 {
            low = t;
        } else {
            high = t;
        }
    }
    let t = state.temperature[0][0];
    println!(
        "on still air: {t:.3} K against {low:.3} in {} rounds",
        state.iterations
    );
    assert!((t - low).abs() < 0.02);
}

fn erf(x: f64) -> f64 {
    let n = 400;
    let f = |i: usize| (-(x * i as f64 / n as f64).powi(2)).exp();
    let inner: f64 = (1..n)
        .map(|i| f(i) * if i % 2 == 1 { 4.0 } else { 2.0 })
        .sum();
    2.0 / PI.sqrt() * x / n as f64 / 3.0 * (f(0) + inner + f(n))
}

/// Neumann's solution: a melt above its melting point freezes from a cold
/// wall. Solid and liquid have the same conductivity and capacity.
#[test]
fn a_melt_freezes_from_the_wall() {
    let (k, c, heat) = (50.0, 3.0, 600.0);
    let (wall, melts, start) = (300.0, 900.0, 1000.0);
    let front = |l: f64| {
        let e = (l * l).exp() * PI.sqrt() * l;
        c * (melts - wall) / (erf(l) * e) - c * (start - melts) / ((1.0 - erf(l)) * e) - heat
    };
    let (mut low, mut high) = (0.01, 3.0);
    for _ in 0..60 {
        let l = 0.5 * (low + high);
        if front(l) > 0.0 {
            low = l;
        } else {
            high = l;
        }
    }
    let (l, a) = (low, k / c);
    let exact = |x: f64, t: f64| {
        let s = x / (2.0 * (a * t).sqrt());
        if s < l {
            wall + (melts - wall) * erf(s) / erf(l)
        } else {
            start - (start - melts) * (1.0 - erf(s)) / (1.0 - erf(l))
        }
    };
    let mut before = f64::MAX;
    for cells in [30, 60, 120] {
        let mesh = block([0.0; 3], [120.0, 4.0, 4.0], [cells, 1, 1], false);
        let material = HeatMaterial::new(k).with_capacity(c).with_melting(Melting {
            begins: melts - 0.5,
            ends: melts + 0.5,
            heat,
        });
        let model = HeatModel {
            bodies: vec![body("Melt", mesh, material.expect("a material"))],
            conditions: vec![act("Wall", 0, "x0", held(wall))],
            ..HeatModel::default()
        };
        let mut time = span(40.0, start);
        time.keep = Keep::At(vec![40.0]);
        let h = run(&model, &time);
        let nodes = &model.bodies[0].mesh.nodes;
        let off = (0..nodes.len()).map(|n| {
            let t = h.temperature[0].value(0, n, 0);
            (t - exact(nodes[n][0], 40.0)).abs()
        });
        let off = off.sum::<f64>() / nodes.len() as f64;
        let taken = 16.0 * 2.0 * k * (melts - wall) / erf(l) * (40.0 / (PI * a)).sqrt();
        let steps = h.quality.steps.expect("steps");
        println!(
            "on freezing, {cells} cells: front at {:.2} mm, off by {off:.3} K in the mean, heat {:.0} \
             against {taken:.0}, {} steps, {} made again",
            2.0 * l * (a * 40.0).sqrt(),
            -h.conditions[0],
            steps.steps,
            steps.repeated
        );
        assert!(off < before);
        assert!(5 * steps.repeated <= steps.steps, "steps are foreseen");
        before = off;
        near(-h.conditions[0], taken, 0.02);
    }
    assert!(before < 0.01 * (start - wall), "{before}");
}

/// Two bars that rub on each other, their far ends held: the heat goes both
/// ways by the resistances on its way.
#[test]
fn bars_that_rub() {
    let (k, long, made) = ([50.0, 5.0], [20.0, 10.0], 30.0);
    let bar = |x: [f64; 2], n| block([x[0], 0.0, 0.0], [x[1], 6.0, 6.0], n, true);
    for h in [None, Some(0.8)] {
        let model = HeatModel {
            bodies: vec![
                body("Shoe", bar([0.0, 20.0], [4, 2, 2]), HeatMaterial::new(k[0])),
                body(
                    "Disc",
                    bar([20.0, 30.0], [3, 3, 3]),
                    HeatMaterial::new(k[1]),
                ),
            ],
            conditions: vec![
                act("A", 0, "x0", held(300.0)),
                act("B", 1, "x1", held(320.0)),
            ],
            contacts: vec![contact(
                Face::new(0, "x1"),
                Face::new(1, "x0"),
                h.map_or(Pass::Perfect, Pass::Conductance),
            )],
            frictions: vec![Friction {
                name: "Rubbing".into(),
                contact: 0,
                heat: Rubbing::PerArea(made.into()),
            }],
            ..HeatModel::default()
        };
        let state = solve(&model);
        let half = h.map_or(0.0, |h| 0.5 / h);
        let ways = [0, 1].map(|i| long[i] / k[i] + half);
        let middle = (made + 300.0 / ways[0] + 320.0 / ways[1]) / (1.0 / ways[0] + 1.0 / ways[1]);
        println!("on rubbing: {:?}", state.flows.conditions);
        near(
            state.flows.conditions[0],
            -36.0 * (middle - 300.0) / ways[0],
            1e-9,
        );
        near(
            state.flows.conditions[1],
            -36.0 * (middle - 320.0) / ways[1],
            1e-9,
        );
        near(state.flows.contacts[0].made, 36.0 * made, 1e-9);
    }
}

/// What a bell of heat with this radius makes at `d` from its middle, `point`
/// being what a point of the same power makes: the sum over the bell.
fn beneath_a_bell(d: [f64; 3], radius: f64, point: impl Fn([f64; 3]) -> f64) -> f64 {
    let (rings, turns) = (24, 32);
    let wide = 2.0 * radius / f64::from(rings);
    let (mut sum, mut all) = (0.0, 0.0);
    for i in 0..rings {
        let s = (f64::from(i) + 0.5) * wide;
        let part = s * (-2.0 * (s / radius).powi(2)).exp();
        for j in 0..turns {
            let (y, x) = (2.0 * PI * f64::from(j) / f64::from(turns)).sin_cos();
            sum += part * point([d[0] - s * x, d[1] - s * y, d[2]]);
            all += part;
        }
    }
    sum / all
}

/// A spot that runs over a thick plate: the temperatures about it are those
/// of moving points (Rosenthal), summed over the bell.
#[test]
fn a_spot_that_runs() {
    let (k, c, speed, power) = (20.0, 4.0, 1.0, 1.2e5);
    let mesh = block([0.0; 3], [60.0, 27.0, 27.0], [30, 12, 12], false);
    let model = HeatModel {
        bodies: vec![body("Plate", mesh, HeatMaterial::new(k).with_capacity(c))],
        conditions: vec![act(
            "Arc",
            0,
            "z1",
            FaceAction::Spot(Spot {
                power: power.into(),
                path: vec![(0.0, [5.0, 0.0, 27.0]), (40.0, [45.0, 0.0, 27.0])],
                radius: 4.0,
            }),
        )],
        ..HeatModel::default()
    };
    let mut time = span(35.0, 300.0);
    time.size.accuracy = Some(1.0);
    time.keep = Keep::At(vec![35.0]);
    let h = run(&model, &time);
    // The plane of symmetry cuts the spot in half.
    near(h.conditions[0], 0.5 * power * 35.0, 0.02);
    let mut worst = 0f64;
    for (n, p) in model.bodies[0].mesh.nodes.iter().enumerate() {
        let d = [p[0] - 40.0, p[1], p[2] - 27.0];
        let r = d.iter().map(|v| v * v).sum::<f64>().sqrt();
        if !(9.0..12.0).contains(&r) || d[0] > 6.0 {
            continue;
        }
        let rise = beneath_a_bell(d, 4.0, |d| {
            let r = d.iter().map(|v| v * v).sum::<f64>().sqrt();
            power / (2.0 * PI * k * r) * (-speed * (d[0] + r) * c / (2.0 * k)).exp()
        });
        let got = h.temperature[0].value(0, n, 0) - 300.0;
        if (got - rise).abs() / rise > worst {
            worst = (got - rise).abs() / rise;
            println!("on a running spot at {d:.1?}: {got:.2} against {rise:.2}");
        }
    }
    println!(
        "on a running spot: off by {:.1} %, {} steps",
        100.0 * worst,
        h.steps.len()
    );
    assert!(worst < 0.05, "{worst}");
}
