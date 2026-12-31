// SPDX-License-Identifier: AGPL-3.0-or-later
//! Elements of every shape against what is known: constant strain on meshes
//! pushed out of shape, rigid motions, volumes, and a beam that bends.

use super::test_solve::Case;
use super::*;
use crate::Material;
use kangal_field::generate::{box_mixed, linspace, Cell};
use kangal_field::solid::{node_place, Solid};
use kangal_field::vec3::{cross, times, V3};
use kangal_field::{ElementType, Mesh};

const MAT: Material = Material { e: 1000.0, nu: 0.3 };

/// A block of 4 x 2 x 2 cells of one kind, or of all that meet.
fn block(cell: Option<Cell>) -> Mesh {
    let half = linspace(0.0, 2.0, 2);
    let all = [Cell::Brick, Cell::Wedges, Cell::Joint, Cell::Tets];
    box_mixed(&linspace(0.0, 4.0, 4), &half, &half, |[i, _, _]| {
        cell.unwrap_or(all[i])
    })
}

/// Pushes the inside out of shape; the sides stay flat.
fn push(mesh: &mut Mesh) {
    mesh.map_nodes(|[x, y, z]| {
        let bow = x * (4.0 - x) * y * (2.0 - y) * z * (2.0 - z) / 4.0;
        [x + 0.15 * bow, y - 0.12 * bow, z + 0.1 * bow]
    });
}

fn on_side([x, y, z]: V3) -> bool {
    let at = |v: f64, end: f64| v.abs() < 1e-9 || (v - end).abs() < 1e-9;
    at(x, 4.0) || at(y, 2.0) || at(z, 2.0)
}

/// Patch test: a displacement that is linear in the place, given on the skin,
/// has to come out inside with its constant strain. Bent faces too.
#[test]
fn a_constant_strain_comes_out_of_every_shape() {
    let a = [
        [1e-3, 2e-4, -3e-4],
        [5e-4, -2e-3, 1e-4],
        [-1e-4, 4e-4, 3e-3],
    ];
    let want = [
        a[0][0],
        a[1][1],
        a[2][2],
        a[1][2] + a[2][1],
        a[0][2] + a[2][0],
        a[0][1] + a[1][0],
    ];
    let kinds = [Cell::Brick, Cell::Wedges, Cell::Joint, Cell::Tets].map(Some);
    for cell in kinds.into_iter().chain([None]) {
        for parabolic in [false, true] {
            let mut mesh = block(cell);
            if parabolic {
                // Bent afterwards: the middle nodes leave the middles.
                mesh = mesh.to_parabolic();
            }
            push(&mut mesh);
            let mut case = Case::new(&mesh, MAT);
            for (n, p) in mesh.nodes.iter().enumerate() {
                if on_side(*p) {
                    let u = times(&a, *p);
                    (0..3).for_each(|k| {
                        case.held.insert((n as u32, k), u[k]);
                    });
                }
            }
            let u = case.solve();
            for (u, p) in u.iter().zip(&mesh.nodes) {
                let exact = times(&a, *p);
                let off = (0..3).map(|k| (u[k] - exact[k]).abs());
                assert!(
                    off.fold(0.0, kangal_field::larger) < 1e-12,
                    "{cell:?} {p:?}"
                );
            }
            for strain in case.strains(&u) {
                for (e, w) in strain.iter().zip(want) {
                    assert!((e - w).abs() < 1e-11, "{cell:?} {parabolic}: {strain:?}");
                }
            }
        }
    }
}

/// The same from forces: pulled at both ends, a block of all shapes gets the
/// stress `p` and nothing else.
#[test]
fn a_pulled_block_of_all_shapes_is_even() {
    for mut mesh in [block(None), block(None).to_parabolic()] {
        push(&mut mesh);
        let mut case = Case::new(&mesh, MAT);
        case.load(FaceValue::Traction([5.0, 0.0, 0.0]), |p| p[0] > 4.0 - 1e-9);
        for (n, p) in mesh.nodes.iter().enumerate() {
            for k in 0..3 {
                if p[k].abs() < 1e-9 {
                    case.held.insert((n as u32, k), 0.0);
                }
            }
        }
        let u = case.solve();
        for (u, p) in u.iter().zip(&mesh.nodes) {
            let want = [5e-3 * p[0], -1.5e-3 * p[1], -1.5e-3 * p[2]];
            assert!((0..3).all(|k| (u[k] - want[k]).abs() < 1e-12), "{p:?}");
        }
    }
}

fn bent(ty: ElementType) -> Solid {
    let nodes = (0..ty.node_count()).map(|n| {
        let [r, s, t] = node_place(ty, n);
        [
            r + 0.1 * s * t,
            s + 0.08 * r * r - 0.1 * r * t,
            1.2 * t + 0.1 * r * s,
        ]
    });
    Solid::new(ty, nodes)
}

fn product(k: &[f64], u: &[f64]) -> Vec<f64> {
    let rows = k.chunks_exact(u.len());
    rows.map(|row| row.iter().zip(u).map(|(k, u)| k * u).sum())
        .collect()
}

/// A body that moves as a whole feels nothing, the matrix is symmetric, and
/// every other motion takes work.
#[test]
fn stiffness_knows_rigid_motions_and_only_these() {
    let d = MAT.d_matrix();
    for ty in ElementType::ALL {
        let solid = bent(ty);
        for k in [stiffness(&solid, &d), plain_stiffness(&solid, &d)] {
            let k = k.unwrap();
            let size = 3 * solid.count();
            for i in 0..size {
                for j in 0..i {
                    assert!((k[i * size + j] - k[j * size + i]).abs() < 1e-9);
                }
            }
            let nodes = &solid.x[..solid.count()];
            let mut rigid = Vec::new();
            for axis in 0..3 {
                let mut one = [0.0; 3];
                one[axis] = 1.0;
                rigid.push(nodes.iter().flat_map(|_| one).collect::<Vec<f64>>());
                rigid.push(nodes.iter().flat_map(|p| cross(one, *p)).collect());
            }
            for u in &rigid {
                let force = product(&k, u);
                assert!(force.iter().all(|f| f.abs() < 1e-9), "{ty:?}");
            }
            // With the six motions made stiff, all pivots are above zero.
            let mut held = k.clone();
            for u in &rigid {
                for i in 0..size {
                    for j in 0..size {
                        held[i * size + j] += 1000.0 * u[i] * u[j];
                    }
                }
            }
            for c in 0..size {
                let pivot = held[c * size + c];
                assert!(pivot > 1e-3, "{ty:?} {c}: {pivot}");
                for r in c + 1..size {
                    let part = held[r * size + c] / pivot;
                    for j in c..size {
                        held[r * size + j] -= part * held[c * size + j];
                    }
                }
            }
        }
    }
}

#[test]
fn mass_and_pressure_add_up() {
    for ty in ElementType::ALL {
        let solid = bent(ty);
        let sum: f64 = mass(&solid).unwrap().iter().sum();
        assert!((sum / solid.volume() - 1.0).abs() < 1e-3, "{ty:?}");
        // A pressure all round has no resultant and no moment.
        let (mut force, mut moment) = ([0.0; 3], [0.0; 3]);
        for face in 0..ty.faces().len() {
            let all = face_forces(&solid, face, FaceValue::Pressure(2.0)).unwrap();
            for (f, x) in all.into_iter().zip(solid.x) {
                let turn = cross(x, f);
                for k in 0..3 {
                    force[k] += f[k];
                    moment[k] += turn[k];
                }
            }
        }
        let none = |v: V3| v.iter().all(|v| v.abs() < 1e-12);
        assert!(none(force) && none(moment), "{ty:?} {force:?} {moment:?}");
        assert!(face_forces(&solid, 9, FaceValue::Pressure(2.0)).is_none());
    }
}

/// A cantilever of 100 x 10 x 10 with one layer of bricks and a force at its
/// end (Timoshenko, with the shear coefficient 5/6).
#[test]
fn one_layer_of_bricks_bends_like_a_beam() {
    let [length, high, force]: [f64; 3] = [100.0, 10.0, 10.0];
    let bending = 4.0 * force * length.powi(3) / (MAT.e * high.powi(4));
    let shear = force * length * 2.0 * (1.0 + MAT.nu) / (MAT.e * high * high * 5.0 / 6.0);
    let want = bending + shear;
    let end = [0.0, high];
    let mesh = box_mixed(&linspace(0.0, length, 12), &end, &end, |_| Cell::Brick);
    let deflection = |plain: bool| {
        let mut case = Case::new(&mesh, MAT);
        if plain {
            case.matrix = &plain_stiffness;
        }
        case.load(
            FaceValue::Traction([0.0, 0.0, force / (high * high)]),
            |p| p[0] > length - 1e-9,
        );
        for n in &mesh.node_sets["x0"] {
            case.held.insert((*n, 0), 0.0);
            case.held.insert((*n, 2), 0.0);
        }
        // Along the width only the whole beam is held.
        case.held.insert((mesh.node_sets["x0"][0], 1), 0.0);
        let u = case.solve();
        let tip = &mesh.node_sets["x1"];
        tip.iter().map(|n| u[*n as usize][2]).sum::<f64>() / tip.len() as f64
    };
    let bricks = deflection(false);
    assert!((bricks / want - 1.0).abs() < 0.01, "{bricks} for {want}");
    // Without the inner modes the same mesh is far too stiff.
    let plain = deflection(true);
    assert!(plain < 0.85 * want, "{plain} for {want}");
}
