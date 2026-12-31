// SPDX-License-Identifier: AGPL-3.0-or-later
//! Faces that radiate to each other, against the closed forms for grey
//! surfaces.

mod common;

use common::*;
use kangal_heat::*;

fn radiator(emissivity: f64, faces: &[(usize, &str)]) -> Radiator {
    Radiator {
        faces: faces.iter().map(|(b, s)| Face::new(*b, *s)).collect(),
        emissivity: emissivity.into(),
    }
}

fn closed(faces: Vec<Radiator>, mirrors: Vec<Mirror>) -> Enclosure {
    Enclosure {
        name: "Space".into(),
        faces,
        surroundings: None,
        mirrors,
        patches: None,
    }
}

fn mirror(point: [f64; 3], normal: [f64; 3]) -> Mirror {
    Mirror { point, normal }
}

/// Planes round a prism from the origin to `x` and `y`: it goes on for ever.
fn all_round(x: f64, y: f64) -> Vec<Mirror> {
    vec![
        mirror([0.0; 3], [1.0, 0.0, 0.0]),
        mirror([x, 0.0, 0.0], [-1.0, 0.0, 0.0]),
        mirror([0.0; 3], [0.0, 1.0, 0.0]),
        mirror([0.0, y, 0.0], [0.0, -1.0, 0.0]),
    ]
}

/// Between two grey surfaces, the first one round or flat inside the second.
fn between(areas: [f64; 2], e: [f64; 2], t: [f64; 2]) -> f64 {
    let drive = STEFAN_BOLTZMANN * (t[0].powi(4) - t[1].powi(4));
    areas[0] * drive / (1.0 / e[0] + areas[0] / areas[1] * (1.0 / e[1] - 1.0))
}

fn slab(z: [f64; 2], cells: [usize; 3]) -> kangal_field::Mesh {
    block([0.0, 0.0, z[0]], [20.0, 20.0, z[1]], cells, true)
}

#[test]
fn wide_plates() {
    let model = HeatModel {
        bodies: vec![
            body("Hot", slab([0.0, 2.0], [3, 3, 1]), HeatMaterial::new(50.0)),
            body(
                "Cold",
                slab([12.0, 14.0], [4, 4, 1]),
                HeatMaterial::new(50.0),
            ),
        ],
        conditions: vec![
            act("Hot", 0, "z1", held(900.0)),
            act("Cold", 1, "z0", held(400.0)),
        ],
        enclosures: vec![closed(
            vec![radiator(0.8, &[(0, "z1")]), radiator(0.3, &[(1, "z0")])],
            all_round(20.0, 20.0),
        )],
        ..HeatModel::default()
    };
    let state = solve(&model);
    let want = between([400.0; 2], [0.8, 0.3], [900.0, 400.0]);
    let q = &state.flows.enclosures[0];
    println!(
        "on wide plates: {} against {want}, views {:?}",
        q.faces[1], state.quality.view_error
    );
    near(q.faces[1], want, 1e-6);
    near(q.faces[0], -want, 1e-6);
}

/// Three loose shields: their temperatures follow from the radiation alone.
#[test]
fn shields_between_plates() {
    let e = 0.1;
    let sheet = |z: f64| {
        body(
            "Shield",
            slab([z, z + 0.5], [3, 3, 1]),
            HeatMaterial::new(50.0),
        )
    };
    let plate = |z: f64| {
        body(
            "Plate",
            slab([z, z + 2.0], [3, 3, 1]),
            HeatMaterial::new(50.0),
        )
    };
    let model = HeatModel {
        bodies: vec![
            plate(0.0),
            sheet(7.0),
            sheet(12.0),
            sheet(17.0),
            plate(22.0),
        ],
        conditions: vec![
            act("Hot", 0, "z1", held(1200.0)),
            act("Cold", 4, "z0", held(300.0)),
        ],
        enclosures: vec![closed(
            vec![
                radiator(0.9, &[(0, "z1"), (4, "z0")]),
                radiator(
                    e,
                    &[
                        (1, "z0"),
                        (1, "z1"),
                        (2, "z0"),
                        (2, "z1"),
                        (3, "z0"),
                        (3, "z1"),
                    ],
                ),
            ],
            all_round(20.0, 20.0),
        )],
        ..HeatModel::default()
    };
    let state = solve(&model);
    let drive = STEFAN_BOLTZMANN * (1200f64.powi(4) - 300f64.powi(4));
    let ends = 1.0 / 0.9 + 1.0 / e - 1.0;
    let inner = 2.0 / e - 1.0;
    let want = 400.0 * drive / (2.0 * ends + 2.0 * inner);
    println!(
        "on shields: {} against {want} in {} rounds",
        -state.flows.conditions[1], state.iterations
    );
    near(-state.flows.conditions[1], want, 1e-3);
    near(state.flows.conditions[0], want, 1e-3);
}

#[test]
fn round_tubes_in_each_other() {
    let cells = [1, 6, 2];
    let model = HeatModel {
        bodies: vec![
            body(
                "Inner",
                tube(8.0, 10.0, 6.0, cells, true),
                HeatMaterial::new(50.0),
            ),
            body(
                "Outer",
                tube(20.0, 22.0, 6.0, [1, 8, 2], true),
                HeatMaterial::new(50.0),
            ),
        ],
        conditions: vec![
            act("Hot", 0, "x1", held(800.0)),
            act("Cold", 1, "x0", held(300.0)),
        ],
        enclosures: vec![closed(
            vec![radiator(0.6, &[(0, "x1")]), radiator(0.4, &[(1, "x0")])],
            vec![
                mirror([0.0; 3], [1.0, 0.0, 0.0]),
                mirror([0.0; 3], [0.0, 1.0, 0.0]),
                mirror([0.0; 3], [0.0, 0.0, 1.0]),
                mirror([0.0, 0.0, 6.0], [0.0, 0.0, -1.0]),
            ],
        )],
        ..HeatModel::default()
    };
    let state = solve(&model);
    let quarter = 0.5 * std::f64::consts::PI * 6.0;
    let want = between([10.0 * quarter, 20.0 * quarter], [0.6, 0.4], [800.0, 300.0]);
    let got = state.flows.enclosures[0].faces[1];
    println!(
        "on round tubes: {got} against {want}, views {:?}",
        state.quality.view_error
    );
    near(got, want, 2e-3);
}

/// An eighth of a hollow ball, in three parts.
fn eighth(inner: f64, outer: f64, n: usize) -> [kangal_field::Mesh; 3] {
    [0, 1, 2].map(|turn| {
        let mut mesh = block([inner, 0.0, 0.0], [outer, 1.0, 1.0], [1, n, n], true);
        mesh.map_nodes(|[r, a, b]| {
            let [u, v] = [a, b].map(|t| (t * std::f64::consts::FRAC_PI_4).tan());
            let l = (1.0 + u * u + v * v).sqrt();
            let mut p = [r / l, r * u / l, r * v / l];
            p.rotate_right(turn);
            p
        });
        mesh
    })
}

/// The heat of a ball in a ball goes through both of them.
#[test]
fn balls_in_each_other() {
    let (k, hot, cold) = (2.0, 1100.0, 300.0);
    let bodies = (eighth(8.0, 10.0, 3)
        .into_iter()
        .chain(eighth(16.0, 18.0, 4)))
    .map(|m| body("Part", m, HeatMaterial::new(k)));
    let on = |set: &str, first: usize| (first..first + 3).map(|b| Face::new(b, set)).collect();
    let give = |name: &str, set: &str, first, t: f64| Condition {
        name: name.into(),
        faces: on(set, first),
        action: held(t),
    };
    let grey = |e: f64, faces| Radiator {
        faces,
        emissivity: e.into(),
    };
    let model = HeatModel {
        bodies: bodies.collect(),
        conditions: vec![give("Hot", "x0", 0, hot), give("Cold", "x1", 3, cold)],
        enclosures: vec![closed(
            vec![grey(0.7, on("x1", 0)), grey(0.5, on("x0", 3))],
            [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
                .map(|n| mirror([0.0; 3], n))
                .to_vec(),
        )],
        ..HeatModel::default()
    };
    let state = solve(&model);
    // Two walls in a row with the radiation, solved for the heat.
    let part = 0.5 * std::f64::consts::PI;
    let wall = |a: f64, b: f64| (1.0 / a - 1.0 / b) / (part * k);
    let (mut low, mut high) = (0.0, (hot - cold) / (wall(8.0, 10.0) + wall(16.0, 18.0)));
    for _ in 0..100 {
        let q = 0.5 * (low + high);
        let faces = [hot - q * wall(8.0, 10.0), cold + q * wall(16.0, 18.0)];
        if between([part * 100.0, part * 256.0], [0.7, 0.5], faces) > q {
            low = q;
        } else {
            high = q;
        }
    }
    let got = state.flows.conditions[0];
    println!(
        "on balls: {got} against {low} in {} rounds, views {:?}",
        state.iterations, state.quality.view_error
    );
    near(got, low, 2e-3);
    near(-state.flows.conditions[1], low, 2e-3);
}

/// A face that sees nothing but the surroundings is one that radiates to
/// them, and the heat is counted.
#[test]
fn an_open_space() {
    let plate = || {
        body(
            "Plate",
            slab([0.0, 2.0], [3, 3, 1]),
            HeatMaterial::new(20.0),
        )
    };
    let hot = || act("Hot", 0, "z0", held(700.0));
    let by_condition = HeatModel {
        bodies: vec![plate()],
        conditions: vec![
            hot(),
            act(
                "Space",
                0,
                "z1",
                FaceAction::Radiation {
                    emissivity: 0.6.into(),
                    around: 300.0.into(),
                },
            ),
        ],
        ..HeatModel::default()
    };
    let mut open = closed(vec![radiator(0.6, &[(0, "z1")])], Vec::new());
    open.surroundings = Some(300.0.into());
    let mut by_enclosure = HeatModel {
        bodies: vec![plate()],
        conditions: vec![hot()],
        enclosures: vec![open],
        ..HeatModel::default()
    };
    let (a, b) = (solve(&by_condition), solve(&by_enclosure));
    near(b.flows.conditions[0], a.flows.conditions[0], 1e-9);
    near(
        b.flows.enclosures[0].surroundings,
        a.flows.conditions[1],
        1e-9,
    );
    by_enclosure.enclosures[0].surroundings = None;
    let e = steady(&by_enclosure, &SolveOptions::default()).expect_err("open");
    assert!(e.to_string().contains("100 %"), "{e}");
}

/// Across a narrow gap by the contact, with and without a gas.
#[test]
fn a_narrow_gap() {
    for gas in [None, Some(0.03)] {
        let model = HeatModel {
            bodies: vec![
                body("Hot", slab([0.0, 2.0], [3, 3, 1]), HeatMaterial::new(1e6)),
                body("Cold", slab([2.5, 4.5], [4, 2, 1]), HeatMaterial::new(1e6)),
            ],
            conditions: vec![
                act("Hot", 0, "z0", held(1000.0)),
                act("Cold", 1, "z1", held(500.0)),
            ],
            contacts: vec![contact(
                Face::new(0, "z1"),
                Face::new(1, "z0"),
                Pass::Radiating {
                    emissivity: [0.8.into(), 0.5.into()],
                    filling: gas.map(Curve::constant),
                    width: None,
                },
            )],
            ..HeatModel::default()
        };
        let state = solve(&model);
        let light = between([400.0; 2], [0.8, 0.5], [1000.0, 500.0]);
        let want = light + gas.map_or(0.0, |k| 400.0 * k / 0.5 * 500.0);
        println!(
            "on a gap: {} in {} rounds",
            state.flows.contacts[0].heat, state.iterations
        );
        near(state.flows.contacts[0].heat, want, 1e-4);
    }
}

/// Two loose plates come to one temperature and keep all their heat.
#[test]
fn plates_that_even_out() {
    let steel = || HeatMaterial::new(50.0).with_capacity(3.6);
    let model = HeatModel {
        bodies: vec![
            body("Hot", slab([0.0, 2.0], [2, 2, 1]), steel()),
            body("Cold", slab([12.0, 16.0], [2, 2, 1]), steel()),
        ],
        enclosures: vec![closed(
            vec![radiator(0.9, &[(0, "z1")]), radiator(0.9, &[(1, "z0")])],
            all_round(20.0, 20.0),
        )],
        ..HeatModel::default()
    };
    let start = [1200.0, 300.0];
    let temperatures = (model.bodies.iter().zip(start))
        .map(|(b, t)| vec![t; b.mesh.nodes.len()])
        .collect();
    let mut time = span(4000.0, 0.0);
    time.start = Start::Given(temperatures);
    let h = run(&model, &time);
    let last = &h.steps[h.steps.len() - 1];
    println!(
        "on two plates: {:.3} to {:.3} K in {} steps",
        last.lowest,
        last.highest,
        h.steps.len()
    );
    near(last.lowest, 600.0, 2e-3);
    near(last.highest, 600.0, 2e-3);
    assert!(h.enclosures[0].faces[0] < 0.0);
    near(h.enclosures[0].faces[1], 400.0 * 4.0 * 3.6 * 300.0, 5e-3);
}
