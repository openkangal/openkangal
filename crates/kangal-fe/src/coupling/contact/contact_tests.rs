// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the contact on generated meshes. Parts from solids are in
//! `kangal-analysis/tests/structure`. Design: `docs/design/mesh-connections.md`.

use super::law::{respond, Memory, Springs};
use super::*;
use crate::coupling::test_parts::{block, symmetry, SOFT};
use crate::coupling::{CouplingError, Model, ModelOptions, ModelSolution, Tie, TieKind};
use crate::Problem;

const SPRINGS: Springs = Springs {
    across: 100.0,
    along: 40.0,
};

/// The stiffness of a node is the derivative of its forces, open, sticking
/// and sliding.
#[test]
fn the_law_and_its_stiffness_agree() {
    let known = |bound: f64| Memory {
        pressure: 3.0,
        friction: [0.4, -0.2],
        bound,
        anchor: [0.01, 0.0],
        bond: None,
        worn: [0.0; 2],
        soft: 0.0,
        still: false,
        wet: None,
        fluid: 0.0,
    };
    for (bound, overlap, slip, slides) in [
        (0.0, 0.02, [0.3, 0.1], false),
        (0.0, -0.05, [0.0, 0.0], false),
        (50.0, 0.02, [0.03, -0.02], false),
        (1.0, 0.02, [0.3, -0.2], true),
    ] {
        let m = known(bound);
        let at = |o: f64, s: [f64; 2]| respond(SPRINGS, &m, o, s);
        let here = at(overlap, slip);
        assert_eq!(here.slides, slides);
        let e = 1e-6;
        let across = (at(overlap + e, slip).pressure - at(overlap - e, slip).pressure) / (2.0 * e);
        assert!((across - here.stiffness[0]).abs() < 1e-5);
        for (k, want) in [(0, [1, 2]), (1, [2, 3])] {
            let (mut up, mut down) = (slip, slip);
            up[k] += e;
            down[k] -= e;
            let (up, down) = (at(overlap, up).friction, at(overlap, down).friction);
            for i in 0..2 {
                let got = (up[i] - down[i]) / (2.0 * e);
                assert!(
                    (got - here.stiffness[want[i]]).abs() < 1e-5,
                    "{got} {here:?}"
                );
            }
        }
        if slides {
            assert!((here.friction[0].hypot(here.friction[1]) - bound).abs() < 1e-12);
        }
    }
}

/// Two blocks whose meshes do not match, pressed together by `push`.
fn pressing(quadratic: bool, law: Option<ContactLaw>, push: f64) -> Model {
    let mut model = Model::default();
    let lower = block([0.0; 3], [6.0, 6.0, 3.0], [3, 3, 2], quadratic);
    let mut problem = Problem::new(SOFT);
    symmetry(&mut problem, &lower);
    problem
        .restrain_set(&lower, "z0", [false, false, true], 0.0)
        .unwrap();
    model.body("Lower", lower, problem);
    let upper = block([0.0, 0.0, 3.0], [6.0, 6.0, 5.0], [2, 2, 1], quadratic);
    let mut problem = Problem::new(SOFT);
    symmetry(&mut problem, &upper);
    problem
        .force_on_side_set(&upper, "z1", [0.0, 0.0, push])
        .unwrap();
    model.body("Upper", upper, problem);
    model.bodies[1].floats = law.is_some();
    let faces = [FaceRef::new(0, "z1"), FaceRef::new(1, "z0")];
    let [first, second] = faces;
    match law {
        Some(law) => model
            .contacts
            .push(Contact::new("Seat", first, second, law)),
        None => (model.ties).push(Tie::new("Seat", first, second, TieKind::Bonded)),
    }
    model
}

fn pressed(quadratic: bool, law: Option<ContactLaw>, push: f64) -> ModelSolution {
    pressing(quadratic, law, push).solve().unwrap()
}

/// An even pressure passes both the tie and every contact, and the nodes of
/// both faces show it.
#[test]
fn an_even_pressure_is_even_at_every_node() {
    let laws = [
        None,
        Some(ContactLaw::Smooth),
        Some(ContactLaw::Friction(0.2)),
        Some(ContactLaw::Rough),
    ];
    for law in laws {
        for quadratic in [false, true] {
            let r = pressed(quadratic, law, -360.0);
            for body in &r.bodies {
                for (p, at) in body.pressure.iter().zip(&body.mesh.nodes) {
                    let want = if (at[2] - 3.0).abs() < 1e-9 {
                        10.0
                    } else {
                        0.0
                    };
                    assert!((p - want).abs() < 1e-3, "{law:?} {quadratic}: {p} {want}");
                }
            }
            let through = r
                .contacts
                .first()
                .map_or_else(|| &r.ties[0], |c| &c.carried);
            assert!((through.force[2] + 360.0).abs() < 1e-3, "{through:?}");
        }
    }
}

/// Pulled faces part, and then only the weak springs hold.
#[test]
fn a_pulled_contact_opens_and_tells() {
    let r = pressed(true, Some(ContactLaw::Smooth), 360.0);
    assert_eq!(r.contacts[0].standing, Standing::Open);
    assert_eq!(r.contacts[0].area, 0.0);
    assert!(
        (r.bodies[1].kept / 360.0 - 1.0).abs() < 0.01,
        "{}",
        r.bodies[1].kept
    );
    let r = pressed(true, Some(ContactLaw::Smooth), -360.0);
    assert!(r.bodies[1].kept < 0.01, "{}", r.bodies[1].kept);
}

/// Directions that are no numbers are said, not computed with.
#[test]
fn faces_without_a_direction_are_refused() {
    let mut model = pressing(false, Some(ContactLaw::Smooth), -360.0);
    for (side, body) in [(0, 0), (1, 1)] {
        let nodes = 0..model.bodies[body].mesh.nodes.len() as u32;
        model.contacts[0].normals[side] = nodes.map(|n| (n, [f64::NAN; 3])).collect();
    }
    let refused = model.solve();
    assert!(matches!(
        refused,
        Err(CouplingError::BadReference(what)) if what.contains("faces of Seat")
    ));
}

/// A load that is no number, or too large to measure, never settles.
#[test]
fn a_load_out_of_range_is_not_settled() {
    for push in [1e300, f64::NAN] {
        let model = pressing(false, Some(ContactLaw::Smooth), push);
        for full_lines in [usize::MAX, 0] {
            let got = model.solve_by(&ModelOptions::default(), full_lines, &mut |_| true);
            assert!(got.is_err(), "{push}");
        }
    }
}

/// What finds the loose body can be stopped like the solution itself.
#[test]
fn the_search_for_what_is_loose_can_be_stopped() {
    use std::cell::Cell;
    let model = |held: bool| {
        let mesh = block([0.0; 3], [6.0, 5.0, 4.0], [4, 4, 4], true);
        let mut problem = Problem::new(SOFT);
        if held {
            problem.restrain_set(&mesh, "z0", [true; 3], 0.0).unwrap();
        }
        let mut model = Model::default();
        model.body("Block", mesh, problem);
        model
    };
    let asked = |held: bool, stop_at: usize| {
        let count = Cell::new(0);
        let stopped = || {
            count.set(count.get() + 1);
            count.get() >= stop_at
        };
        let options = ModelOptions {
            stopped: &stopped,
            ..ModelOptions::default()
        };
        let got = model(held).solve_with(&options, &mut |_| true).map(|_| ());
        (got, count.get())
    };
    let (sound, once) = asked(true, usize::MAX);
    let (loose, all) = asked(false, usize::MAX);
    assert!(sound.is_ok() && matches!(loose, Err(CouplingError::Loose(_))));
    assert!(all > once, "asked {all} times, {once} for one factor");
    let stopped = Err(CouplingError::Solve(kangal_linsolve::SolveError::Stopped));
    assert_eq!(asked(false, all).0, stopped);
}
