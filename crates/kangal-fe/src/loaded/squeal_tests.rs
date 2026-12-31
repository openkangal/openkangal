// SPDX-License-Identifier: AGPL-3.0-or-later
//! A block on a belt, by hand, and the friction that follows the push. Units: mm,
//! N, s, t.

use super::*;
use crate::coupling::{Contact, ContactLaw, FaceRef, Link, LinkKind, Point, PointSpring};
use crate::{Material, Problem, Restraint};
use kangal_field::generate::{box_tet4, linspace};
use kangal_field::Mesh;

const SIDE: f64 = 10.0;

/// A box from `at` on with its lower and upper side as `low` and `high`.
fn cube(at: [f64; 3], size: [f64; 3]) -> Mesh {
    let line = |k: usize, n| linspace(at[k], at[k] + size[k], n);
    let mut mesh = box_tet4(&line(0, 2), &line(1, 2), &line(2, 1));
    for (name, z) in [("low", at[2]), ("high", at[2] + size[2])] {
        let mut set = Vec::new();
        for (e, f) in mesh.boundary_faces(0) {
            let own = mesh.blocks[0].element(e);
            let on = |c: &usize| (mesh.nodes[own[*c] as usize][2] - z).abs() < 1e-9;
            if kangal_field::TET_FACES[f].iter().all(on) {
                set.push((e as u32, f as u8));
            }
        }
        mesh.side_sets.insert(name.into(), set);
    }
    mesh
}

fn body(model: &mut Model, name: &str, mesh: Mesh, held: impl Fn(u8) -> bool) {
    let mut problem = Problem::new(Material { e: 2e8, nu: 0.0 });
    for node in 0..mesh.nodes.len() as u32 {
        let own = (0..3).filter(|dof| held(*dof));
        problem.restraints.extend(own.map(|dof| Restraint {
            node,
            dof,
            value: 0.0,
        }));
    }
    model.body(name, mesh, problem);
}

/// The block on the belt; with `free` it moves in all directions, else along x
/// alone on a spring of `stiff` N/mm.
fn belt(stiff: f64, free: bool) -> Model {
    let mut model = Model::default();
    let size = [SIDE; 3];
    body(&mut model, "Belt", cube([0.0, 0.0, -SIDE], size), |_| true);
    body(&mut model, "Block", cube([0.0; 3], size), |dof| {
        !free && dof > 0
    });
    let point = model.point(Point::new("Top", [5.0, 5.0, SIDE]));
    model.links.push(Link {
        name: "Top".into(),
        point,
        face: FaceRef::new(1, "high"),
        kind: LinkKind::Spreading,
        zone: None,
    });
    model.springs.push(PointSpring {
        name: "Spring".into(),
        from: point,
        to: None,
        stiffness: [stiff, stiff, stiff, 0.0, 0.0, 0.0],
    });
    let faces = (FaceRef::new(1, "low"), FaceRef::new(0, "high"));
    let law = ContactLaw::Friction(0.3);
    model
        .contacts
        .push(Contact::new("Belt", faces.0, faces.1, law));
    model
}

/// The belt goes along x with `speed`, seen from it the block goes back.
fn state(model: &Model, speed: f64, pressure: f64) -> (Vec<f64>, Vec<Vec<(usize, f64)>>) {
    let counts: Vec<usize> = model.bodies.iter().map(|b| b.mesh.nodes.len()).collect();
    let mut speeds = vec![0.0; 3 * (counts[0] + counts[1])];
    (0..counts[0]).for_each(|n| speeds[3 * n] = speed);
    let nodes = 0..counts[0] + counts[1];
    (speeds, vec![nodes.map(|n| (n, pressure)).collect()])
}

/// 1 kg on 1000 N/mm, pressed with 1000 N, friction `0.3 + 0.1 exp(-0.01 v)` and a
/// damper of 0.5 N s/mm: it grows with `-(c + N f') / (2 m)`, below 69.3147 mm/s.
#[test]
fn friction_that_falls_with_the_speed_feeds_a_block_on_a_belt() {
    let model = belt(1000.0, false);
    let nodes: usize = model.bodies.iter().map(|b| b.mesh.nodes.len()).sum();
    let first = model.bodies[0].mesh.nodes.len();
    // The damper stands at a node of the block; stiff as it is, that is the block.
    let mut end = vec![0.0; 3 * nodes];
    end[3 * first] = 1.0;
    let mass = 1e-3;
    let grows = |speed: f64| {
        let (speeds, pressed) = state(&model, speed, 1000.0 / (SIDE * SIDE));
        let dampers = [(0.5, end.clone())];
        let request = SquealRequest {
            densities: &[1e-9, mass / SIDE.powi(3)],
            dampers: &dampers,
            speeds: &speeds,
            pressed: &pressed,
        };
        let options = SolveOptions::default();
        let own = Squeal::new(&model, &request, &options).unwrap();
        let rubs = Rubs {
            friction: 0.3 + 0.1 * (-0.01 * speed).exp(),
            over_speed: -1e-3 * (-0.01 * speed).exp(),
        };
        let found = own.motions(rubs, 0.0, [500.0, 2000.0], 4, &options);
        let (all, _) = found.unwrap();
        let near = |m: &&DampedMotion| (m.l.im - 1000.0).abs();
        let slow = all.iter().min_by(|a, b| near(a).total_cmp(&near(b)));
        let slow = slow.unwrap();
        println!("{speed} mm/s: {:?}", slow.l);
        let want = -(0.5 + 1000.0 * rubs.over_speed) / (2.0 * mass);
        assert!((slow.l.re - want).abs() < 0.01 * want.abs(), "{want}");
        squeals(slow)
    };
    assert!(grows(55.5) && !grows(83.2));
}

/// The faces for motions of the block as a whole: what is lifted is pressed less and drawn
/// along less, and the dampers have the whole push.
#[test]
fn the_drag_follows_the_push() {
    let model = belt(1.0, true);
    let (speeds, pressed) = state(&model, 100.0, 2.0);
    let request = SquealRequest {
        densities: &[1e-9, 1e-9],
        dampers: &[],
        speeds: &speeds,
        pressed: &pressed,
    };
    let own = Squeal::new(&model, &request, &SolveOptions::default()).unwrap();
    let n = own.mass.nrows;
    let axis = |k: usize| -> Vec<f64> {
        let first = model.bodies[0].mesh.nodes.len();
        let mut all = vec![0.0; own.transform.matrix().nrows];
        (first..own.nodes).for_each(|i| all[3 * i + k] = 1.0);
        // The point goes along, whichever of them is free.
        all[3 * own.nodes + k] = 1.0;
        // The free nodes of the block as unknowns.
        (own.transform.free.iter())
            .map(|f| all[*f as usize])
            .collect()
    };
    let times = |a: &Csr, x: &[f64]| {
        let mut out = vec![0.0; n];
        a.matvec(x, &mut out);
        out
    };
    let dot = |a: &[f64], b: &[f64]| -> f64 { a.iter().zip(b).map(|(a, b)| a * b).sum() };
    let [x, y, z] = [axis(0), axis(1), axis(2)];
    let push = dot(&z, &times(&own.push, &z));
    assert!(push > 0.0);
    // Lifted by 1 it is pressed less, so the belt draws it less along +x: what holds it
    // grows that way. A motion along the belt changes no pressure.
    let drag = dot(&x, &times(&own.drag, &z));
    assert!((drag.abs() / push - 1.0).abs() < 1e-9, "{drag} {push}");
    assert!(drag > 0.0);
    assert!(dot(&z, &times(&own.drag, &x)).abs() < 1e-9 * push);
    assert!(dot(&y, &times(&own.drag, &z)).abs() < 1e-9 * push);
    // The dampers: `p A` along, `p A / v` across.
    let area = SIDE * SIDE;
    let along = dot(&x, &times(&own.along, &x));
    let across = dot(&y, &times(&own.across, &y));
    assert!((along - 2.0 * area).abs() < 1e-9 * area, "{along}");
    assert!((across - 0.02 * area).abs() < 1e-9 * area, "{across}");
    assert!(dot(&y, &times(&own.along, &y)).abs() < 1e-9 * area);
}

/// The belt goes along x and takes the block with it by `f N`; the block draws back as
/// hard on the belt.
#[test]
fn the_friction_goes_against_the_sliding() {
    let model = belt(1.0, true);
    let (speeds, pressed) = state(&model, 100.0, 2.0);
    let drag = Drag::new(&model, &|| false).unwrap();
    let all = drag.forces(&speeds, &pressed, 0.3).unwrap();
    let first = 3 * model.bodies[0].mesh.nodes.len();
    let sum = |own: &[f64], k: usize| own.iter().skip(k).step_by(3).sum::<f64>();
    let want = 0.3 * 2.0 * SIDE * SIDE;
    for (own, sign) in [(&all[..first], -1.0), (&all[first..], 1.0)] {
        assert!((sum(own, 0) - sign * want).abs() < 1e-9 * want);
        assert!(sum(own, 1).abs() < 1e-9 * want && sum(own, 2).abs() < 1e-9 * want);
    }
}
