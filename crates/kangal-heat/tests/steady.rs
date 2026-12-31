// SPDX-License-Identifier: AGPL-3.0-or-later
//! Steady states against closed forms and published benchmarks.

mod common;

use common::*;
use kangal_heat::hand::{through, Fin, Shell, Side};
use kangal_heat::*;

#[test]
fn a_wall_between_two_fluids() {
    let sides = [(0.2, 900.0), (0.03, 300.0)];
    let by_hand = through(
        Shell::Wall {
            thickness: 40.0,
            area: 600.0,
        },
        15.0,
        sides.map(|(film, around)| Side::Fluid { film, around }),
    );
    for parabolic in [false, true] {
        let mesh = block([0.0; 3], [40.0, 20.0, 30.0], [4, 2, 3], parabolic);
        let model = HeatModel {
            bodies: vec![body("Wall", mesh, HeatMaterial::new(15.0))],
            conditions: vec![
                act("Gas", 0, "x0", fluid(0.2, 900.0)),
                act("Air", 0, "x1", fluid(0.03, 300.0)),
            ],
            ..HeatModel::default()
        };
        let state = solve(&model);
        near(state.flows.conditions[0], by_hand.heat, 1e-9);
        near(state.flows.conditions[1], -by_hand.heat, 1e-9);
        for (set, t) in ["x0", "x1"].iter().zip(by_hand.surfaces) {
            let (mean, off) = on_face(&model.bodies[0].mesh, set, &state.temperature[0]);
            near(mean, t, 1e-10);
            assert!(off < 1e-7);
        }
        for q in &state.flux[0] {
            near(q[0], by_hand.heat / 600.0, 1e-8);
        }
        assert_eq!(state.quality.verdict(), Verdict::Good);
        assert!(state.quality.flux_error < 1e-6);
    }
}

fn shell_heat(shell: Shell, mesh: kangal_field::Mesh, part: f64) -> [f64; 3] {
    let sides = [(0.5, 700.0), (0.05, 293.0)];
    let by_hand = through(
        shell,
        20.0,
        sides.map(|(film, around)| Side::Fluid { film, around }),
    );
    let model = HeatModel {
        bodies: vec![body("Shell", mesh, HeatMaterial::new(20.0))],
        conditions: vec![
            act("Gas", 0, "x0", fluid(0.5, 700.0)),
            act("Air", 0, "x1", fluid(0.05, 293.0)),
        ],
        ..HeatModel::default()
    };
    let state = solve(&model);
    let over = |t: f64, exact: f64| (t - exact).abs() / (700.0 - 293.0);
    let surface = |set| on_face(&model.bodies[0].mesh, set, &state.temperature[0]).0;
    [
        (state.flows.conditions[0] - part * by_hand.heat).abs() / (part * by_hand.heat),
        over(surface("x0"), by_hand.surfaces[0]),
        over(surface("x1"), by_hand.surfaces[1]),
    ]
}

#[test]
fn a_tube_and_a_hollow_ball_between_two_fluids() {
    let tube_of = |n: usize, parabolic| {
        let shell = Shell::Cylinder {
            inner: 20.0,
            outer: 50.0,
            length: 10.0,
        };
        shell_heat(
            shell,
            tube(20.0, 50.0, 10.0, [n, 2 * n, 1], parabolic),
            0.25,
        )
    };
    let ball_of = |n: usize, parabolic| {
        let sizes = Shell::Sphere {
            inner: 20.0,
            outer: 50.0,
        };
        shell_heat(
            sizes,
            shell(20.0, 50.0, [n, 2 * n, 2 * n], parabolic),
            1.0 / 6.0,
        )
    };
    for (name, [coarse, fine, linear]) in [
        (
            "tube",
            [tube_of(2, true), tube_of(4, true), tube_of(8, false)],
        ),
        (
            "ball",
            [ball_of(2, true), ball_of(4, true), ball_of(6, false)],
        ),
    ] {
        println!("{name}: {coarse:.5?} {fine:.5?} linear {linear:.5?}");
        assert!(fine.iter().all(|e| *e < 5e-4));
        assert!(linear.iter().all(|e| *e < 0.02));
        // At least of order three in the element size.
        assert!(fine[0] < coarse[0] / 8.0);
    }
}

#[test]
fn a_fin_cooled_all_around() {
    let fin = Fin {
        length: 60.0,
        section: 8.0,
        outline: 12.0,
        conductivity: 180.0,
        film: 0.06,
        root: 370.0,
        around: 295.0,
    };
    let by_hand = hand::fin(&fin);
    let mesh = block([0.0; 3], [60.0, 4.0, 2.0], [20, 2, 1], true);
    let mut air = act("Air", 0, "x1", fluid(0.06, 295.0));
    for set in ["y0", "y1", "z0", "z1"] {
        air.faces.push(Face::new(0, set));
    }
    let model = HeatModel {
        bodies: vec![body("Fin", mesh, HeatMaterial::new(180.0))],
        conditions: vec![act("Root", 0, "x0", held(370.0)), air],
        ..HeatModel::default()
    };
    let state = solve(&model);
    near(state.flows.conditions[0], by_hand.heat, 2e-3);
    let tip = on_face(&model.bodies[0].mesh, "x1", &state.temperature[0]).0;
    near(tip - 295.0, by_hand.tip - 295.0, 2e-3);
}

/// NAFEMS T4: 18.25 °C at a point of the cooled edge.
#[test]
fn a_plate_cooled_on_two_edges() {
    let mesh = block([0.0; 3], [600.0, 1000.0, 50.0], [9, 15, 1], true);
    let mut air = act("Air", 0, "x1", fluid(0.75, ZERO_CELSIUS));
    air.faces.push(Face::new(0, "y1"));
    let model = HeatModel {
        bodies: vec![body("Plate", mesh, HeatMaterial::new(52.0))],
        conditions: vec![air, act("Hot", 0, "y0", held(ZERO_CELSIUS + 100.0))],
        ..HeatModel::default()
    };
    let state = solve(&model);
    let t = at(
        &model.bodies[0].mesh,
        &state.temperature[0],
        [600.0, 200.0, 0.0],
    ) - ZERO_CELSIUS;
    println!("18.25 °C: {t}");
    near(t, 18.25, 0.005);
}

/// NAFEMS T2: 927.0 K at the radiating end of a bar.
#[test]
fn a_bar_that_radiates() {
    let mesh = block([0.0; 3], [100.0, 20.0, 20.0], [5, 1, 1], true);
    let radiation = FaceAction::Radiation {
        emissivity: 0.98.into(),
        around: 300.0.into(),
    };
    let model = HeatModel {
        bodies: vec![body("Bar", mesh, HeatMaterial::new(55.6))],
        conditions: vec![
            act("Hot", 0, "x0", held(1000.0)),
            act("Surroundings", 0, "x1", radiation),
        ],
        ..HeatModel::default()
    };
    let state = solve(&model);
    let t = on_face(&model.bodies[0].mesh, "x1", &state.temperature[0]).0;
    println!("927.0 K: {t} after {} rounds", state.iterations);
    near(t, 927.0, 5e-4);
    assert!(state.iterations < 10);
}

#[test]
fn conductivity_that_follows_the_temperature() {
    // k rises from 10 at 300 K to 40 at 900 K: the flux is that of the mean.
    let k = Curve::new(vec![[300.0, 10.0], [900.0, 40.0]]).expect("a curve");
    let mesh = block([0.0; 3], [30.0, 5.0, 5.0], [12, 1, 1], true);
    let model = HeatModel {
        bodies: vec![body(
            "Wall",
            mesh,
            HeatMaterial {
                conductivity: Conductivity::Same(k),
                capacity: None,
            },
        )],
        conditions: vec![
            act("Hot", 0, "x0", held(900.0)),
            act("Cold", 0, "x1", held(300.0)),
        ],
        ..HeatModel::default()
    };
    let state = solve(&model);
    println!("{} rounds", state.iterations);
    near(state.flows.conditions[0], 25.0 * 600.0 / 30.0 * 25.0, 1e-4);
    // In the middle 10 u + u²/40 is half of its end value; u over 300 K.
    let u = -200.0 + (200f64 * 200.0 + 40.0 * 7500.0).sqrt();
    let t = at(
        &model.bodies[0].mesh,
        &state.temperature[0],
        [15.0, 0.0, 0.0],
    );
    near(t, 300.0 + u, 1e-4);
    // Beyond the curve the user is told.
    let mut hotter = model.clone();
    hotter.conditions[0].action = held(1000.0);
    assert!(matches!(
        solve(&hotter).notes.as_slice(),
        [Note::OutsideMaterial { .. }]
    ));
}

#[test]
fn heat_runs_aside_in_a_material_with_directions() {
    // Fibres 30° to x: far from the ends of a wide plate the slope is along
    // x only, but the heat is not.
    let (s, c) = (0.5, 0.75f64.sqrt());
    let conductivity = Conductivity::Along {
        axes: [[c, s, 0.0], [-s, c, 0.0], [0.0, 0.0, 1.0]],
        values: [40.0.into(), 4.0.into(), 1.0.into()],
    };
    let mesh = block([0.0, -40.0, 0.0], [10.0, 40.0, 2.0], [4, 16, 1], true);
    let model = HeatModel {
        bodies: vec![body(
            "Plate",
            mesh,
            HeatMaterial {
                conductivity,
                capacity: None,
            },
        )],
        conditions: vec![
            act("Hot", 0, "x0", held(400.0)),
            act("Cold", 0, "x1", held(300.0)),
        ],
        ..HeatModel::default()
    };
    let state = solve(&model);
    let q = |k: usize| {
        let of: Vec<f64> = state.flux[0].iter().map(|q| q[k]).collect();
        at(&model.bodies[0].mesh, &of, [5.0, 0.0, 0.0])
    };
    near(q(0), (40.0 * c * c + 4.0 * s * s) * 10.0, 1e-3);
    near(q(1), 36.0 * s * c * 10.0, 1e-3);
}

/// A tube wound round its axis carries heat through its wall by its
/// conductivity across the winding alone, however well it conducts round it;
/// also where that follows the temperature.
#[test]
fn heat_through_a_wound_tube() {
    let shell = Shell::Cylinder {
        inner: 20.0,
        outer: 50.0,
        length: 10.0,
    };
    let sides = [(0.5, 700.0), (0.05, 293.0)];
    let by_hand = through(
        shell,
        2.0,
        sides.map(|(film, around)| Side::Fluid { film, around }),
    );
    let as_constant: Curve = 2.0.into();
    let as_curve = Curve::new(vec![[200.0, 2.0], [900.0, 2.0]]).unwrap();
    for across in [as_constant, as_curve] {
        // Fibres round it, along it at right angles to them, then outwards.
        let conductivity = Conductivity::Round {
            point: [0.0; 3],
            direction: [0.0, 0.0, 3.0],
            turn: [[0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]],
            values: [60.0.into(), 9.0.into(), across],
        };
        let material = HeatMaterial {
            conductivity,
            capacity: None,
        };
        let model = HeatModel {
            bodies: vec![body(
                "Tube",
                tube(20.0, 50.0, 10.0, [4, 8, 1], true),
                material,
            )],
            conditions: vec![
                act("Gas", 0, "x0", fluid(0.5, 700.0)),
                act("Air", 0, "x1", fluid(0.05, 293.0)),
            ],
            ..HeatModel::default()
        };
        let state = solve(&model);
        near(state.flows.conditions[0], 0.25 * by_hand.heat, 2e-3);
        let surface = |set| on_face(&model.bodies[0].mesh, set, &state.temperature[0]).0;
        near(surface("x0"), by_hand.surfaces[0], 2e-3);
        near(surface("x1"), by_hand.surfaces[1], 2e-3);
    }
}

#[test]
fn heat_made_inside_and_heat_taken_out() {
    let mesh = block([0.0; 3], [20.0, 10.0, 10.0], [4, 2, 2], true);
    let mut model = HeatModel {
        bodies: vec![body("Coil", mesh, HeatMaterial::new(5.0))],
        conditions: vec![
            act("Cold", 0, "x1", held(300.0)),
            act("Taken", 0, "x0", FaceAction::Flow((-50.0).into())),
        ],
        sources: vec![HeatSource {
            name: "Loss".into(),
            bodies: vec![0],
            strength: Strength::Total(2000.0.into()),
        }],
        ..HeatModel::default()
    };
    let state = solve(&model);
    // q = 1 mW/mm³ over 20 mm, less the 0.5 mW/mm² taken out.
    let t = on_face(&model.bodies[0].mesh, "x0", &state.temperature[0]).0;
    near(t - 300.0, 400.0 / 10.0 - 0.5 * 20.0 / 5.0, 1e-9);
    near(state.flows.conditions[0], -1950.0, 1e-9);
    near(state.flows.conditions[1], -50.0, 1e-12);
    near(state.flows.sources[0], 2000.0, 1e-12);
    // The same as a flux and a strength per volume.
    model.conditions[1].action = FaceAction::Flux((-0.5).into());
    model.sources[0].strength = Strength::PerVolume(1.0.into());
    near(solve(&model).flows.conditions[0], -1950.0, 1e-9);
}

#[test]
fn what_has_no_answer_is_refused() {
    let mesh = block([0.0; 3], [10.0; 3], [1, 1, 1], true);
    let one = |conditions| HeatModel {
        bodies: vec![body("Block", mesh.clone(), HeatMaterial::new(50.0))],
        conditions,
        ..HeatModel::default()
    };
    let refused = |m: &HeatModel| steady(m, &SolveOptions::default()).expect_err("no answer");
    let flux = |q: f64| act("Flux", 0, "x0", FaceAction::Flux(q.into()));
    assert_eq!(
        refused(&one(vec![flux(1.0)])),
        HeatError::NoLevel(vec!["Block".into()])
    );
    let cooled = one(vec![flux(-200.0), act("Air", 0, "x1", fluid(0.1, 300.0))]);
    assert!(refused(&cooled).to_string().contains("absolute zero"));
    let below = refused(&one(vec![act("Cold", 0, "x0", held(-20.0))]));
    assert_eq!(below.to_string(), "Cold: its temperature cannot be used");
    let gone = refused(&one(vec![act("Hot", 0, "top", held(300.0))]));
    assert_eq!(
        gone.to_string(),
        "Hot: the face top of Block does not exist"
    );
    let stop = SolveOptions {
        stopped: &|| true,
        ..SolveOptions::default()
    };
    let warm = one(vec![act("Hot", 0, "x0", held(300.0))]);
    assert_eq!(steady(&warm, &stop).err(), Some(HeatError::Stopped));
}

#[test]
fn a_node_with_two_temperatures_takes_the_later() {
    let mesh = block([0.0; 3], [10.0; 3], [2, 2, 2], true);
    let model = HeatModel {
        bodies: vec![body("Block", mesh, HeatMaterial::new(50.0))],
        conditions: vec![
            act("Hot", 0, "x0", held(400.0)),
            act("Cold", 0, "y0", held(300.0)),
        ],
        ..HeatModel::default()
    };
    let state = solve(&model);
    let t = at(&model.bodies[0].mesh, &state.temperature[0], [0.0; 3]);
    assert_eq!(t, 300.0);
    assert!(matches!(state.notes[0], Note::TwoTemperatures { .. }));
}

#[test]
fn an_even_temperature_is_in_order() {
    let mesh = block([0.0; 3], [10.0; 3], [2, 2, 2], true);
    let model = HeatModel {
        bodies: vec![body("Block", mesh, HeatMaterial::new(50.0))],
        conditions: vec![
            act("One", 0, "x0", fluid(0.1, 333.0)),
            act("Two", 0, "x1", held(333.0)),
        ],
        ..HeatModel::default()
    };
    let q = solve(&model).quality;
    assert_eq!((q.verdict(), q.flux_error), (Verdict::Good, 0.0));
}

/// Coefficient and fluid temperature that differ all over the skin, chosen
/// so that `T = 400 + 0.005 (x² - y²) + 0.02 x z`, which conducts without a
/// source, is the answer: every parabolic mesh has it exactly.
#[test]
fn convection_that_differs_from_place_to_place() {
    const K: f64 = 15.0;
    fn exact(p: [f64; 3]) -> f64 {
        400.0 + 0.005 * (p[0] * p[0] - p[1] * p[1]) + 0.02 * p[0] * p[2]
    }
    let sets = ["x0", "x1", "y0", "y1", "z0", "z1"];
    let film = |p: [f64; 3]| 0.05 + 0.01 * p[1] + 0.002 * p[0] * p[2];
    let field = FilmField::new(move |face, p| {
        let slope = [0.01 * p[0] + 0.02 * p[2], -0.01 * p[1], 0.02 * p[0]][face / 2];
        let out = if face % 2 == 0 { -slope } else { slope };
        Some([film(p), exact(p) + K * out / film(p)])
    });
    let mut model = HeatModel {
        bodies: vec![body(
            "Block",
            block([0.0; 3], [20.0, 12.0, 10.0], [4, 3, 2], true),
            HeatMaterial::new(K),
        )],
        conditions: vec![Condition {
            name: "Flow".into(),
            faces: sets.iter().map(|s| Face::new(0, *s)).collect(),
            action: FaceAction::ConvectionBy(field),
        }],
        ..HeatModel::default()
    };
    let state = solve(&model);
    let nodes = model.bodies[0].mesh.nodes.iter();
    let off = nodes
        .zip(&state.temperature[0])
        .map(|(p, t)| (t - exact(*p)).abs());
    let off = off.fold(0.0, f64::max);
    println!("on a varying film: off by {off:.2e} K");
    assert!(off < 1e-7, "{off}");
    assert!(state.flows.balance().error < 1e-8);

    // A field without exchange sets no level, one with a gap is refused.
    model.conditions[0].action =
        FaceAction::ConvectionBy(FilmField::new(|_, _| Some([0.0, 300.0])));
    let options = SolveOptions::default();
    assert!(matches!(
        steady(&model, &options),
        Err(HeatError::NoLevel(_))
    ));
    model.conditions[0].action = FaceAction::ConvectionBy(FilmField::new(|face, _| {
        (face != 3).then_some([0.1, 300.0])
    }));
    let refused = steady(&model, &options).expect_err("a gap");
    assert_eq!(
        refused.to_string(),
        "Flow: there is no film coefficient for the face y1 of Block"
    );
}

/// Heat given at the nodes adds up to what goes out, and where all of it is
/// at one end the other stays as cold as the air.
#[test]
fn heat_that_is_not_even() {
    let mesh = block([0.0; 3], [100.0, 10.0, 10.0], [10, 1, 1], true);
    let near_end = |p: &[f64; 3]| f64::from(p[0] < 1e-9);
    let count: f64 = mesh.nodes.iter().map(near_end).sum();
    let own = mesh.nodes.iter().map(|p| near_end(p) * 800.0 / count);
    let own: Vec<f64> = own.collect();
    let short = vec![own[1..].to_vec()];
    let mut model = HeatModel {
        bodies: vec![body("Bar", mesh, HeatMaterial::new(40.0))],
        conditions: vec![act("Cold", 0, "x1", held(300.0))],
        sources: vec![HeatSource {
            name: "Losses".into(),
            bodies: vec![0],
            strength: Strength::AtNodes(vec![own]),
        }],
        ..HeatModel::default()
    };
    let state = solve(&model);
    near(state.flows.sources[0], 800.0, 1e-12);
    near(state.flows.conditions[0], -800.0, 1e-9);
    // Q L / (k A) in the mean of the warm end.
    let (warm, _) = on_face(&model.bodies[0].mesh, "x0", &state.temperature[0]);
    assert!(
        warm > 300.0 + 0.9 * 800.0 * 100.0 / (40.0 * 100.0),
        "{warm}"
    );
    model.sources[0].strength = Strength::AtNodes(short);
    assert!(kangal_heat::steady(&model, &SolveOptions::default()).is_err());
}
