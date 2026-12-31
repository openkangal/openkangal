// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of tied faces. Design: `docs/design/mesh-connections.md`.

use super::test_parts::{block, close, reaction, symmetry, SOFT};
use super::vec3::{add_scaled, cross, norm, sub, V3};
use super::*;
use crate::{Material, Problem, Restraint};
use kangal_field::Mesh;

fn tie(kind: TieKind) -> Tie {
    Tie::new("Bond", FaceRef::new(0, "z1"), FaceRef::new(1, "z0"), kind)
}

/// Two blocks 3x3 on each other (heights 2 and 3), `n` cells across the
/// lower and upper one, pulled along z with 2.
fn stack(n: [usize; 2], materials: [Material; 2], kind: TieKind, quadratic: bool) -> Model {
    let mut model = Model::default();
    let lower = block([0.0; 3], [3.0, 3.0, 2.0], [n[0], n[0], 2], quadratic);
    let upper = block([0.0, 0.0, 2.0], [3.0, 3.0, 5.0], [n[1], n[1], 2], quadratic);
    let mut problem = Problem::new(materials[0]);
    symmetry(&mut problem, &lower);
    problem
        .restrain_set(&lower, "z0", [false, false, true], 0.0)
        .unwrap();
    model.body("Lower", lower, problem);
    let mut problem = Problem::new(materials[1]);
    symmetry(&mut problem, &upper);
    problem
        .traction_on_side_set(&upper, "z1", [0.0, 0.0, 2.0])
        .unwrap();
    model.body("Upper", upper, problem);
    model.ties.push(tie(kind));
    model
}

/// Largest relative error of displacement and stress against the exact
/// uniform tension of two bars in series that contract freely.
fn stack_error(model: &Model) -> (f64, f64) {
    let solved = model.solve().unwrap();
    let e = [0, 1].map(|i| model.bodies[i].problem.material);
    let top = 2.0 * 2.0 / e[0].e + 2.0 * 3.0 / e[1].e;
    let (mut du, mut ds) = (0.0f64, 0.0f64);
    for i in 0..2 {
        let body = &solved.bodies[i];
        for (p, u) in body
            .mesh
            .nodes
            .iter()
            .zip(body.solution.displacement.chunks(3))
        {
            let strain = 2.0 / e[i].e;
            let z = if i == 0 {
                strain * p[2]
            } else {
                2.0 * 2.0 / e[0].e + strain * (p[2] - 2.0)
            };
            let want = [-e[i].nu * strain * p[0], -e[i].nu * strain * p[1], z];
            du = du.max(norm(sub([u[0], u[1], u[2]], want)) / top);
        }
        for s in &solved.stresses(model, i).unwrap().nodal {
            for (k, x) in s.iter().enumerate() {
                let want = if k == 2 { 2.0 } else { 0.0 };
                ds = ds.max((x - want).abs() / 2.0);
            }
        }
    }
    (du, ds)
}

/// Patch test: a uniform tension passes a tied face whose meshes do not
/// match, whichever side is finer.
#[test]
fn mortar_passes_the_patch_test() {
    for quadratic in [false, true] {
        for n in [[3, 2], [2, 3]] {
            let model = stack(n, [SOFT; 2], TieKind::Bonded, quadratic);
            let (u, s) = stack_error(&model);
            assert!(u < 1e-10 && s < 1e-9, "{quadratic} {n:?}: {u:.1e} {s:.1e}");
        }
    }
}

/// The reason the mortar form is the default: tying nodes to points gives
/// stresses wrong by about a tenth in the same test.
#[test]
fn point_method_fails_the_patch_test() {
    for quadratic in [false, true] {
        let mut model = stack([3, 2], [SOFT; 2], TieKind::Bonded, quadratic);
        model.ties[0].method = TieMethod::Points;
        let (_, s) = stack_error(&model);
        assert!(s > 0.02, "stress error {s}");
    }
}

/// Two materials that contract differently: without friction each one is
/// in plain tension, exactly.
#[test]
fn sliding_faces_leave_each_material_free_sideways() {
    let hard = Material { e: 3000.0, nu: 0.2 };
    for quadratic in [false, true] {
        let model = stack([3, 2], [SOFT, hard], TieKind::Sliding, quadratic);
        let (u, s) = stack_error(&model);
        assert!(u < 1e-10 && s < 1e-9, "{u:.1e} {s:.1e}");
    }
}

#[test]
fn a_tie_reports_what_it_carries() {
    let model = stack([3, 2], [SOFT; 2], TieKind::Bonded, true);
    let solved = model.solve().unwrap();
    // The upper block pulls the lower one up with 2 · 9.
    close(solved.ties[0].force, [0.0, 0.0, 18.0], 1e-8);
    close(solved.ties[0].moment, [0.0; 3], 1e-7);
    close(solved.ties[0].about, [1.5, 1.5, 2.0], 1e-9);
    let report = &solved.tie_reports[0];
    assert!((report.area - 9.0).abs() < 1e-9);
    assert!((report.first_share - 1.0).abs() < 1e-9);
    assert!((report.second_share - 1.0).abs() < 1e-9);
    assert!(report.moved < 1e-12);
}

/// A cantilever of two layers with different meshes against the same bar
/// in one piece: the joint carries the full shear of bending.
#[test]
fn two_bonded_blocks_bend_like_one() {
    let clamp = |mesh: &Mesh| {
        let mut p = Problem::new(SOFT);
        p.restrain_set(mesh, "x0", [true; 3], 0.0).unwrap();
        p.traction_on_side_set(mesh, "x1", [0.0, 0.0, -1.0])
            .unwrap();
        p
    };
    let tip = |model: &Model| {
        let solved = model.solve().unwrap();
        let (mut sum, mut count) = (0.0, 0.0);
        for b in &solved.bodies {
            for &n in &b.mesh.node_sets["x1"] {
                sum += b.solution.displacement[3 * n as usize + 2];
                count += 1.0;
            }
        }
        sum / count
    };
    let mut one = Model::default();
    let mesh = block([0.0; 3], [10.0, 2.0, 2.0], [10, 2, 2], true);
    let problem = clamp(&mesh);
    one.body("Bar", mesh, problem);
    let whole = tip(&one);

    let mut two = Model::default();
    let lower = block([0.0; 3], [10.0, 2.0, 1.0], [10, 3, 1], true);
    let upper = block([0.0, 0.0, 1.0], [10.0, 2.0, 2.0], [7, 2, 1], true);
    for (name, mesh) in [("Lower", lower), ("Upper", upper)] {
        let problem = clamp(&mesh);
        two.body(name, mesh, problem);
    }
    two.ties.push(tie(TieKind::Bonded));
    let bonded = tip(&two);
    assert!((bonded / whole - 1.0).abs() < 0.01, "{bonded} {whole}");

    // Layers that slide bend each on their own: P L³ / (3 E Σ I) and the
    // shear part, 4.03 for this bar.
    two.ties[0].kind = TieKind::Sliding;
    let sliding = tip(&two);
    let beams = 4.0 * 1000.0 / (3.0 * 1000.0 * 2.0 * 2.0 / 12.0)
        + 4.0 * 10.0 / (5.0 / 6.0 * 1000.0 / 2.6 * 4.0);
    assert!((sliding / -beams - 1.0).abs() < 0.05, "{sliding} {beams}");
}

/// Two blocks that meet on a curved face, cut into different polygons and
/// with a small gap between them.
fn curved(quadratic: bool) -> Model {
    let bend = |p: V3| 0.05 * p[0] * p[0];
    let mut lower = block([0.0; 3], [3.0, 3.0, 2.0], [4, 3, 1], quadratic);
    lower.map_nodes(|p| [p[0], p[1], p[2] + bend(p) * p[2] / 2.0]);
    let mut upper = block([0.0, 0.0, 2.0], [3.0, 3.0, 4.0], [3, 2, 1], quadratic);
    upper.map_nodes(|p| [p[0], p[1], p[2] + 0.01 + bend(p) * (4.0 - p[2]) / 2.0]);
    let mut model = Model::default();
    model.body("Lower", lower, Problem::new(SOFT));
    model.body("Upper", upper, Problem::new(SOFT));
    let mut bond = tie(TieKind::Bonded);
    bond.max_gap = Some(0.1);
    model.ties.push(bond);
    model
}

#[test]
fn a_rigid_motion_strains_nothing() {
    let (shift, turn) = ([0.3, -0.2, 0.5], [0.02, -0.03, 0.01]);
    for quadratic in [false, true] {
        for kind in [TieKind::Bonded, TieKind::Sliding] {
            let mut model = curved(quadratic);
            model.ties[0].kind = kind;
            // Hold each body that is free by six freedoms; a sliding
            // upper block has the first three of its own.
            let bodies = if kind == TieKind::Bonded { 1 } else { 2 };
            for body in &mut model.bodies[..bodies] {
                let z = if body.name == "Lower" { 0.0 } else { 4.01 };
                let corners = [[0.0, 0.0, z], [3.0, 0.0, z], [0.0, 3.0, z]];
                let held: &[(usize, u8)] = if body.name == "Lower" {
                    &[(0, 0), (0, 1), (0, 2), (1, 1), (1, 2), (2, 2)]
                } else {
                    &[(0, 0), (0, 1), (1, 1)]
                };
                for &(c, dof) in held {
                    let p = corners[c];
                    let at = |q: &V3| norm(sub(*q, p)) < 1e-9;
                    let node = body.mesh.nodes.iter().position(at).unwrap() as u32;
                    let value = add_scaled(shift, 1.0, cross(turn, p))[dof as usize];
                    body.problem.restraints.push(Restraint { node, dof, value });
                }
            }
            let solved = model.solve().unwrap();
            assert!(solved.tie_reports[0].moved > 1e-3);
            for (i, b) in solved.bodies.iter().enumerate() {
                for (p, u) in b.mesh.nodes.iter().zip(b.solution.displacement.chunks(3)) {
                    let want = add_scaled(shift, 1.0, cross(turn, *p));
                    close([u[0], u[1], u[2]], want, 1e-9);
                }
                let stress = solved.stresses(&model, i).unwrap();
                let most = stress
                    .nodal
                    .iter()
                    .flatten()
                    .fold(0.0f64, |m, s| m.max(s.abs()));
                assert!(most < 1e-6, "stress {most:.1e} of a modulus of 1000");
            }
        }
    }
}

/// Force and moment pass a curved, gapped joint without loss.
#[test]
fn a_curved_joint_keeps_force_and_moment() {
    for quadratic in [false, true] {
        let mut model = curved(quadratic);
        let lower = &mut model.bodies[0];
        lower
            .problem
            .restrain_set(&lower.mesh, "z0", [true; 3], 0.0)
            .unwrap();
        let force = [3.0, -1.0, 2.0];
        let upper = &mut model.bodies[1];
        upper
            .problem
            .force_on_side_set(&upper.mesh, "z1", force)
            .unwrap();
        let solved = model.solve().unwrap();
        close(solved.ties[0].force, force, 1e-9);
        // The top stayed flat: a uniform traction acts at its centre.
        let arm = sub([1.5, 1.5, 4.01], solved.ties[0].about);
        close(solved.ties[0].moment, cross(arm, force), 1e-8);
        let (r, m) = reaction(&solved.bodies[0].mesh, &solved.bodies[0].solution);
        close(r, force.map(|x| -x), 1e-9);
        close(m, cross([1.5, 1.5, 4.01], force).map(|x| -x), 1e-8);
    }
}

/// A small block in the middle of a plate whose elements it cuts.
#[test]
fn a_partly_covered_face_carries_the_whole_load() {
    for quadratic in [false, true] {
        for follower in [Follower::Auto, Follower::First] {
            let mut model = Model::default();
            let plate = block([0.0; 3], [5.0, 5.0, 1.0], [5, 5, 1], quadratic);
            let boss = block([1.3, 1.7, 1.0], [3.3, 3.7, 2.0], [3, 3, 1], quadratic);
            let mut p = Problem::new(SOFT);
            p.restrain_set(&plate, "z0", [true; 3], 0.0).unwrap();
            model.body("Plate", plate, p);
            let mut p = Problem::new(SOFT);
            p.force_on_side_set(&boss, "z1", [0.5, 0.0, -4.0]).unwrap();
            model.body("Boss", boss, p);
            let mut bond = tie(TieKind::Bonded);
            bond.follower = follower;
            model.ties.push(bond);
            let solved = model.solve().unwrap();
            close(solved.ties[0].force, [0.5, 0.0, -4.0], 1e-9);
            let arm = sub([2.3, 2.7, 2.0], solved.ties[0].about);
            close(solved.ties[0].moment, cross(arm, [0.5, 0.0, -4.0]), 1e-8);
            let report = &solved.tie_reports[0];
            assert!((report.area - 4.0).abs() < 1e-9);
            assert!((report.first_share - 4.0 / 25.0).abs() < 1e-9);
            assert!((report.second_share - 1.0).abs() < 1e-9);
        }
    }
}

#[test]
fn faces_apart_are_refused() {
    let mut model = stack([2, 2], [SOFT; 2], TieKind::Bonded, false);
    model.bodies[1].mesh.map_nodes(|p| [p[0], p[1], p[2] + 1.0]);
    assert_eq!(
        model.solve().unwrap_err(),
        CouplingError::NotTouching("Bond".into())
    );
}

#[test]
fn a_block_that_can_slide_away_is_named() {
    let mut model = stack([3, 2], [SOFT; 2], TieKind::Sliding, false);
    model.bodies[1].problem.restraints.clear();
    match model.solve().unwrap_err() {
        CouplingError::Loose(what) => assert!(what.starts_with("Upper"), "{what}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_sliding_face_with_an_edge_is_refused() {
    let mut model = stack([2, 2], [SOFT; 2], TieKind::Sliding, false);
    model.ties[0].follower = Follower::First;
    let mesh = &mut model.bodies[0].mesh;
    let both = [&mesh.side_sets["z1"][..], &mesh.side_sets["x1"][..]].concat();
    mesh.side_sets.insert("corner".into(), both);
    model.ties[0].first = FaceRef::new(0, "corner");
    assert_eq!(
        model.solve().unwrap_err(),
        CouplingError::SharpFace("Bond".into())
    );
}

/// Both blocks pushed at the joint to different places.
#[test]
fn supports_against_a_bond_are_a_named_contradiction() {
    let mut model = stack([1, 1], [SOFT; 2], TieKind::Bonded, false);
    for (body, set, value) in [(0, "z1", 0.1), (1, "z0", 0.2)] {
        let b = &mut model.bodies[body];
        b.problem.restraints.clear();
        b.problem
            .restrain_set(&b.mesh, set, [true; 3], value)
            .unwrap();
    }
    match model.solve().unwrap_err() {
        CouplingError::Contradiction { equation, with, .. } => {
            assert!(equation.starts_with("Bond"));
            assert!(with.contains(&"Supports of Upper".to_string()));
        }
        other => panic!("{other:?}"),
    }
}

/// A block of bricks with inner modes from `from` to `to` along x, 10 square, two cells
/// across; faces at its ends as the sides `x0` and `x1`.
fn bricks(from: f64, to: f64, cells: usize) -> Mesh {
    use kangal_field::generate::{box_mixed, linspace, Cell};
    let across = linspace(0.0, 10.0, 2);
    let mut mesh = box_mixed(&linspace(from, to, cells), &across, &across, |_| {
        Cell::Brick
    });
    for (name, x) in [("x0", from), ("x1", to)] {
        let own = mesh.outer_faces().into_iter().filter(|(e, f)| {
            let nodes = mesh.face_nodes(*e as usize, *f as usize).unwrap();
            let on = |n: &u32| (mesh.nodes[*n as usize][0] - x).abs() < 1e-9;
            nodes.iter().all(on)
        });
        let own = own.collect();
        mesh.side_sets.insert(name.into(), own);
    }
    mesh
}

/// Two bodies with the same elements on their shared face move as one body: 40 x 10 x 10,
/// 4 x 2 x 2 bricks, held at one end, 100 N across at the other. 0.011916949265 is from a
/// program of its own.
#[test]
fn bodies_with_the_same_mesh_on_the_shared_face_are_as_one() {
    let steel = Material {
        e: 210_000.0,
        nu: 0.3,
    };
    let end = |parts: Vec<Mesh>| -> f64 {
        let last = parts.len() - 1;
        let mut model = Model::default();
        for (i, mesh) in parts.into_iter().enumerate() {
            let mut problem = Problem::new(steel);
            if i == 0 {
                problem.restrain_set(&mesh, "x0", [true; 3], 0.0).unwrap();
            }
            if i == last {
                problem
                    .traction_on_side_set(&mesh, "x1", [0.0, 0.0, 1.0])
                    .unwrap();
            }
            model.body(format!("Part.{i}"), mesh, problem);
        }
        if last == 1 {
            let faces = [FaceRef::new(0, "x1"), FaceRef::new(1, "x0")];
            let [first, second] = faces;
            model
                .ties
                .push(Tie::new("Bond", first, second, TieKind::Bonded));
        }
        let solved = model.solve().unwrap();
        let mesh = &model.bodies[last].mesh;
        let u = &solved.bodies[last].solution.displacement;
        let tip = &mesh.node_sets["x1"];
        tip.iter().map(|n| u[3 * *n as usize + 2]).sum::<f64>() / tip.len() as f64
    };
    let whole = end(vec![bricks(0.0, 40.0, 4)]);
    let split = end(vec![bricks(0.0, 20.0, 2), bricks(20.0, 40.0, 2)]);
    assert!((split / whole - 1.0).abs() < 1e-9, "{split} for {whole}");
    assert!((whole / 0.011916949265 - 1.0).abs() < 0.01, "{whole}");
}
