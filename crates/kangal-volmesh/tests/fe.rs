// SPDX-License-Identifier: AGPL-3.0-or-later
//! End to end: B-rep, volume mesh, linear static solve with `kangal-fe`.

mod common;

use common::*;
use glam::DVec3;
use kangal_fe::{solve, Material, Problem};
use kangal_field::{ElementType, TET_EDGES, TET_FACES};
use kangal_volmesh::{mesh_solid, MeshOptions};

const STEEL: Material = Material {
    e: 210_000.0,
    nu: 0.3,
};

/// Cantilever meshed from a B-rep box, fixed at x = 0, shear traction on
/// x = l. Reference: Timoshenko beam, tip deflection
/// `P L^3 / (3 E I) + P L / (kappa G A)` with `kappa = 5/6`; the clamped
/// end of the solid adds a little flexibility of its own (a few tenths of a
/// percent at L/h = 10), so the tolerance is 2 %.
#[test]
fn cantilever_from_a_brep_box() {
    let (l, h, p) = (100.0, 10.0, 1000.0);
    let s = block(l, h, h);
    let x0 = plane_face(&s, [0.0, 5.0, 5.0], [-1.0, 0.0, 0.0]);
    let x1 = plane_face(&s, [l, 5.0, 5.0], [1.0, 0.0, 0.0]);
    let vm = mesh_solid(&s, &MeshOptions::new(2.5)).unwrap();
    report("cantilever", &s, &vm);
    let mesh = &vm.mesh;
    let mut prob = Problem::new(STEEL);
    prob.restrain_set(mesh, &format!("face:{x0}"), [true; 3], 0.0)
        .unwrap();
    prob.traction_on_side_set(mesh, &format!("face:{x1}"), [0.0, -p / (h * h), 0.0])
        .unwrap();
    let sol = solve(mesh, &prob).unwrap();
    let tip = &mesh.node_sets[&format!("face:{x1}")];
    let mean: f64 = tip
        .iter()
        .map(|&n| sol.displacement[3 * n as usize + 1])
        .sum::<f64>()
        / tip.len() as f64;
    let i = h.powi(4) / 12.0;
    let g = STEEL.e / (2.0 * (1.0 + STEEL.nu));
    let bending = p * l.powi(3) / (3.0 * STEEL.e * i);
    let shear = p * l / (5.0 / 6.0 * g * h * h);
    let want = bending + shear;
    let err = (-mean - want).abs() / want;
    println!(
        "cantilever: fem {:.6}, Timoshenko {want:.6} (bending {bending:.6}), rel err {err:.4}",
        -mean
    );
    assert!(err < 0.02);
}

/// The bracket fixed at its two plate holes, a pressure on the outer face
/// of the wall pushing it over the plate. Reference: no closed form; the
/// compliance (work of the load, `p * integral of u_x` over the flat wall)
/// of a displacement-based model rises towards the exact one as the mesh
/// is refined, so the results must settle (convergence).
#[test]
fn bracket_static_converges_under_refinement() {
    let s = bracket();
    let holes = cylinder_faces(&s, 4.0);
    assert_eq!(holes.len(), 2);
    let wall = plane_face(&s, [0.0, -20.0, 40.0], [-1.0, 0.0, 0.0]);
    let pressure = 1.0;
    let mut results = Vec::new();
    for size in [8.0, 4.0, 3.0] {
        let vm = mesh_solid(&s, &MeshOptions::new(size)).unwrap();
        report(&format!("bracket h={size}"), &s, &vm);
        let mesh = &vm.mesh;
        let mut prob = Problem::new(STEEL);
        for &f in &holes {
            prob.restrain_set(mesh, &format!("face:{f}"), [true; 3], 0.0)
                .unwrap();
        }
        prob.pressure_on_side_set(mesh, &format!("face:{wall}"), pressure)
            .unwrap();
        let sol = solve(mesh, &prob).unwrap();
        // Work of the pressure: on a flat Tet10 face the integral of the
        // quadratic field weighs each mid node by A/3 and the corners by
        // zero; on a Tet4 face each corner by A/3.
        let blk = &mesh.blocks[0];
        let quadratic = blk.ty == ElementType::Tet10;
        let mut work = 0.0;
        for &(e, k) in &mesh.side_sets[&format!("face:{wall}")] {
            let c = blk.element(e as usize);
            let f = TET_FACES[k as usize];
            let p = f.map(|i| DVec3::from(mesh.nodes[c[i] as usize]));
            let area = 0.5 * (p[1] - p[0]).cross(p[2] - p[0]).length();
            let nodes: Vec<u32> = if quadratic {
                (0..3)
                    .map(|i| {
                        let (a, b) = (f[i], f[(i + 1) % 3]);
                        let ei = TET_EDGES
                            .iter()
                            .position(|&(x, y)| (x, y) == (a, b) || (y, x) == (a, b))
                            .unwrap();
                        c[4 + ei]
                    })
                    .collect()
            } else {
                f.iter().map(|&i| c[i]).collect()
            };
            for n in nodes {
                work += pressure * area / 3.0 * sol.displacement[3 * n as usize];
            }
        }
        println!("bracket h={size}: work of the pressure {work:.6e}");
        results.push(work);
    }
    // The compliance settles: the finer meshes agree within 0.5 %, and the
    // coarsest one is within 2 % of the finest.
    assert!(rel(results[1], results[2]) < 0.005, "{results:?}");
    assert!(rel(results[0], results[2]) < 0.02, "{results:?}");
    assert!(results[2] > 0.0, "{results:?}");
}
