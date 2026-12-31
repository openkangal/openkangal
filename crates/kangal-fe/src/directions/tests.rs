// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use crate::{
    load_vector, modes, recover, solve, solve_with, strain_energy, Load, Material, Problem,
    Restraint, SolveOptions,
};
use kangal_field::generate::{box_tet4, linspace};

type M6 = [[f64; 6]; 6];

const STEEL: Material = Material {
    e: 210_000.0,
    nu: 0.3,
};

fn bar(length: f64, along: usize) -> Mesh {
    let line = |l: f64, n: usize| linspace(0.0, l, n);
    box_tet4(&line(length, along), &line(4.0, 1), &line(3.0, 1)).to_tet10()
}

fn node_at(mesh: &Mesh, at: [f64; 3]) -> u32 {
    let near = |p: &[f64; 3]| (0..3).all(|k| (p[k] - at[k]).abs() < 1e-9);
    mesh.nodes.iter().position(near).unwrap() as u32
}

/// Holds a bar of `length` against its motions as a whole and nothing else.
fn just_held(mesh: &Mesh, length: f64, problem: &mut Problem) {
    let hold = [
        ([0.0, 0.0, 0.0], [true, true, true]),
        ([length, 0.0, 0.0], [false, true, true]),
        ([0.0, 4.0, 0.0], [false, false, true]),
    ];
    for (at, dofs) in hold {
        let node = node_at(mesh, at);
        let own = (0u8..).zip(dofs).filter(|d| d.1).map(|(dof, _)| Restraint {
            node,
            dof,
            value: 0.0,
        });
        problem.restraints.extend(own);
    }
}

/// Loads the end at `x` with a force per area.
fn pulled(mesh: &Mesh, problem: &mut Problem, x: f64, traction: [f64; 3]) {
    let there = |c: &[[f64; 3]]| c.iter().all(|p| (p[0] - x).abs() < 1e-9);
    problem.traction_on_faces(mesh, traction, there);
}

fn near(got: f64, want: f64, part: f64) {
    assert!((got / want - 1.0).abs() < part, "{got} {want}");
}

/// The middle of the corners of element `e`.
fn middle(mesh: &Mesh, e: usize) -> [f64; 3] {
    let conn = mesh.blocks[0].element(e);
    std::array::from_fn(|k| (0..4).map(|a| mesh.nodes[conn[a] as usize][k]).sum::<f64>() / 4.0)
}

/// Constants that are the same everywhere give what one material gives.
#[test]
fn even_constants_are_one_material() {
    let mesh = bar(20.0, 4);
    let mut even = Problem::new(STEEL);
    even.restrain_set(&mesh, "x0", [true; 3], 0.0).unwrap();
    pulled(&mesh, &mut even, 20.0, [5.0, 0.0, -2.0]);
    let each = vec![STEEL.d_matrix(); mesh.blocks[0].len()];
    let placed = Arc::new(Placed::new(&mesh, &each, None).unwrap());
    let own = Problem {
        placed: Some(placed.clone()),
        ..even.clone()
    };
    let (a, b) = (solve(&mesh, &even).unwrap(), solve(&mesh, &own).unwrap());
    let most = a.displacement.iter().fold(0.0f64, |m, u| m.max(u.abs()));
    for (a, b) in a.displacement.iter().zip(&b.displacement) {
        assert!((a - b).abs() < 1e-9 * most);
    }
    let stress = |p: &Problem| recover(&mesh, p, &b).unwrap().nodal;
    for (a, b) in stress(&even)
        .iter()
        .flatten()
        .zip(stress(&own).iter().flatten())
    {
        assert!((a - b).abs() < 1e-8 * 100.0);
    }
    let energy = strain_energy(&mesh, STEEL, &a.displacement).unwrap();
    near(
        placed.energy(&mesh, &a.displacement).unwrap(),
        energy,
        1e-12,
    );
    let vibrating = |p: &Problem| {
        let found = modes(&mesh, p, 7.85e-9, 2, &SolveOptions::default()).unwrap();
        found.modes.iter().map(|m| m.omega2).collect::<Vec<_>>()
    };
    for (a, b) in vibrating(&even).iter().zip(vibrating(&own)) {
        near(b, *a, 1e-8);
    }
    let never = || false;
    let error = placed.error(&mesh, &a.displacement, &never).unwrap();
    near(error.norm * error.norm / 2.0, energy, 0.05);
}

/// Stiffness for the nine constants with the material axis 1 turned by
/// `angle` from x towards y.
fn turned(e: [f64; 3], nu: [f64; 3], g: [f64; 3], angle: f64) -> M6 {
    // Compliance of a material turned about z, built from its own by the
    // turning of strains and stresses.
    let own: M6 = {
        let mut s = [[0.0; 6]; 6];
        for i in 0..3 {
            s[i][i] = 1.0 / e[i];
            s[i + 3][i + 3] = 1.0 / g[i];
        }
        // nu: yz, xz, xy.
        for (i, j, nu) in [(1, 2, nu[0]), (0, 2, nu[1]), (0, 1, nu[2])] {
            s[i][j] = -nu / e[i];
            s[j][i] = s[i][j];
        }
        s
    };
    let (c, s) = (angle.cos(), angle.sin());
    // Stresses along the own axes from those along x, y, z.
    let t: M6 = [
        [c * c, s * s, 0.0, 0.0, 0.0, 2.0 * c * s],
        [s * s, c * c, 0.0, 0.0, 0.0, -2.0 * c * s],
        [0.0, 0.0, 1.0, 0.0, 0.0, 0.0],
        [0.0, 0.0, 0.0, c, -s, 0.0],
        [0.0, 0.0, 0.0, s, c, 0.0],
        [-c * s, c * s, 0.0, 0.0, 0.0, c * c - s * s],
    ];
    let mut compliance = [[0.0; 6]; 6];
    for (a, row) in compliance.iter_mut().enumerate() {
        for (b, out) in row.iter_mut().enumerate() {
            for p in 0..6 {
                for q in 0..6 {
                    *out += t[p][a] * own[p][q] * t[q][b];
                }
            }
        }
    }
    inverse(&compliance)
}

fn inverse(a: &M6) -> M6 {
    let l = factor(a).unwrap();
    let mut out = [[0.0; 6]; 6];
    for k in 0..6 {
        let mut x: [f64; 6] = std::array::from_fn(|i| f64::from(u8::from(i == k)));
        for i in 0..6 {
            x[i] = (x[i] - (0..i).map(|j| l[i][j] * x[j]).sum::<f64>()) / l[i][i];
        }
        for i in (0..6).rev() {
            x[i] = (x[i] - (i + 1..6).map(|j| l[j][i] * x[j]).sum::<f64>()) / l[i][i];
        }
        for i in 0..6 {
            out[i][k] = x[i];
        }
    }
    out
}

/// A strip pulled at an angle to its grain (R. M. Jones, Mechanics of
/// Composite Materials, chapter 2): how much it gets longer and
/// how far it is sheared.
#[test]
fn a_strip_pulled_at_an_angle_to_the_grain() {
    let (e, nu, g) = (
        [11_000.0, 900.0, 500.0],
        [0.3, 0.4, 0.37],
        [60.0, 700.0, 750.0],
    );
    let length = 20.0;
    let mesh = bar(length, 3);
    let pull = 6.0;
    for degrees in [0.0f64, 20.0, 45.0, 90.0] {
        let angle = degrees.to_radians();
        let own = vec![turned(e, nu, g, angle); mesh.blocks[0].len()];
        let mut problem = Problem {
            placed: Some(Arc::new(Placed::new(&mesh, &own, None).unwrap())),
            ..Problem::new(Material { e: e[0], nu: 0.3 })
        };
        pulled(&mesh, &mut problem, length, [pull, 0.0, 0.0]);
        pulled(&mesh, &mut problem, 0.0, [-pull, 0.0, 0.0]);
        just_held(&mesh, length, &mut problem);
        let found = solve(&mesh, &problem).unwrap();
        let (c, s) = (angle.cos(), angle.sin());
        let mixed = 1.0 / g[2] - 2.0 * nu[2] / e[0];
        let along = c.powi(4) / e[0] + s.powi(4) / e[1] + mixed * s * s * c * c;
        let end = node_at(&mesh, [length, 0.0, 0.0]) as usize;
        near(found.displacement[3 * end], pull * along * length, 1e-8);
        let shear = (2.0 / e[0] + 2.0 * nu[2] / e[0] - 1.0 / g[2]) * s * c.powi(3)
            - (2.0 / e[1] + 2.0 * nu[2] / e[0] - 1.0 / g[2]) * s.powi(3) * c;
        let up = node_at(&mesh, [0.0, 4.0, 0.0]) as usize;
        // The lower edge stays on x, so the shear moves the upper one along it.
        let got = found.displacement[3 * up] / 4.0;
        assert!((got - pull * shear).abs() < 1e-8 * pull / e[1], "{degrees}");
        for s in recover(&mesh, &problem, &found).unwrap().nodal {
            assert!((s[0] - pull).abs() < 1e-6 && s[5].abs() < 1e-6);
        }
    }
}

/// A bar whose stiffness falls straight from one end to the other gets longer
/// by the integral of the force over the stiffness.
#[test]
fn a_bar_softer_at_its_hot_end() {
    let (length, falls) = (100.0, 0.5);
    let mesh = bar(length, 40);
    let of = |e: usize| Material {
        e: STEEL.e * (1.0 - falls * middle(&mesh, e)[0] / length),
        nu: 0.0,
    };
    let own: Vec<M6> = (0..mesh.blocks[0].len())
        .map(|e| of(e).d_matrix())
        .collect();
    let mut problem = Problem {
        placed: Some(Arc::new(Placed::new(&mesh, &own, None).unwrap())),
        ..Problem::new(STEEL)
    };
    problem.restrain_set(&mesh, "x0", [true; 3], 0.0).unwrap();
    pulled(&mesh, &mut problem, length, [100.0, 0.0, 0.0]);
    let found = solve(&mesh, &problem).unwrap();
    let end = &mesh.node_sets["x1"];
    let mean = end.iter().map(|n| found.displacement[3 * *n as usize]);
    let mean = mean.sum::<f64>() / end.len() as f64;
    let want = 100.0 * length / STEEL.e * (1.0 / (1.0 - falls)).ln() / falls;
    near(mean, want, 1e-3);
}

fn with_free_load(mesh: &Mesh, problem: &mut Problem) {
    let own = problem.placed.clone().unwrap().free_load(mesh).unwrap();
    let nodal = (0u32..)
        .zip(own.chunks_exact(3))
        .map(|(node, f)| Load::Nodal {
            node,
            force: [f[0], f[1], f[2]],
        });
    problem.loads.extend(nodal);
}

/// A body that nothing hinders takes its strain, whatever its directions, and
/// has neither stress nor energy; the forces that stand for it hold balance.
#[test]
fn a_free_body_takes_its_strain_without_stress() {
    let length = 20.0;
    let mesh = bar(length, 3);
    let own = turned(
        [140_000.0, 9000.0, 9000.0],
        [0.4, 0.3, 0.3],
        [3000.0, 5000.0, 5000.0],
        0.6,
    );
    let strain = [1e-3, 4e-3, 2e-3, 0.0, 0.0, -1.5e-3];
    let each = vec![own; mesh.blocks[0].len()];
    let free = vec![strain; mesh.nodes.len()];
    let placed = Arc::new(Placed::new(&mesh, &each, Some(&free)).unwrap());
    let mut problem = Problem {
        placed: Some(placed.clone()),
        ..Problem::new(STEEL)
    };
    with_free_load(&mesh, &mut problem);
    let sum = load_vector(&mesh, &problem).unwrap();
    let largest = sum.iter().fold(0.0f64, |m, f| m.max(f.abs()));
    for k in 0..3 {
        let all: f64 = sum.iter().skip(k).step_by(3).sum();
        assert!(all.abs() < 1e-10 * largest);
    }
    just_held(&mesh, length, &mut problem);
    let found = solve_with(&mesh, &problem, &SolveOptions::default()).unwrap();
    let end = node_at(&mesh, [length, 0.0, 0.0]) as usize;
    near(found.displacement[3 * end], strain[0] * length, 1e-9);
    let up = node_at(&mesh, [0.0, 4.0, 0.0]) as usize;
    near(found.displacement[3 * up], strain[5] * 4.0, 1e-9);
    for s in recover(&mesh, &problem, &found).unwrap().nodal {
        assert!(s.iter().all(|s| s.abs() < 1e-6), "{s:?}");
    }
    let energy = placed.energy(&mesh, &found.displacement).unwrap();
    assert!(energy.abs() < 1e-12);
    // The same from the forces: a free body gives back all of it.
    let force = placed.free_load(&mesh).unwrap();
    let along = force.iter().zip(&found.displacement);
    let work: f64 = along.map(|(f, u)| f * u).sum();
    near(placed.free_energy(&mesh).unwrap(), 0.5 * work, 1e-8);
    // What only moves about this state has no strain of its own.
    assert!(!placed.unstrained().is_strained());
}

/// Laws for another mesh, or that give way without a force, are refused.
#[test]
fn what_cannot_be_is_refused() {
    let mesh = bar(20.0, 2);
    let count = mesh.blocks[0].len();
    let sound = vec![STEEL.d_matrix(); count];
    let mut soft = sound.clone();
    soft[1][3][3] = 0.0;
    let got = |d: &[M6]| Placed::new(&mesh, d, None).map(|_| ()).unwrap_err();
    assert_eq!(got(&soft), FeError::BadMaterial);
    assert_eq!(got(&sound[1..]), FeError::BadReference);
    let few = vec![[0.0; 6]; 3];
    let got = Placed::new(&mesh, &sound, Some(&few)).map(|_| ());
    assert_eq!(got.unwrap_err(), FeError::BadReference);
}
