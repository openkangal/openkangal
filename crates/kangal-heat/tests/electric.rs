// SPDX-License-Identifier: AGPL-3.0-or-later
//! Currents in conductors and their heat against closed forms.

mod common;

use common::*;
use kangal_heat::electric::*;
use kangal_heat::*;
use std::f64::consts::PI;

const COPPER: f64 = 5.8e4;

fn terminal(name: &str, body: usize, set: &str, drive: Drive) -> Terminal {
    Terminal {
        name: name.into(),
        faces: vec![Face::new(body, set)],
        drive,
    }
}

fn volts(v: f64) -> Drive {
    Drive::Voltage(v.into())
}

fn bar(x: [f64; 2], n: [usize; 3]) -> kangal_field::Mesh {
    block([x[0], 0.0, 0.0], [x[1], 5.0, 4.0], n, true)
}

fn even(model: &HeatModel, t: f64) -> Vec<Vec<f64>> {
    model
        .bodies
        .iter()
        .map(|b| vec![t; b.mesh.nodes.len()])
        .collect()
}

/// Two bars in a row with a contact, below zero volts too.
#[test]
fn bars_in_a_row() {
    for conductance in [None, Some(20.0)] {
        let model = HeatModel {
            bodies: vec![
                body(
                    "Copper",
                    bar([0.0, 50.0], [5, 2, 2]),
                    HeatMaterial::new(390.0),
                ),
                body(
                    "Brass",
                    bar([50.0, 80.0], [4, 3, 1]),
                    HeatMaterial::new(110.0),
                ),
            ],
            ..HeatModel::default()
        };
        let sigma = [COPPER, 1.5e4];
        let circuit = Circuit {
            seebeck: Vec::new(),
            conductivity: sigma.map(|s| Some(s.into())).to_vec(),
            terminals: vec![
                terminal("In", 0, "x0", Drive::Current(100.0.into())),
                terminal("Out", 1, "x1", volts(-0.2)),
            ],
            contacts: vec![ElectricContact {
                name: "Joint".into(),
                first: vec![Face::new(0, "x1")],
                second: vec![Face::new(1, "x0")],
                conductance,
                reach: None,
            }],
        };
        let warm = even(&model, 300.0);
        let s = electric::solve(&model.bodies, &circuit, &warm, &SolveOptions::default())
            .expect("currents");
        let joint = conductance.map_or(0.0, |g| 1.0 / (20.0 * g));
        let want = 50.0 / (20.0 * sigma[0]) + 30.0 / (20.0 * sigma[1]) + joint;
        near(s.resistance(0, 1).expect("a current"), want, 1e-9);
        near(s.currents[1], -100.0, 1e-9);
        near(s.power, 1e4 * want, 1e-9);
        // All of the power is heat, and each part has its own.
        let of = |b: usize| s.heat[b].iter().sum::<f64>();
        near(of(0) + of(1), 1e7 * want, 1e-9);
        near(of(0), 1e7 * (50.0 / (20.0 * sigma[0]) + 0.5 * joint), 1e-6);
        near(s.contacts[0].current, 100.0, 1e-8);
        assert!(s.density_error < 1e-6);
        assert!(s.density[0].iter().all(|d| (d[0] - 5.0).abs() < 1e-7));
    }
}

/// From the inside of a quarter of a tube to its outside.
#[test]
fn a_ring_across() {
    let model = HeatModel {
        bodies: vec![body(
            "Ring",
            tube(5.0, 20.0, 3.0, [5, 6, 1], true),
            HeatMaterial::new(1.0),
        )],
        ..HeatModel::default()
    };
    let circuit = Circuit {
        seebeck: Vec::new(),
        conductivity: vec![Some(100.0.into())],
        terminals: vec![
            terminal("In", 0, "x0", volts(1.0)),
            terminal("Out", 0, "x1", volts(0.0)),
        ],
        contacts: Vec::new(),
    };
    let warm = even(&model, 300.0);
    let s = electric::solve(&model.bodies, &circuit, &warm, &SolveOptions::default())
        .expect("currents");
    let want = 4f64.ln() / (0.5 * PI * 3.0 * 100.0);
    let got = s.resistance(0, 1).expect("a current");
    println!("on a ring: {got:.6e} against {want:.6e} Ohm");
    near(got, want, 2e-3);
}

/// A current from the whole side of a bar to its end crowds towards that end.
#[test]
fn a_shoe_has_one_voltage() {
    let model = HeatModel {
        bodies: vec![
            body("Bar", bar([0.0, 20.0], [8, 3, 2]), HeatMaterial::new(1.0)),
            body("Foot", bar([20.0, 30.0], [3, 3, 2]), HeatMaterial::new(1.0)),
        ],
        ..HeatModel::default()
    };
    let warm = even(&model, 300.0);
    let run = |drive: Drive, second: Drive| {
        let circuit = Circuit {
            seebeck: Vec::new(),
            conductivity: vec![Some(100.0.into()), Some(50.0.into())],
            terminals: vec![
                terminal("Side", 0, "y0", drive),
                terminal("Start", 0, "x0", second),
                terminal("Out", 1, "x1", volts(-0.3)),
            ],
            contacts: vec![ElectricContact {
                name: "Joint".into(),
                first: vec![Face::new(0, "x1")],
                second: vec![Face::new(1, "x0")],
                conductance: Some(200.0),
                reach: None,
            }],
        };
        electric::solve(&model.bodies, &circuit, &warm, &SolveOptions::default()).expect("currents")
    };
    let one = |i: f64| Drive::CurrentAtOneVoltage(i.into());
    // The edge between the first two belongs to the second, and does not
    // change the voltage of the first.
    let given = run(volts(0.1), volts(0.15));
    near(given.levels[0], 0.1, 1e-12);
    near(given.levels[1], 0.15, 1e-12);
    let back = run(one(given.currents[0]), one(given.currents[1]));
    for k in 0..3 {
        near(back.currents[k], given.currents[k], 1e-9);
        near(back.levels[k], given.levels[k], 1e-9);
    }
    let off = |a: &ElectricState, b: &ElectricState| {
        let pairs = a.voltage.iter().flatten().zip(b.voltage.iter().flatten());
        pairs.map(|(a, b)| (a - b).abs()).fold(0.0, f64::max)
    };
    assert!(off(&back, &given) < 1e-9, "{}", off(&back, &given));
    near(back.power, given.power, 1e-9);
    let heat: f64 = back.heat.iter().flatten().sum();
    near(heat, 1000.0 * back.power, 1e-9);
    // Spread evenly the same current needs more power.
    let spread = run(
        Drive::Current(given.currents[0].into()),
        one(given.currents[1]),
    );
    println!(
        "power: one voltage {:.6}, even current {:.6}",
        back.power, spread.power
    );
    assert!(spread.power > 1.01 * back.power);
    let heat: f64 = spread.heat.iter().flatten().sum();
    near(heat, 1000.0 * spread.power, 1e-9);
}

#[test]
fn what_carries_no_current_is_refused() {
    let model = HeatModel {
        bodies: vec![
            body("Bar", bar([0.0, 10.0], [1, 1, 1]), HeatMaterial::new(1.0)),
            body(
                "Plastic",
                bar([10.0, 20.0], [1, 1, 1]),
                HeatMaterial::new(1.0),
            ),
        ],
        ..HeatModel::default()
    };
    let warm = even(&model, 300.0);
    let text = |c: &Circuit| {
        let e = electric::solve(&model.bodies, c, &warm, &SolveOptions::default());
        e.expect_err("refused").to_string()
    };
    let mut circuit = Circuit {
        seebeck: Vec::new(),
        conductivity: vec![Some(1.0.into()), None],
        terminals: vec![terminal("In", 0, "x0", Drive::Current(1.0.into()))],
        contacts: Vec::new(),
    };
    assert!(text(&circuit).contains("voltage of Bar"));
    circuit.terminals[0].drive = Drive::CurrentAtOneVoltage(1.0.into());
    assert!(text(&circuit).contains("voltage of Bar"));
    circuit.terminals.push(terminal("Out", 1, "x1", volts(0.0)));
    assert!(text(&circuit).contains("Plastic, which does not conduct"));
}

/// A wire between two cold ends whose resistance grows with the
/// temperature: `ρ = ρ0 (1 + a (T - T0))` with a given current gives a cosine.
#[test]
fn a_wire_warms_itself() {
    let (k, long, a, cold) = (400.0, 60.0, 4e-3, 300.0);
    let points = (0..=60).map(|i| {
        let t = 250.0 + 10.0 * f64::from(i);
        [t, COPPER / (1.0 + a * (t - cold))]
    });
    let model = HeatModel {
        bodies: vec![body(
            "Wire",
            bar([0.0, long], [12, 1, 1]),
            HeatMaterial::new(k),
        )],
        conditions: vec![act("A", 0, "x0", held(cold)), act("B", 0, "x1", held(cold))],
        ..HeatModel::default()
    };
    let density = 60.0;
    let circuit = Circuit {
        seebeck: Vec::new(),
        conductivity: vec![Curve::new(points.collect())],
        terminals: vec![
            terminal(
                "In",
                0,
                "x0",
                Drive::CurrentAtOneVoltage((20.0 * density).into()),
            ),
            terminal("Out", 0, "x1", volts(0.0)),
        ],
        contacts: Vec::new(),
    };
    let r = electric::steady(&model, &circuit, &SolveOptions::default()).expect("a state");
    // k T'' + q0 (1 + a (T - T0)) = 0
    let q0 = 1000.0 * density * density / COPPER;
    let m = (q0 * a / k).sqrt();
    let exact = |x: f64| cold + ((m * (x - 0.5 * long)).cos() / (0.5 * m * long).cos() - 1.0) / a;
    let nodes = model.bodies[0].mesh.nodes.iter();
    let off = nodes
        .zip(&r.heat.temperature[0])
        .map(|(p, t)| (t - exact(p[0])).abs());
    let off = off.fold(0.0, f64::max);
    println!(
        "on a wire: {:.2} K in the middle, off by {off:.4} K, {} rounds",
        exact(0.5 * long),
        r.heat.iterations
    );
    assert!(off < 2e-3 * (exact(0.5 * long) - cold), "{off}");
    near(1000.0 * r.electric.power, r.heat.flows.current, 1e-6);
    assert!(r.heat.quality.balance.error < 1e-6);
}

/// Without a way out, all the current's heat stays: a fuse before it melts.
#[test]
fn a_wire_heats_up() {
    let (c, a, start) = (3.45, 4e-3, 300.0);
    let points = (0..=70).map(|i| {
        let t = 250.0 + 10.0 * f64::from(i);
        [t, COPPER / (1.0 + a * (t - start))]
    });
    let model = HeatModel {
        bodies: vec![body(
            "Wire",
            bar([0.0, 20.0], [2, 1, 1]),
            HeatMaterial::new(400.0).with_capacity(c),
        )],
        ..HeatModel::default()
    };
    let density = 200.0;
    let current = Amount::Table(vec![[0.0, 0.0], [1.0, 0.0], [1.0, 20.0 * density]]);
    let circuit = Circuit {
        seebeck: Vec::new(),
        conductivity: vec![Curve::new(points.collect())],
        terminals: vec![
            terminal("In", 0, "x0", Drive::CurrentAtOneVoltage(current)),
            terminal("Out", 0, "x1", volts(0.0)),
        ],
        contacts: Vec::new(),
    };
    let options = SolveOptions::default();
    let r = electric::over_time(&model, &circuit, &span(2.0, start), &options, &mut |_| true)
        .expect("a history");
    let rate = 1000.0 * density * density / COPPER / c * a;
    let exact = |t: f64| start + ((rate * (t - 1.0).max(0.0)).exp() - 1.0) / a;
    let off = (r.heat.steps.iter()).map(|s| (s.highest - exact(s.time)).abs());
    let off = off.fold(0.0, f64::max);
    println!(
        "on a fuse: {:.1} K at the end, off by {off:.3} K",
        exact(2.0)
    );
    assert!(off < 5e-3 * (exact(2.0) - start), "{off}");
    near(r.heat.current, r.heat.stored, 1e-6);
}
