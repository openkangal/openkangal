// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of glue at one node and between two blocks. Design:
//! `docs/design/mesh-connections.md`, "Glue".

use super::*;
use crate::coupling::test_parts::{block, SOFT};
use crate::coupling::{Contact, ContactLaw, FaceRef, Model, ModelSolution};
use crate::Problem;

const GLUE: Glue = Glue {
    stiffness: [200.0, 80.0],
    strength: [4.0, 6.0],
    toughness: None,
    mix: None,
    friction: 0.0,
};

/// The work done on a layer that is drawn apart until it is gone is its
/// toughness, for pull, for shear, and for both together by their parts.
#[test]
fn a_tough_layer_takes_its_work() {
    let glue = Glue {
        toughness: Some([0.5, 1.5]),
        ..GLUE
    };
    for way in [[1.0, 0.0], [0.0, 1.0], [0.6, 0.8]] {
        let (mut work, mut bond) = ([0.0; 2], Bond::new(glue));
        let (steps, end) = (200_000, 0.8);
        let mut before = [0.0; 2];
        for i in 1..=steps {
            let part = end * f64::from(i) / f64::from(steps);
            let (apart, slip) = (way[0] * part, [way[1] * part, 0.0]);
            bond.gone = bond.gone.max(glue.gone(-apart, slip));
            let r = bond.respond(-apart, slip);
            let now = [-r.pressure, r.friction[0]];
            for k in 0..2 {
                let step = way[k] * end / f64::from(steps);
                work[k] += 0.5 * (before[k] + now[k]) * step;
            }
            before = now;
        }
        assert_eq!(bond.gone, 1.0);
        let used = work[0] / 0.5 + work[1] / 1.5;
        assert!((used - 1.0).abs() < 1e-3, "{way:?}: {used}");
    }
}

/// The data of a carbon ply in a tough resin, NASA/TM-2002-211737, by hand: where it
/// begins to give way, where nothing holds, and the work in between.
#[test]
fn mixed_work_follows_the_curve_of_its_tests() {
    let glue = Glue {
        stiffness: [1e6; 2],
        strength: [80.0, 100.0],
        toughness: Some([0.969, 1.719]),
        mix: Some(2.284),
        friction: 0.0,
    };
    for (ratio, start, end, work) in [
        (1.0, 8.834522e-5, 0.02542290, 1.122996),
        (2.0, 9.480909e-5, 0.02994491, 1.419525),
    ] {
        let whole = f64::hypot(1.0, ratio);
        let at = |way: f64| (-way / whole, [ratio * way / whole, 0.0]);
        let gone = |way: f64| {
            let (o, g) = at(way);
            glue.gone(o, g)
        };
        let used = glue.used(at(start).0, at(start).1);
        assert!((used - 1.0).abs() < 1e-6, "{used}");
        assert_eq!(gone(0.999 * start), 0.0);
        assert!(gone(0.999 * end) < 1.0 && gone(1.001 * end) == 1.0);
        // A triangle: up to the stress at the start, and down to nothing.
        assert!((0.5 * 1e6 * start * end / work - 1.0).abs() < 1e-5);
    }
}

/// Two blocks 6 x 6 glued on each other; the upper one is pulled up by
/// `rise` at its top.
fn stack(glue: Glue, rise: f64) -> ModelSolution {
    let mut model = Model::default();
    let lower = block([0.0; 3], [6.0, 6.0, 3.0], [3, 3, 2], true);
    let mut problem = Problem::new(SOFT);
    problem.restrain_set(&lower, "z0", [true; 3], 0.0).unwrap();
    model.body("Lower", lower, problem);
    let upper = block([0.0, 0.0, 3.0], [6.0, 6.0, 5.0], [2, 2, 1], true);
    let mut problem = Problem::new(SOFT);
    problem
        .restrain_set(&upper, "z1", [false, false, true], rise)
        .unwrap();
    for (dof, axes) in [(0, "x0"), (1, "y0")] {
        let held = [dof == 0, dof == 1, false];
        problem.restrain_set(&upper, axes, held, 0.0).unwrap();
    }
    model.body("Upper", upper, problem);
    let faces = [FaceRef::new(0, "z1"), FaceRef::new(1, "z0")];
    let [first, second] = faces;
    model
        .contacts
        .push(Contact::new("Glue", first, second, ContactLaw::Glued(glue)));
    model.solve().unwrap()
}

/// Below its strength the layer is elastic and pulls; above it is gone.
#[test]
fn glue_holds_a_pull_until_its_strength() {
    let held = stack(GLUE, 0.01);
    let bond = held.contacts[0].bonding.unwrap();
    assert!((bond.holds - 36.0).abs() < 1e-9 && bond.gone == 0.0);
    assert!(bond.used > 0.1 && bond.used < 1.0, "{bond:?}");
    let pull = held.contacts[0].carried.force[2];
    assert!(pull > 36.0 * 1.0, "{pull}");

    let torn = stack(GLUE, 0.1);
    let bond = torn.contacts[0].bonding.unwrap();
    assert_eq!((bond.holds, torn.contacts[0].carried.force[2]), (0.0, 0.0));
    assert!((bond.gone - 36.0).abs() < 1e-9);
    let pressed = stack(GLUE, -0.1);
    assert!(pressed.contacts[0].carried.force[2] < -36.0);
}

/// A soft, tough layer gives way in part, and then carries what is left of
/// it.
#[test]
fn a_tough_layer_gives_way_little_by_little() {
    let glue = Glue {
        stiffness: [40.0, 16.0],
        toughness: Some([2.0, 4.0]),
        ..GLUE
    };
    let [less, more] = [0.2, 0.4].map(|rise| {
        let r = stack(glue, rise);
        assert!(r.contacts[0].bonding.unwrap().holds > 0.0);
        r.contacts[0].carried.force[2]
    });
    assert!(less > more && more > 0.0, "{less} {more}");
    assert!(less < 36.0 * 4.0, "{less}");
}

/// Two arms glued on each other and drawn apart at one end (double
/// cantilever): the layer peels until the energy the arms would set free is
/// its toughness. Beams: `a_all^4 = 3/4 E h³ d² / G` for half the opening
/// `d`, and the force `E w h³ d / (4 a_all³)`, where `a_all` is the length of
/// the crack and what the arms turn at its tip, about 0.67 h.
#[test]
fn glued_arms_peel_to_the_length_of_griffith() {
    const LONG: f64 = 60.0;
    const WIDE: f64 = 2.0;
    const HIGH: f64 = 3.0;
    const APART: f64 = 2.0;
    const TOUGH: f64 = 0.1;
    let glue = Glue {
        stiffness: [150.0, 150.0],
        strength: [1.5, 1.5],
        toughness: Some([TOUGH; 2]),
        mix: None,
        friction: 0.0,
    };
    let mut model = Model::default();
    for (name, from, sign) in [("Lower", -HIGH, -1.0), ("Upper", 0.0, 1.0)] {
        let mesh = block(
            [0.0, 0.0, from],
            [LONG, WIDE, from + HIGH],
            [40, 1, 2],
            true,
        );
        let mut problem = Problem::new(SOFT);
        problem.restrain_set(&mesh, "x1", [true; 3], 0.0).unwrap();
        let middle = from + 0.5 * HIGH;
        for (node, p) in (0u32..).zip(&mesh.nodes) {
            if p[0].abs() < 1e-9 && (p[2] - middle).abs() < 1e-9 {
                problem.restraints.push(crate::Restraint {
                    node,
                    dof: 2,
                    value: sign * APART,
                });
            }
        }
        model.body(name, mesh, problem);
    }
    let [first, second] = [FaceRef::new(0, "z1"), FaceRef::new(1, "z0")];
    model
        .contacts
        .push(Contact::new("Glue", first, second, ContactLaw::Glued(glue)));
    let r = model.solve().unwrap();
    let bond = r.contacts[0].bonding.unwrap();
    let length = (0.75 * SOFT.e * HIGH.powi(3) * APART.powi(2) / TOUGH).powf(0.25);
    let crack = length - 0.67 * HIGH;
    println!(
        "on gone {:.2} of {crack:.2} mm, {} steps",
        bond.gone / WIDE,
        r.steps
    );
    assert!(bond.gone / WIDE < crack && bond.gone / WIDE > 0.75 * crack);
    let solution = &r.bodies[1].solution;
    let near = |n: &usize| r.bodies[1].mesh.nodes[*n][0].abs() < 1e-9;
    let force: f64 = (0..r.bodies[1].mesh.nodes.len())
        .filter(near)
        .map(|n| solution.reaction[3 * n + 2])
        .sum();
    let want = SOFT.e * WIDE * HIGH.powi(3) * APART / (4.0 * length.powi(3));
    println!("on force {force:.4}, {want:.4}");
    assert!((force - want).abs() < 0.05 * want, "{force} {want}");
}
