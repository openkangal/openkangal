// SPDX-License-Identifier: AGPL-3.0-or-later
//! Meshes, laws and short cuts for the tests of the nonlinear engine.

use super::{run, Hardening, Law, NodeRef, Outcome, Study, Watch};
use crate::coupling::Model;
use crate::{Load, Material, Problem, Restraint};
use kangal_field::generate::{box_mixed, box_tet4, linspace, Cell};
use kangal_field::{Mesh, TET_FACES};

pub const YOUNG: f64 = 210_000.0;
pub const POISSON: f64 = 0.3;
pub const YIELD: f64 = 240.0;

/// A block from the origin with `cells` and the side sets `x0 x1 y0 y1 z0
/// z1`, its nodes moved by `map` afterwards.
pub fn block(
    size: [f64; 3],
    cells: [usize; 3],
    parabolic: bool,
    map: impl Fn([f64; 3]) -> [f64; 3],
) -> Mesh {
    let [x, y, z] = [0, 1, 2].map(|k| linspace(0.0, size[k], cells[k]));
    let mut mesh = box_tet4(&x, &y, &z);
    let mut sets: Vec<(String, Vec<(u32, u8)>)> = Vec::new();
    for (k, axis) in ["x", "y", "z"].iter().enumerate() {
        for (end, at) in [("0", 0.0), ("1", size[k])] {
            let on = |&(e, f): &(usize, usize)| {
                let c = mesh.blocks[0].element(e);
                (TET_FACES[f].iter()).all(|&i| (mesh.nodes[c[i] as usize][k] - at).abs() < 1e-9)
            };
            let faces = mesh.boundary_faces(0).into_iter().filter(on);
            let faces = faces.map(|(e, f)| (e as u32, f as u8)).collect();
            sets.push((format!("{axis}{end}"), faces));
        }
    }
    mesh.side_sets.extend(sets);
    if parabolic {
        mesh = mesh.to_tet10();
    }
    mesh.map_nodes(map);
    mesh
}

/// The same with a shape for each cell.
pub fn of_cells(
    size: [f64; 3],
    cells: [usize; 3],
    parabolic: bool,
    cell: impl Fn([usize; 3]) -> Cell,
    map: impl Fn([f64; 3]) -> [f64; 3],
) -> Mesh {
    let [x, y, z] = [0, 1, 2].map(|k| linspace(0.0, size[k], cells[k]));
    let mut mesh = box_mixed(&x, &y, &z, cell);
    for (k, axis) in ["x", "y", "z"].iter().enumerate() {
        for (end, at) in [("0", 0.0), ("1", size[k])] {
            let on = |&(e, f): &(u32, u8)| {
                let nodes = mesh.face_nodes(e as usize, f as usize);
                let mut nodes = nodes.into_iter().flatten();
                nodes.all(|n| (mesh.nodes[n as usize][k] - at).abs() < 1e-9)
            };
            let faces = mesh.outer_faces().into_iter().filter(on).collect();
            mesh.side_sets.insert(format!("{axis}{end}"), faces);
        }
    }
    if parabolic {
        mesh = mesh.to_parabolic();
    }
    mesh.map_nodes(map);
    mesh
}

pub fn straight(p: [f64; 3]) -> [f64; 3] {
    p
}

/// A problem whose material only stands in: the laws count.
pub fn empty() -> Problem {
    Problem::new(Material {
        e: YOUNG,
        nu: POISSON,
    })
}

/// Holds direction `dof` of the nodes of a set at `value`.
pub fn hold(problem: &mut Problem, mesh: &Mesh, set: &str, dof: usize, value: f64) {
    let on = [0, 1, 2].map(|k| k == dof);
    problem.restrain_set(mesh, set, on, value).unwrap();
}

/// Holds one node in one direction.
pub fn pin(problem: &mut Problem, node: u32, dof: u8) {
    problem.restraints.push(Restraint {
        node,
        dof,
        value: 0.0,
    });
}

pub fn one(mesh: Mesh, problem: Problem) -> Model {
    let mut model = Model::default();
    model.body("Part", mesh, problem);
    model
}

pub fn steel() -> Law {
    Law::Elastic {
        young: YOUNG,
        poisson: POISSON,
    }
}

pub fn metal(hardening: Hardening) -> Law {
    Law::Plastic {
        young: YOUNG,
        poisson: POISSON,
        hardening,
    }
}

/// The node nearest to a place.
pub fn nearest(mesh: &Mesh, p: [f64; 3]) -> u32 {
    let away = |n: &[f64; 3]| (0..3).map(|k| (n[k] - p[k]).powi(2)).sum::<f64>();
    let all = mesh.nodes.iter().enumerate();
    all.min_by(|a, b| away(a.1).total_cmp(&away(b.1)))
        .unwrap()
        .0 as u32
}

pub fn watch_node(study: &mut Study, p: [f64; 3]) {
    let node = nearest(&study.model.bodies[0].mesh, p);
    study.watched.push(NodeRef { body: 0, node });
}

pub fn compute(study: &Study) -> Outcome {
    run(
        study,
        &mut Watch {
            progress: &mut |_| true,
            stopped: &|| false,
            memory: usize::MAX,
        },
    )
    .unwrap()
}

pub fn close(got: f64, want: f64, part: f64, what: &str) {
    assert!(
        (got - want).abs() <= part * want.abs(),
        "{what}: {got} is not {want}"
    );
}

/// The force over the boundary faces of a set, spread evenly.
pub fn force_on(problem: &mut Problem, mesh: &Mesh, set: &str, force: [f64; 3]) {
    problem.force_on_side_set(mesh, set, force).unwrap();
}

pub fn pressure_on(problem: &mut Problem, mesh: &Mesh, set: &str, pressure: f64) {
    for &(element, face) in &mesh.side_sets[set] {
        problem.loads.push(Load::Pressure {
            element: element as usize,
            face: face as usize,
            pressure,
        });
    }
}
