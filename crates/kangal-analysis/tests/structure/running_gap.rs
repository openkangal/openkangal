// SPDX-License-Identifier: AGPL-3.0-or-later
//! The gap between a turning ring and a warm one around it, against closed
//! forms (docs/design/running-gap.md).

use crate::parts::*;
use glam::DVec3;
use kangal_analysis::gap::{GapWatch, TurningLine};
use kangal_analysis::structure::*;
use kangal_analysis::Meshed;

const DOWN: [f64; 3] = [0.0, 0.0, -1.0];
/// As `body` has them: kg/m³, 1/K.
const DENSITY: f64 = 7850.0;
const EXPANSION: f64 = 1.2e-5;
const INNER: [f64; 2] = [27.0, 30.0];
const OUTER: [f64; 2] = [30.2, 36.0];

fn least(all: &[f64]) -> f64 {
    all.iter().copied().fold(f64::INFINITY, f64::min)
}

#[test]
fn a_ring_turns_in_a_warm_housing() {
    let solids = [
        ring(INNER[0], INNER[1], 0.0, 4.0),
        ring(OUTER[0], OUTER[1], 0.0, 4.0),
    ];
    let mut s = Structure {
        bodies: vec![
            body("Rotor", &solids[0], STEEL, 2.0),
            body("Housing", &solids[1], STEEL, 3.0),
        ],
        ..Structure::default()
    };
    // They may grow, not turn or rise.
    let beds = vec![
        flat(&s, 0, [28.5, 0.0, 0.0], DOWN),
        flat(&s, 1, [33.0, 0.0, 0.0], DOWN),
    ];
    s.restraints = vec![
        hold(no_turning(), beds.clone()),
        hold(kangal_analysis::Hold::Slide, beds),
    ];
    let made = watched(|w| mesh_structure(&s, w)).unwrap();
    let on: Vec<&Meshed> = made.iter().collect();
    let line = TurningLine {
        point: DVec3::ZERO,
        along: DVec3::Z,
    };
    let (own, other) = (round(&s, 0, INNER[1]), round(&s, 1, OUTER[0]));
    let gap = GapWatch::new(&s, &on, &own, &other, line).unwrap();
    let still = vec![DVec3::ZERO; made.iter().map(Meshed::nodes).sum()];
    let drawn = least(&gap.at(&still, 0.0));
    assert!((drawn - 0.2).abs() < 1e-6, "{drawn}");

    let speed = 3000.0;
    let warm = 100.0;
    let turning = Load::Turning {
        bodies: vec![0],
        point: DVec3::ZERO,
        direction: DVec3::Z,
        speed,
    };
    let heat = Load::Heat {
        rise: warm,
        bodies: vec![1],
    };
    let solve = |loads: &[Load]| watched(|w| compute_structure_on(&s, &on, loads, w)).unwrap();
    // The outside of a flat ring that turns.
    let [a, b] = INNER;
    let pull = DENSITY * 1e-12 * speed * speed;
    let turns = pull * b / (4.0 * STEEL.young) * (0.7 * b * b + 3.3 * a * a);
    let grows = EXPANSION * warm * OUTER[0];
    let closed = |loads: &[Load]| {
        let r = solve(loads);
        drawn - least(&gap.at(&r.field.displacement, 0.0))
    };
    near("a ring that turns", closed(&[turning.clone()]), turns, 0.02);
    near(
        "a housing that warms",
        -closed(&[heat.clone()]),
        grows,
        0.01,
    );
    near(
        "both together",
        -closed(&[turning, heat]),
        grows - turns,
        0.02,
    );
}
