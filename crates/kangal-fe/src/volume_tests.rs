// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies that hardly change their volume against closed forms.

use super::*;
use crate::conditions::test_parts::{block, faces, ring};
use crate::conditions::{
    element_stresses, thermal_load, PerElement, Temperatures, ThermalMaterial,
};
use crate::error::{stress_energy, stress_flux};
use crate::{load_vector, recover, solve, strain_energy, Load, Material, Prestress, Problem};
use kangal_field::generate::linspace;
use std::f64::consts::FRAC_PI_2;

const YOUNG: f64 = 10.0;

fn rubber(nu: f64) -> Material {
    Material { e: YOUNG, nu }
}

/// A quarter of a tube 10 to 20 under a pressure of 1 in the bore, held along
/// its axis.
fn tube(nu: f64) -> (Mesh, Problem) {
    let mesh = ring(&linspace(10.0, 20.0, 8), [0.0, FRAC_PI_2], 10, 2.0);
    let mut problem = Problem::new(rubber(nu));
    for (set, way) in [
        ("y0", [0.0, 1.0, 0.0]),
        ("y1", [1.0, 0.0, 0.0]),
        ("z0", [0.0, 0.0, 1.0]),
        ("z1", [0.0, 0.0, 1.0]),
    ] {
        let on = mesh.node_sets[set].iter();
        problem.slides.extend(on.map(|&n| (n, way)));
    }
    let bore = faces(&mesh, "x0").into_iter();
    problem.loads.extend(bore.map(|(e, f)| Load::Pressure {
        element: e as usize,
        face: f as usize,
        pressure: 1.0,
    }));
    (mesh, problem)
}

/// Lamé: radial -1 and hoop 5/3 at the bore, 0 and 2/3 outside, for every
/// Poisson's ratio; the bore widens by
/// `(1 + nu) / (3 E) ((1 - 2 nu) a + b² / a)`.
#[test]
fn a_thick_tube_has_the_right_stresses_up_to_poisson_one_half() {
    for nu in [0.3, 0.44, 0.46, 0.49, 0.499, 0.4999, 0.499_999] {
        let (mesh, problem) = tube(nu);
        let u = solve(&mesh, &problem).unwrap();
        let s = recover(&mesh, &problem, &u).unwrap();
        for (set, radius, hoop, radial) in
            [("x0", 10.0, 5.0 / 3.0, -1.0), ("x1", 20.0, 2.0 / 3.0, 0.0)]
        {
            for &n in &mesh.node_sets[set] {
                let p = mesh.nodes[n as usize];
                let (c, k) = (p[0] / radius, p[1] / radius);
                let own = s.nodal[n as usize];
                let across = own[0] * c * c + own[1] * k * k + 2.0 * own[5] * c * k;
                let around = own[0] * k * k + own[1] * c * c - 2.0 * own[5] * c * k;
                assert!((across - radial).abs() < 0.05, "{nu} {set}: {across}");
                assert!((around - hoop).abs() < 0.05, "{nu} {set}: {around}");
            }
        }
        let wider = (1.0 + nu) / (3.0 * YOUNG) * ((1.0 - 2.0 * nu) * 10.0 + 40.0);
        for &n in &mesh.node_sets["x0"] {
            let d = &u.displacement[3 * n as usize..][..2];
            let got = d[0].hypot(d[1]);
            assert!((got / wider - 1.0).abs() < 0.005, "{nu}: {got} for {wider}");
        }
    }
}

/// `s = 6 M / (b h²)` over a bar bent by its ends, two elements across: the
/// mean stress changes over the height and is right at the surface too.
#[test]
fn a_bent_bar_keeps_its_stress_at_the_surface() {
    let mesh = block([20.0, 2.0, 4.0], [20, 2, 4], true);
    let mut problem = Problem::new(rubber(0.499));
    let slope = 0.01;
    // The exact motion of pure bending on both ends, free between them.
    let nu = 0.499;
    for (n, p) in mesh.nodes.iter().enumerate() {
        if p[0] > 1e-9 && p[0] < 20.0 - 1e-9 {
            continue;
        }
        let (x, y, z) = (p[0], p[1] - 1.0, p[2] - 2.0);
        let way = [
            slope * x * z,
            -nu * slope * y * z,
            -0.5 * slope * (x * x + nu * (z * z - y * y)),
        ];
        for (dof, value) in way.into_iter().enumerate() {
            let (node, dof) = (n as u32, dof as u8);
            problem
                .restraints
                .push(crate::Restraint { node, dof, value });
        }
    }
    let u = solve(&mesh, &problem).unwrap();
    let s = recover(&mesh, &problem, &u).unwrap();
    for (n, p) in mesh.nodes.iter().enumerate() {
        if (p[0] - 10.0).abs() > 3.0 {
            continue;
        }
        let want = YOUNG * slope * (p[2] - 2.0);
        let most = YOUNG * slope * 2.0;
        let own = s.nodal[n];
        assert!((own[0] - want).abs() < 0.1 * most, "{p:?}: {own:?}");
        assert!(
            own[1].abs().max(own[2].abs()) < 0.1 * most,
            "{p:?}: {own:?}"
        );
    }
}

/// Warmed with nothing in its way it grows and carries nothing, evenly warm or
/// warmer from one end to the other.
#[test]
fn a_free_body_grows_without_stress() {
    let mesh = block([6.0, 2.0, 2.0], [3, 2, 2], true);
    let m = ThermalMaterial::isotropic(rubber(0.499), 1e-4);
    for rise in [|_: &[f64; 3]| 50.0, |p: &[f64; 3]| 10.0 * p[0]] {
        let warm: Vec<f64> = mesh.nodes.iter().map(rise).collect();
        let warm = Temperatures {
            at_nodes: &warm,
            reference: 0.0,
        };
        let mut problem = Problem::new(rubber(0.499));
        let load = thermal_load(&mesh, PerElement::One(m), warm).unwrap();
        problem.loads = load.to_loads();
        // Three corners hold it without strain.
        let at = |p: [f64; 3]| crate::conditions::test_parts::node_near(&mesh, p);
        let ends = [at([0.0; 3]), at([6.0, 0.0, 0.0]), at([0.0, 2.0, 0.0])];
        for (node, dofs) in ends.into_iter().zip([[0, 1, 2], [1, 2, 9], [2, 9, 9]]) {
            let own = dofs.into_iter().filter(|d| *d < 3);
            problem.restraints.extend(own.map(|dof| crate::Restraint {
                node,
                dof,
                value: 0.0,
            }));
        }
        let u = solve(&mesh, &problem).unwrap().displacement;
        let s = element_stresses(&mesh, PerElement::One(m), Some(warm), &u).unwrap();
        let s = s.averaged(&mesh).unwrap().nodal;
        let most = s.iter().flatten().fold(0.0f64, |a, v| a.max(v.abs()));
        // Held back it would carry 25.
        assert!(most < 1e-7, "{most}");
    }
}

/// Stiffness, energy, stress and its error speak of the same element: exactly
/// where its edges are straight.
#[test]
fn energy_and_error_belong_to_the_stiffness() {
    let mesh = block([6.0, 2.0, 2.0], [3, 1, 1], true);
    let mut problem = Problem::new(rubber(0.499));
    problem.restrain_set(&mesh, "x0", [true; 3], 0.0).unwrap();
    let force = [0.1, 0.0, -0.2];
    let ends = mesh.node_sets["x1"].iter();
    let ends = ends.map(|&node| Load::Nodal { node, force });
    problem.loads.extend(ends);
    let u = solve(&mesh, &problem).unwrap().displacement;
    let f = load_vector(&mesh, &problem).unwrap();
    let work: f64 = f.iter().zip(&u).map(|(f, u)| 0.5 * f * u).sum();
    let energy = strain_energy(&mesh, problem.material, &u).unwrap();
    assert!((energy / work - 1.0).abs() < 1e-7, "{energy} {work}");
    let flux = stress_flux(&mesh, &u, |_| problem.material.d_matrix()).unwrap();
    let dual = |_: usize, s: &[f64]| stress_energy(YOUNG, 0.499, s);
    let found = crate::error::estimate(&mesh, &flux, &[], dual, &|| false).unwrap();
    assert!((found.norm.powi(2) / (2.0 * work) - 1.0).abs() < 1e-7);

    let (mesh, problem) = tube(0.499);
    let u = solve(&mesh, &problem).unwrap().displacement;
    let flux = stress_flux(&mesh, &u, |_| problem.material.d_matrix()).unwrap();
    let found = crate::error::estimate(&mesh, &flux, &[], dual, &|| false).unwrap();
    assert!(found.percent() < 3.0, "{}", found.percent());
}

/// An even pull stands behind a mode or a buckling load with its own stress.
#[test]
fn an_even_pull_stiffens_by_its_stress() {
    let mesh = block([6.0, 2.0, 2.0], [2, 1, 1], true);
    let (nu, strain) = (0.499, 0.01);
    let pulled = |p: &[f64; 3]| [strain * p[0], -nu * strain * p[1], -nu * strain * p[2]];
    let state = Prestress {
        displacement: mesh.nodes.iter().flat_map(pulled).collect(),
        ..Prestress::default()
    };
    let material = rubber(nu);
    let all = crate::element_geometrics(&mesh, &material, &state).unwrap();
    for (e, k) in all.enumerate() {
        let k = k.unwrap();
        // The work on a motion that turns the axis: `s V` for `v = x`.
        let conn = mesh.blocks[0].element(e);
        let x = |a: usize| mesh.nodes[conn[a] as usize][0];
        let mut work = 0.0;
        for a in 0..10 {
            for b in 0..10 {
                work += x(a) * k[10 * a + b] * x(b);
            }
        }
        let volume = mesh.tet_volume([conn[0], conn[1], conn[2], conn[3]]);
        assert!((work / (YOUNG * strain * volume) - 1.0).abs() < 1e-8);
    }
}

/// Only what is stiff against an even pressure counts, not a stiff fibre.
#[test]
fn a_stiff_fibre_does_not_keep_the_volume() {
    assert!(keeps_volume(&rubber(0.45).d_matrix()));
    assert!(!keeps_volume(&rubber(0.44).d_matrix()));
    let mut fibre = rubber(0.3).d_matrix();
    fibre[0][0] += 1000.0 * YOUNG;
    assert!(!keeps_volume(&fibre));
    assert!(!keeps_volume(&[[0.0; 6]; 6]));
}
