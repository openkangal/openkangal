// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the beam and of bolted joints. Design:
//! `docs/design/mesh-connections.md`.

use super::test_parts::{block, close, side_set, tube, SOFT};
use super::*;
use crate::{Material, Problem, Restraint};
use kangal_field::Mesh;

const STEEL: Material = Material {
    e: 210_000.0,
    nu: 0.3,
};
const ALLOY: Material = Material {
    e: 70_000.0,
    nu: 0.33,
};

/// A bolt alone, one end held: the closed form of a beam with shear,
/// along a skew direction.
#[test]
fn the_beam_is_exact_for_end_loads() {
    let length = 30.0;
    // A right-handed set of directions: along, side, up.
    let along = [2.0 / 3.0, 1.0 / 3.0, 2.0 / 3.0];
    let side = [-2.0 / 3.0, 2.0 / 3.0, 1.0 / 3.0];
    let up = [-1.0 / 3.0, -2.0 / 3.0, 2.0 / 3.0];
    let mut model = Model::default();
    let mut root = Point::new("Root", [1.0, 2.0, 3.0]);
    root.held = [Some(0.0); 6];
    let place = [0, 1, 2].map(|k| root.place[k] + length * along[k]);
    model.point(root);
    let mut tip = Point::new("Tip", place);
    let (pull, push, twist) = (500.0, 40.0, 300.0);
    tip.force = [0, 1, 2].map(|k| pull * along[k] + push * side[k]);
    tip.moment = along.map(|x| twist * x);
    model.point(tip);
    let section = Section::round(8.0);
    model.bolts.push(Bolt {
        name: "Bolt".into(),
        ends: [0, 1],
        section,
        material: STEEL,
        preload: None,
    });
    let solved = model.solve().unwrap();
    let g = STEEL.e / 2.6;
    let ei = STEEL.e * section.inertia;
    let u = solved.points[1];
    let part = |at: usize, d: [f64; 3]| (0..3).map(|k| u[at + k] * d[k]).sum::<f64>();
    let near = |got: f64, want: f64| assert!((got / want - 1.0).abs() < 1e-9, "{got} {want}");
    near(part(0, along), pull * length / (STEEL.e * section.area));
    near(
        part(0, side),
        push * length.powi(3) / (3.0 * ei) + push * length / (g * 0.9 * section.area),
    );
    near(part(3, up), push * length * length / (2.0 * ei));
    near(part(3, along), twist * length / (g * section.torsion));
    let bolt = &solved.bolts[0];
    near(bolt.tension, pull);
    near(bolt.shear, push);
    near(bolt.torque, twist);
    near(bolt.bending[0], push * length);
    assert!(bolt.bending[1] < 1e-6);
}

/// Holds the planes `x = 0` and `y = 0` of a tube, which stay in place
/// when it widens evenly.
fn centred(problem: &mut Problem, mesh: &Mesh) {
    for (n, p) in mesh.nodes.iter().enumerate() {
        for k in 0..2 {
            if p[k].abs() < 1e-9 {
                problem.restraints.push(Restraint {
                    node: n as u32,
                    dof: k as u8,
                    value: 0.0,
                });
            }
        }
    }
}

const PRELOAD: f64 = 20_000.0;
const LOAD: f64 = 6_000.0;
/// Wall area of the tube.
const AREA: f64 = 400.0 - 64.0;

/// Two sleeves of different material and mesh, clamped by a bolt through
/// both; `load` pulls at the head side.
fn joint(preload: Option<f64>, load: f64, quadratic: bool) -> Model {
    let mut model = Model::default();
    let lower = tube(0.0, 10.0, false, quadratic);
    let mut problem = Problem::new(STEEL);
    centred(&mut problem, &lower);
    problem
        .restrain_set(&lower, "z0", [false, false, true], 0.0)
        .unwrap();
    model.body("Flange", lower, problem);
    let upper = tube(10.0, 18.0, true, quadratic);
    let mut problem = Problem::new(ALLOY);
    centred(&mut problem, &upper);
    problem
        .force_on_side_set(&upper, "z1", [0.0, 0.0, load])
        .unwrap();
    model.body("Cover", upper, problem);
    model.ties.push(Tie::new(
        "Contact",
        FaceRef::new(0, "z1"),
        FaceRef::new(1, "z0"),
        TieKind::Sliding,
    ));
    model
        .bolt_between(
            "Bolt.1",
            [FaceRef::new(1, "z1"), FaceRef::new(0, "z0")],
            Section::round(6.0),
            STEEL,
            preload,
        )
        .unwrap();
    model
}

/// Hand formula: a load `P` at the head raises the bolt force by
/// `P k_b / (k_b + k_p)` and lowers the clamping force by the rest.
#[test]
fn a_preloaded_joint_shares_the_load_by_stiffness() {
    let kb = STEEL.e * Section::round(6.0).area / 18.0;
    let kp = 1.0 / (10.0 / (STEEL.e * AREA) + 8.0 / (ALLOY.e * AREA));
    for quadratic in [false, true] {
        let tight = joint(Some(PRELOAD), 0.0, quadratic).solve().unwrap();
        assert!((tight.bolts[0].tension / PRELOAD - 1.0).abs() < 1e-9);
        // The sleeves get shorter by F / k_p.
        let short = tight.points[0][2];
        assert!((short * kp / -PRELOAD - 1.0).abs() < 1e-8, "{short}");

        let solved = joint(Some(PRELOAD), LOAD, quadratic).solve().unwrap();
        let bolt = &solved.bolts[0];
        let want = PRELOAD + LOAD * kb / (kb + kp);
        assert!(
            (bolt.tension / want - 1.0).abs() < 1e-9,
            "{} {want}",
            bolt.tension
        );
        assert!(bolt.shear.abs() < 1e-6 * PRELOAD);
        // The cover presses on the flange with what is left.
        let clamp = want - LOAD;
        close(solved.ties[0].force, [0.0, 0.0, -clamp], 1e-6 * PRELOAD);
        // The links press the sleeves together with the bolt force.
        close(solved.links[0].force, [0.0, 0.0, -want], 1e-6 * PRELOAD);
        close(solved.links[1].force, [0.0, 0.0, want], 1e-6 * PRELOAD);
        // Uniform stress in both sleeves, whatever the meshes.
        let model = joint(Some(PRELOAD), LOAD, quadratic);
        for i in 0..2 {
            let mesh = &solved.bodies[i].mesh;
            let stress = solved.stresses(&model, i).unwrap().nodal;
            for &n in &mesh.blocks[0].conn {
                let s = stress[n as usize][2];
                assert!((s * AREA / -clamp - 1.0).abs() < 1e-6, "{s}");
            }
        }
    }
}

#[test]
fn a_bolt_without_preload_takes_its_share_only() {
    let kb = STEEL.e * Section::round(6.0).area / 18.0;
    let kp = 1.0 / (10.0 / (STEEL.e * AREA) + 8.0 / (ALLOY.e * AREA));
    let solved = joint(None, LOAD, false).solve().unwrap();
    let want = LOAD * kb / (kb + kp);
    assert!((solved.bolts[0].tension / want - 1.0).abs() < 1e-9);
}

/// Four bolts influence each other; each still ends at its own preload.
#[test]
fn several_bolts_all_reach_their_preload() {
    let mut model = Model::default();
    let mut lower = block([0.0; 3], [8.0, 8.0, 3.0], [4, 4, 1], false);
    let mut upper = block([0.0, 0.0, 3.0], [8.0, 8.0, 5.0], [2, 2, 1], false);
    for q in 0..4 {
        let (right, back) = (q % 2 == 1, q / 2 == 1);
        let on = move |p: [f64; 3]| {
            let side = |x: f64, far: bool| if far { x > 4.0 - 1e-9 } else { x < 4.0 + 1e-9 };
            side(p[0], right) && side(p[1], back)
        };
        side_set(&mut lower, &format!("nut{q}"), |p| {
            p[2].abs() < 1e-9 && on(p)
        });
        side_set(&mut upper, &format!("head{q}"), |p| {
            (p[2] - 5.0).abs() < 1e-9 && on(p)
        });
    }
    let mut problem = Problem::new(SOFT);
    problem.restrain_set(&lower, "z0", [true; 3], 0.0).unwrap();
    model.body("Base", lower, problem);
    model.body("Lid", upper, Problem::new(SOFT));
    model.ties.push(Tie::new(
        "Contact",
        FaceRef::new(0, "z1"),
        FaceRef::new(1, "z0"),
        TieKind::Bonded,
    ));
    let wanted = [10.0, 20.0, 30.0, 40.0];
    for (q, &f) in wanted.iter().enumerate() {
        model
            .bolt_between(
                &format!("Bolt.{q}"),
                [
                    FaceRef::new(1, format!("head{q}")),
                    FaceRef::new(0, format!("nut{q}")),
                ],
                Section::round(1.0),
                STEEL,
                Some(f),
            )
            .unwrap();
    }
    let solved = model.solve().unwrap();
    for (b, f) in solved.bolts.iter().zip(wanted) {
        assert!((b.tension / f - 1.0).abs() < 1e-8, "{b:?}");
    }
    // The lid is in balance: the contact pushes back all four bolts, up
    // to the share of tension the bolts exchange with the base.
    let through: f64 = solved.ties[0].force[2];
    assert!((through + 100.0).abs() < 1e-6, "{through}");
}

/// Both ends held: shortening the bolt tightens it against nothing.
#[test]
fn preload_needs_something_to_press_on() {
    let mut model = joint(Some(PRELOAD), 0.0, false);
    model.links.clear();
    model.points[0].held = [Some(0.0); 6];
    model.points[1].held = [Some(0.0); 6];
    // Rigid ends give the full tension: allowed.
    model.bolts[0].preload = Some(1.0);
    let solved = model.solve().unwrap();
    assert!((solved.bolts[0].tension - 1.0).abs() < 1e-9);
    // One end free along the bolt: refused by name.
    model.points[0].held[2] = None;
    assert_eq!(
        model.solve().unwrap_err(),
        CouplingError::PreloadNotHeld("Bolt.1".into())
    );
}
