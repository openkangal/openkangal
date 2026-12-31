// SPDX-License-Identifier: AGPL-3.0-or-later
//! A bar that only stretches, with a damper at its end, against the waves in
//! it.

use super::*;
use crate::coupling::{FaceRef, Link, LinkKind, Point, PointJoint};
use crate::{Material, Problem, Restraint};
use kangal_field::generate::{box_tet4, linspace};
use kangal_field::Mesh;

const LENGTH: f64 = 100.0;
const AREA: f64 = 50.0;
const YOUNG: f64 = 210_000.0;
const DENSITY: f64 = 7.85e-9;

/// Held at `x = 0`; every node goes along x alone.
fn bar() -> (Model, usize) {
    let mut mesh = box_tet4(
        &linspace(0.0, LENGTH, 40),
        &linspace(0.0, 10.0, 1),
        &linspace(0.0, 5.0, 1),
    );
    let mut end = Vec::new();
    for (e, f) in mesh.boundary_faces(0) {
        let own = mesh.blocks[0].element(e);
        let at_end = |c: &usize| mesh.nodes[own[*c] as usize][0] == LENGTH;
        if kangal_field::TET_FACES[f].iter().all(at_end) {
            end.push((e as u32, f as u8));
        }
    }
    mesh.side_sets.insert("end".into(), end);
    let mut problem = Problem::new(Material { e: YOUNG, nu: 0.0 });
    for (node, p) in (0u32..).zip(&mesh.nodes) {
        let held = (0..3).filter(|dof| *dof > 0 || p[0] == 0.0);
        problem.restraints.extend(held.map(|dof| Restraint {
            node,
            dof,
            value: 0.0,
        }));
    }
    let tip = tip_of(&mesh);
    let mut model = Model::default();
    model.body("Bar", mesh, problem);
    (model, tip)
}

fn tip_of(mesh: &Mesh) -> usize {
    let at = |p: &[f64; 3]| p[0] == LENGTH;
    mesh.nodes.iter().position(at).unwrap()
}

/// How the damper at the end meets the nodes.
fn pull() -> Vec<f64> {
    let (mut model, _) = bar();
    let place = [LENGTH, 5.0, 2.5];
    let point = model.point(Point::new("End", place));
    model.links.push(Link {
        name: "End".into(),
        point,
        face: FaceRef::new(0, "end"),
        kind: LinkKind::Spreading,
        zone: None,
    });
    let joint = PointJoint::new("Damper", point, None, place);
    model.joints.push(joint.along([1.0, 0.0, 0.0]));
    model.joint_pulls().unwrap().remove(0)
}

fn equations(coefficient: f64) -> (FullEquations, usize) {
    let (model, tip) = bar();
    let request = FullRequest {
        densities: &[DENSITY],
        stress: None,
        groups: &[0],
        dampers: &[(coefficient, pull())],
    };
    let own = FullEquations::new(&model, &request, &SolveOptions::default()).unwrap();
    (own, tip)
}

/// A pull is the mean of the face: its forces add up to one.
#[test]
fn a_damper_pulls_with_one() {
    let sum: f64 = pull().chunks_exact(3).map(|f| f[0].abs()).sum();
    assert!((sum - 1.0).abs() < 1e-9, "{sum}");
}

/// Waves come back from a damper `r` times the matched one `(1 - r) / (1 + r)`
/// as large, so every motion dies out with `c / 2 L ln((1 + r) / |1 - r|)`.
#[test]
fn a_damper_at_the_end_takes_waves_up() {
    let speed = (YOUNG / DENSITY).sqrt();
    let matched = AREA * (YOUNG * DENSITY).sqrt();
    let (own, _) = equations(0.5 * matched);
    let step = std::f64::consts::PI * speed / LENGTH;
    let (all, complete) = own
        .motions(
            &[[1.0, 0.0]; 2],
            [0.0, 1.8 * step],
            20,
            &kangal_linsolve::never,
        )
        .unwrap();
    assert!(complete);
    let dies = speed / (2.0 * LENGTH) * 3.0f64.ln();
    for (k, swing) in [0.5 * step, 1.5 * step].into_iter().enumerate() {
        assert!((all[k].l.im / swing - 1.0).abs() < 5e-3, "{:?}", all[k].l);
        assert!((-all[k].l.re / dies - 1.0).abs() < 2e-2, "{:?}", all[k].l);
    }
}

/// The end of a bar pulled there: `F / (E A k cot(k L) + i w c)`, with waves
/// `k = w / speed`; with a material that loses, `E` times `1 + 2 i z`.
#[test]
fn a_pulled_bar_swings_as_its_waves_say() {
    let matched = AREA * (YOUNG * DENSITY).sqrt();
    let (own, tip) = equations(0.5 * matched);
    let (model, _) = bar();
    let mesh = &model.bodies[0].mesh;
    // One force in all, spread as the damper pulls.
    let force: Vec<f64> = pull().iter().map(|f| f.abs()).collect();
    assert_eq!(force.len(), 3 * mesh.nodes.len());
    let force = own.forces(&force).unwrap();
    let first = 0.5 * std::f64::consts::PI * (YOUNG / DENSITY).sqrt() / LENGTH;
    let ratio = 0.03;
    let places: Vec<_> = (0..=60)
        .map(|i| {
            (
                first * i as f64 / 40.0,
                vec![[1.0, 2.0 * ratio], [1.0, 0.0]],
            )
        })
        .collect();
    let got = own
        .answer(&force, &places, &kangal_linsolve::never)
        .unwrap();
    for i in [0, 10, 25, 40, 55] {
        let omega = places[i].0;
        let young = c64::new(YOUNG, 2.0 * ratio * YOUNG);
        let wave = (c64::new(DENSITY, 0.0) / young).sqrt() * omega;
        let stiff = match i {
            0 => young * (AREA / LENGTH),
            _ => young * AREA * wave * (wave * LENGTH).cos() / (wave * LENGTH).sin(),
        };
        let wanted = c64::new(1.0, 0.0) / (stiff + c64::new(0.0, 0.5 * matched * omega));
        let each = got.patterns.iter().zip(&got.weights[i]);
        let end = each.fold(c64::new(0.0, 0.0), |s, (p, w)| s + *w * p[3 * tip]);
        let off = (end - wanted).norm() / wanted.norm();
        assert!(off < 0.02, "{i}: {end:?} for {wanted:?}");
    }
}
