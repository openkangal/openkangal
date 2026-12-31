// SPDX-License-Identifier: AGPL-3.0-or-later
//! The changes of temperatures with the shape against central differences at
//! three steps, every state solved anew on moved nodes, and against the
//! closed form of a fin (docs/design/adjoint.md, "Proof").

mod common;

use common::*;
use kangal_heat::adjoint::{by_place, hottest, mean, not_followed};
use kangal_heat::*;
use std::borrow::Cow;

const STEPS: [f64; 3] = [1e-3, 3e-4, 1e-4];

/// The differences need more digits than a study.
fn close() -> SolveOptions<'static> {
    SolveOptions {
        settled: 1e-10,
        rounds: 300,
        ..SolveOptions::default()
    }
}

fn line(from: f64, to: f64) -> Curve {
    Curve::new(vec![[200.0, from], [1200.0, to]]).unwrap()
}

/// Everything that can be followed at once: materials, films and emissivity
/// that change with the temperature, heat by area and in all.
fn mixed(parabolic: bool) -> HeatModel<'static> {
    let mesh = block([0.0; 3], [6.0, 2.0, 2.0], [3, 2, 2], parabolic);
    let material = HeatMaterial {
        conductivity: Conductivity::Same(line(0.7, 1.5)),
        ..HeatMaterial::new(1.0)
    };
    let film = FaceAction::Convection {
        film: Coefficient::OverTemperature(line(0.04, 0.08)),
        around: 900.0.into(),
    };
    let radiation = FaceAction::Radiation {
        emissivity: Coefficient::OverTemperature(line(0.6, 0.9)),
        around: 300.0.into(),
    };
    let source = |name: &str, strength| HeatSource {
        name: name.into(),
        bodies: vec![0],
        strength,
    };
    HeatModel {
        bodies: vec![body("Block", mesh, material)],
        conditions: vec![
            act("Held", 0, "x0", held(350.0)),
            act("Gas", 0, "x1", film),
            act("Glow", 0, "y1", radiation),
            act("Flux", 0, "z1", FaceAction::Flux(2.0.into())),
            act("Flow", 0, "y0", FaceAction::Flow(9.0.into())),
        ],
        sources: vec![
            source("Even", Strength::PerVolume(0.3.into())),
            source("Whole", Strength::Total(7.0.into())),
        ],
        ..HeatModel::default()
    }
}

fn state(model: &HeatModel) -> Vec<f64> {
    steady(model, &close()).unwrap().temperature.remove(0)
}

fn moved(model: &HeatModel<'static>, way: &[[f64; 3]], h: f64) -> HeatModel<'static> {
    let mut out = model.clone();
    let mesh: &mut kangal_field::Mesh = Cow::to_mut(&mut out.bodies[0].mesh);
    for (p, w) in mesh.nodes.iter_mut().zip(way) {
        (0..3).for_each(|k| p[k] += h * w[k]);
    }
    out
}

/// What `slopes` say of a movement of all nodes.
fn along(slopes: &[[f64; 3]], way: &[[f64; 3]]) -> f64 {
    let each = slopes.iter().zip(way);
    each.map(|(s, w)| (0..3).map(|k| s[k] * w[k]).sum::<f64>())
        .sum()
}

/// Any way of all nodes, inside too.
fn any_way(nodes: usize) -> Vec<[f64; 3]> {
    (0..nodes)
        .map(|i| [7.0, 11.0, 13.0].map(|k| (k * i as f64).sin()))
        .collect()
}

#[track_caller]
fn against(
    model: &HeatModel<'static>,
    way: &[[f64; 3]],
    told: f64,
    value: impl Fn(&HeatModel) -> f64,
) {
    let between =
        |h: f64| (value(&moved(model, way, h)) - value(&moved(model, way, -h))) / (2.0 * h);
    for h in STEPS {
        // A step is off by its square: that of half the step takes it out.
        let seen = (4.0 * between(0.5 * h) - between(h)) / 3.0;
        let room = 1e-4 * seen.abs();
        assert!((told - seen).abs() <= room, "{told} for {seen} at {h}");
    }
}

#[test]
fn a_place_and_the_hottest_follow_every_node() {
    for parabolic in [true, false] {
        let model = mixed(parabolic);
        assert_eq!(not_followed(&model), None);
        let t = state(&model);
        let way = any_way(t.len());

        let nodes = &model.bodies[0].mesh.nodes;
        let n = (0..nodes.len())
            .find(|n| nodes[*n] == [6.0, 2.0, 2.0])
            .unwrap();
        let mut one = vec![0.0; t.len()];
        one[n] = 1.0;
        let slopes = by_place(&model, &t, &one, &close()).unwrap();
        against(&model, &way, along(&slopes, &way), |m| state(m)[n]);

        // The mean behind the highest one, with what brings it there held.
        let h = hottest(&model.bodies[0], &t).unwrap();
        assert!(h.part > 0.8 && h.part < 1.05, "{}", h.part);
        let slopes = by_place(&model, &t, &h.by_temperature, &close()).unwrap();
        let told = along(&slopes, &way) + along(&h.by_place, &way);
        let lowest = t.iter().copied().fold(f64::MAX, f64::min);
        let span = h.highest - lowest;
        against(&model, &way, told, |m| {
            span / h.part * mean_of_the_hot(m, &state(m), lowest, span)
        });

        // The mean over the volume.
        let own = mean(&model.bodies[0], &t).unwrap();
        let slopes = by_place(&model, &t, &own.by_temperature, &close()).unwrap();
        let told = along(&slopes, &way) + along(&own.by_place, &way);
        let of = |m: &HeatModel| mean(&m.bodies[0], &state(m)).unwrap().mean;
        against(&model, &way, told, of);
    }
}

/// `∫ r^25 / ∫ r^24`, with the lowest temperature and the span held.
fn mean_of_the_hot(model: &HeatModel, t: &[f64], lowest: f64, span: f64) -> f64 {
    let mesh = &model.bodies[0].mesh;
    let (mut below, mut above) = (0.0, 0.0);
    for e in 0..mesh.blocks[0].len() {
        let tet = kangal_field::tet::Tet::of(mesh, e);
        for (l, w) in tet.product_rule() {
            let p = tet.at(l).unwrap();
            let own = mesh.blocks[0].element(e).iter().zip(p.n);
            let warm: f64 = own.map(|(i, n)| n * t[*i as usize]).sum();
            let r = ((warm - lowest) / span).max(0.0);
            below += r.powi(24) * w * p.volume;
            above += r.powi(25) * w * p.volume;
        }
    }
    above / below
}

/// A straight fin with an insulated tip: `1 / cosh(m L)` of the way to the
/// fluid is left there, `m² = 2 h / (k d)`.
#[test]
fn a_fin_follows_the_closed_form() {
    let (length, thick, film, k) = (40.0, 2.0, 0.05, 50.0);
    let mesh = block([0.0; 3], [length, 4.0, thick], [16, 1, 1], true);
    let model = HeatModel {
        bodies: vec![body("Fin", mesh, HeatMaterial::new(k))],
        conditions: vec![
            act("Root", 0, "x0", held(400.0)),
            act("Above", 0, "z1", fluid(film, 300.0)),
            act("Below", 0, "z0", fluid(film, 300.0)),
        ],
        ..HeatModel::default()
    };
    let t = state(&model);
    let nodes = &model.bodies[0].mesh.nodes;
    let tip = (0..nodes.len())
        .find(|n| nodes[*n] == [length, 4.0, thick])
        .unwrap();
    let ml = (2.0 * film / (k * thick)).sqrt() * length;
    near(t[tip] - 300.0, 100.0 / ml.cosh(), 2e-3);
    let mut one = vec![0.0; t.len()];
    one[tip] = 1.0;
    let slopes = by_place(&model, &t, &one, &close()).unwrap();
    // How the tip changes with m L.
    let by = -100.0 * ml.sinh() / ml.cosh().powi(2);
    let thicker: Vec<_> = nodes.iter().map(|p| [0.0, 0.0, p[2] / thick]).collect();
    near(along(&slopes, &thicker), by * ml * -0.5 / thick, 5e-3);
    let longer: Vec<_> = nodes.iter().map(|p| [p[0] / length, 0.0, 0.0]).collect();
    near(along(&slopes, &longer), by * ml / length, 5e-3);
}

#[test]
fn what_is_not_followed_is_named() {
    let mut model = mixed(true);
    model.conditions.push(act(
        "Air",
        0,
        "z0",
        FaceAction::NaturalConvection {
            surface: Surface::Upright { height: 2.0 },
            fluid: Fluid::air(),
            around: 300.0.into(),
        },
    ));
    let t = vec![300.0; model.bodies[0].mesh.nodes.len()];
    assert!(not_followed(&model).is_some_and(|w| w.contains("still air")));
    assert!(by_place(&model, &t, &t, &close()).is_err());
}
