// SPDX-License-Identifier: AGPL-3.0-or-later
//! Heat between bodies whose meshes do not match, and along bolts.

mod common;

use common::*;
use kangal_heat::hand::{through, Shell, Side};
use kangal_heat::*;

/// Two bars end to end, 20 and 30 mm long, with other meshes; hot at one end
/// and cold at the other.
fn bars(pass: Pass, apart: f64, kinds: [bool; 2]) -> HeatModel<'static> {
    let first = block([0.0; 3], [20.0, 10.0, 10.0], [3, 2, 3], kinds[0]);
    let second = block(
        [20.0 + apart, 0.0, 0.0],
        [50.0 + apart, 10.0, 10.0],
        [4, 3, 2],
        kinds[1],
    );
    HeatModel {
        bodies: vec![
            body("Copper", first, HeatMaterial::new(380.0)),
            body("Steel", second, HeatMaterial::new(16.0)),
        ],
        conditions: vec![
            act("Hot", 0, "x0", held(500.0)),
            act("Cold", 1, "x1", held(300.0)),
        ],
        contacts: vec![contact(Face::new(0, "x1"), Face::new(1, "x0"), pass)],
        ..HeatModel::default()
    }
}

/// K·mm²/mW of the two bars alone.
const BARS: f64 = 20.0 / 380.0 + 30.0 / 16.0;

#[test]
fn bars_with_and_without_a_resistance_between_them() {
    for kinds in [[true, true], [false, false], [false, true]] {
        for (pass, own) in [
            (Pass::Perfect, 0.0),
            (Pass::Conductance(2.0), 0.5),
            (Pass::Conductance(1e-3), 1000.0),
            (Pass::Conductance(1e6), 1e-6),
        ] {
            let state = solve(&bars(pass, 0.0, kinds));
            let q = 200.0 / (BARS + own);
            let c = state.flows.contacts[0];
            near(c.heat, 100.0 * q, 1e-9);
            near(c.area, 100.0, 1e-9);
            assert!((c.drop - q * own).abs() < 1e-7 * 200.0, "{}", c.drop);
            for q_at in state.flux.iter().flatten() {
                near(q_at[0], q, 1e-6);
            }
        }
    }
}

#[test]
fn a_gap_filled_with_air() {
    let gap = |width, added| Pass::Gap {
        filling: Curve::air(),
        width,
        added,
    };
    let state = solve(&bars(gap(None, 0.01), 0.04, [true; 2]));
    let c = state.flows.contacts[0];
    // The air is as warm as the mean of the two faces.
    let [hot, cold] = [(0, "x1"), (1, "x0")].map(|(b, set)| {
        let model = bars(Pass::Perfect, 0.04, [true; 2]);
        on_face(&model.bodies[b].mesh, set, &state.temperature[b]).0
    });
    near(hot - cold, c.drop, 1e-9);
    near(
        c.heat,
        100.0 * Curve::air().at(0.5 * (hot + cold)) / 0.05 * c.drop,
        1e-6,
    );
    near(
        c.heat,
        100.0 * 200.0 / (BARS + c.drop * 100.0 / c.heat),
        1e-6,
    );

    let refused = |m: &HeatModel| steady(m, &SolveOptions::default()).expect_err("refused");
    assert_eq!(
        refused(&bars(gap(None, 0.0), 0.0, [true; 2])),
        HeatError::NoWidth("Contact.1".into())
    );
    assert_eq!(
        refused(&bars(Pass::Perfect, 15.0, [true; 2])),
        HeatError::Apart("Contact.1".into())
    );
}

#[test]
fn a_sleeve_on_a_tube() {
    // Round faces with other divisions around: the common face is neither.
    let sizes = |inner, outer| Shell::Cylinder {
        inner,
        outer,
        length: 10.0,
    };
    let model = HeatModel {
        bodies: vec![
            body(
                "Tube",
                tube(20.0, 30.0, 10.0, [3, 6, 2], true),
                HeatMaterial::new(50.0),
            ),
            body(
                "Sleeve",
                tube(30.0, 45.0, 10.0, [3, 8, 1], true),
                HeatMaterial::new(0.3),
            ),
        ],
        conditions: vec![
            act("Hot", 0, "x0", held(420.0)),
            act("Air", 1, "x1", fluid(0.01, 293.0)),
        ],
        contacts: vec![contact(
            Face::new(0, "x1"),
            Face::new(1, "x0"),
            Pass::Perfect,
        )],
        ..HeatModel::default()
    };
    let inner = sizes(20.0, 30.0).resistance(50.0);
    // The tube as a resistance before the sleeve.
    let before = Side::Fluid {
        film: 1.0 / (inner * sizes(30.0, 45.0).areas()[0]),
        around: 420.0,
    };
    let after = Side::Fluid {
        film: 0.01,
        around: 293.0,
    };
    let by_hand = through(sizes(30.0, 45.0), 0.3, [before, after]);
    let state = solve(&model);
    let heat = state.flows.contacts[0].heat;
    println!("{} against {}", 4.0 * heat, by_hand.heat);
    near(4.0 * heat, by_hand.heat, 1e-3);
    near(
        state.flows.contacts[0].area,
        0.25 * sizes(30.0, 45.0).areas()[0],
        5e-3,
    );
    // The heat that reaches the sleeve leaves it.
    near(state.flows.conditions[1], -heat, 1e-8);
}

/// Two plates one above the other; the upper covers part of the lower.
#[test]
fn a_plate_that_covers_part_of_another() {
    // The heat is exact on every mesh. The mean drop is not: the heat
    // crosses unevenly, and only a fine mesh has the drop that belongs to
    // it at every place.
    let miss = [1, 2].map(partly_covered);
    println!("on the covered plate the drop misses by {miss:?}");
    assert!(miss[0] < 1e-3 && miss[1] < 0.5 * miss[0], "{miss:?}");
}

/// The share by which the mean drop misses the one of the mean heat.
fn partly_covered(fine: usize) -> f64 {
    let lower = [6, 4, 1].map(|n| n * fine);
    let upper = [7, 3, 1].map(|n| n * fine);
    let lower = block([0.0; 3], [60.0, 40.0, 5.0], lower, true);
    let upper = block([25.0, 7.0, 5.0], [85.0, 31.0, 9.0], upper, true);
    let model = HeatModel {
        bodies: vec![
            body("Lower", lower, HeatMaterial::new(200.0)),
            body("Upper", upper, HeatMaterial::new(100.0)),
        ],
        conditions: vec![
            act("Hot", 0, "x0", FaceAction::Flow(3000.0.into())),
            act("Air", 1, "x1", fluid(0.5, 300.0)),
        ],
        contacts: vec![contact(
            Face::new(0, "z1"),
            Face::new(1, "z0"),
            Pass::Conductance(0.5),
        )],
        ..HeatModel::default()
    };
    let state = solve(&model);
    let c = state.flows.contacts[0];
    near(c.area, 35.0 * 24.0, 1e-9);
    near(c.heat, 3000.0, 1e-8);
    assert!(
        matches!(state.notes[0], Note::PartlyCovered { part, .. } if (part - 35.0 / 60.0).abs() < 1e-9)
    );
    let drop = 3000.0 / (0.5 * 35.0 * 24.0);
    (c.drop - drop).abs() / drop
}

#[test]
fn a_bolt_between_two_plates_that_do_not_touch() {
    let plate = |z: f64| block([0.0, 0.0, z], [40.0, 40.0, z + 8.0], [5, 5, 1], true);
    let end = |body, set: &str, z| RodEnd {
        faces: vec![Face::new(body, set)],
        zone: Some(Zone {
            point: [20.0, 20.0, z],
            axis: [0.0, 0.0, 1.0],
            radius: 8.0,
            reach: 1.0,
        }),
        conductance: 5.0,
    };
    let mut model = HeatModel {
        bodies: vec![
            body("Lower", plate(0.0), HeatMaterial::new(1e6)),
            body("Upper", plate(20.0), HeatMaterial::new(1e6)),
        ],
        conditions: vec![
            act("Hot", 0, "z0", held(400.0)),
            act("Cold", 1, "z1", held(300.0)),
        ],
        rods: vec![Rod {
            name: "Bolt.1".into(),
            ends: [end(0, "z0", 0.0), end(1, "z1", 28.0)],
            conductivity: 45.0,
            section: 78.5,
            length: 28.0,
            capacity: 0.0,
        }],
        ..HeatModel::default()
    };
    let state = solve(&model);
    let ring = std::f64::consts::PI * 64.0;
    let q = 100.0 / (28.0 / (45.0 * 78.5) + 2.0 / (5.0 * ring));
    println!("bolt {} against {q}", state.flows.rods[0]);
    // The ring is cut out of the mesh within a few percent of its area.
    near(state.flows.rods[0], q, 0.01);
    near(
        state.rods[0][0] - state.rods[0][1],
        state.flows.rods[0] * 28.0 / (45.0 * 78.5),
        1e-9,
    );
    // Without the bolt nothing holds the upper plate alone.
    model.conditions.pop();
    solve(&model);
    model.rods.clear();
    let e = steady(&model, &SolveOptions::default()).expect_err("no level");
    assert_eq!(e, HeatError::NoLevel(vec!["Upper".into()]));
}
