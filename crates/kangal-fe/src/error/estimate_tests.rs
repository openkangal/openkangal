// SPDX-License-Identifier: AGPL-3.0-or-later
//! Recovery and error estimate against exact fields.

use super::shape::{gradients, node_place, position, rule, sample_points, sample_weights, shape};
use super::*;
use crate::{solve, Material, Problem, Restraint};
use kangal_field::generate::{box_tet4, linspace};

const MAT: Material = Material { e: 1000.0, nu: 0.3 };

fn go_on() -> bool {
    false
}

/// A cube of `n` cells per side with its inner nodes moved about.
fn cube(n: usize, parabolic: bool) -> Mesh {
    let g = linspace(0.0, 1.0, n);
    let mut mesh = box_tet4(&g, &g, &g);
    let mut seed = 12345u64;
    for p in &mut mesh.nodes {
        if p.iter().all(|x| *x > 1e-9 && *x < 1.0 - 1e-9) {
            for x in p {
                seed = seed
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                *x += 0.3 / n as f64 * ((seed >> 33) as f64 / (1u64 << 31) as f64 - 0.5);
            }
        }
    }
    if parabolic {
        mesh.to_tet10()
    } else {
        mesh
    }
}

/// A flux given as a function of the place, sampled.
fn sampled(mesh: &Mesh, components: usize, f: impl Fn([f64; 3]) -> Vec<f64>) -> Flux {
    let b = &mesh.blocks[0];
    let mut values = Vec::new();
    for e in 0..b.len() {
        for &l in sample_points(b.ty) {
            values.extend(f(position(&mesh.nodes, b.element(e), &shape(b.ty, l))));
        }
    }
    Flux::new(mesh, components, values).unwrap()
}

/// Reference: the mean of `l0^a l1^b l2^c` over a tetrahedron is
/// `3! a! b! c! / (3 + a + b + c)!`.
#[test]
fn quadrature_is_exact_to_degree_five() {
    let fact = |n: i32| (1..=n).map(f64::from).product::<f64>();
    for a in 0..=5 {
        for b in 0..=5 - a {
            for c in 0..=5 - a - b {
                let got: f64 = rule()
                    .iter()
                    .map(|(l, w)| w * l[0].powi(a) * l[1].powi(b) * l[2].powi(c))
                    .sum();
                let want = 6.0 * fact(a) * fact(b) * fact(c) / fact(3 + a + b + c);
                assert!((got - want).abs() < 1e-14, "{a} {b} {c}: {got} {want}");
            }
        }
    }
    assert!(rule().iter().all(|(_, w)| *w > 0.0));
}

#[test]
fn samples_carry_a_linear_field_to_the_nodes() {
    let f = |l: [f64; 4]| 3.0 * l[0] - 2.0 * l[1] + 0.5 * l[2] + 7.0 * l[3];
    let samples: Vec<f64> = sample_points(ElementType::Tet10)
        .iter()
        .map(|&l| f(l))
        .collect();
    for a in 0..10 {
        let l = node_place(a);
        let got: f64 = sample_weights(4, l)
            .iter()
            .zip(&samples)
            .map(|(w, s)| w * s)
            .sum();
        assert!((got - f(l)).abs() < 1e-12);
    }
}

/// A linear field is recovered exactly from linear elements, a full
/// quadratic one from parabolic elements, also at the corners of the part.
#[test]
fn polynomials_are_recovered_exactly() {
    let linear = |p: [f64; 3]| vec![1.0 + 2.0 * p[0] - 3.0 * p[1] + 0.5 * p[2], p[2] - p[0]];
    let square = |p: [f64; 3]| {
        vec![
            1.0 - p[0] + p[0] * p[0] - 2.0 * p[1] * p[2],
            p[0] * p[1] + 3.0 * p[2] * p[2],
        ]
    };
    type Field<'a> = &'a dyn Fn([f64; 3]) -> Vec<f64>;
    for (parabolic, f) in [
        (false, &linear as Field),
        (true, &linear as Field),
        (true, &square as Field),
    ] {
        let mesh = cube(3, parabolic);
        let r = recover_flux(&mesh, &sampled(&mesh, 2, f), &[], &go_on).unwrap();
        let nodal = r.nodal(mesh.nodes.len());
        for (p, got) in mesh.nodes.iter().zip(nodal.chunks(2)) {
            for (g, w) in got.iter().zip(f(*p)) {
                assert!((g - w).abs() < 1e-8, "{p:?}: {g} {w}");
            }
        }
    }
}

/// Parabolic elements hold a linear stress exactly, so nothing is wrong.
#[test]
fn a_linear_stress_has_no_error_in_parabolic_elements() {
    let mesh = cube(3, true);
    let flux = sampled(&mesh, 6, |p| {
        vec![p[0], 2.0 * p[1], -p[2], 0.5, p[0] + p[1], 1.0 - p[2]]
    });
    let e = estimate(
        &mesh,
        &flux,
        &[],
        |_, s| stress_energy(MAT.e, MAT.nu, s),
        &go_on,
    )
    .unwrap();
    assert!(e.norm > 1e-3);
    assert!(e.percent() < 1e-6, "{}", e.percent());
}

/// The dual of a stress equals stress times the strain that causes it.
#[test]
fn stress_energy_matches_the_elastic_matrix() {
    let strain = [1e-3, -2e-3, 5e-4, 3e-4, -7e-4, 1.1e-3];
    let s = MAT
        .d_matrix()
        .map(|row| row.iter().zip(strain).map(|(d, e)| d * e).sum::<f64>());
    let want: f64 = s.iter().zip(strain).map(|(s, e)| s * e).sum();
    assert!((stress_energy(MAT.e, MAT.nu, &s) - want).abs() < 1e-12 * want);
}

/// Displacement and stress of `u = grad(phi)`, `phi = exp(sqrt(2) x) sin y
/// sin z`. The potential is harmonic, so there is no volume change and no
/// body force: an exact solution for any isotropic material.
fn harmonic(p: [f64; 3]) -> ([f64; 3], [f64; 6]) {
    let a = 2f64.sqrt();
    let e = 1e-3 * (a * p[0]).exp();
    let ((sy, cy), (sz, cz)) = (p[1].sin_cos(), p[2].sin_cos());
    let u = [a * sy * sz, cy * sz, sy * cz].map(|x| x * e);
    // Stress is 2 mu times the second derivatives of phi.
    let g = MAT.e / (1.0 + MAT.nu) * e;
    let s = [
        2.0 * sy * sz,
        -sy * sz,
        -sy * sz,
        cy * cz,
        a * sy * cz,
        a * cy * sz,
    ];
    (u, s.map(|x| x * g))
}

/// The estimate against the true error of the harmonic field, and the
/// recovered nodal stress against the plain average.
fn effectivity(n: usize, parabolic: bool, best_share: f64) {
    let mesh = cube(n, parabolic);
    let mut problem = Problem::new(MAT);
    for (i, p) in mesh.nodes.iter().enumerate() {
        if p.iter().any(|x| *x < 1e-9 || *x > 1.0 - 1e-9) {
            for (dof, value) in harmonic(*p).0.into_iter().enumerate() {
                problem.restraints.push(Restraint {
                    node: i as u32,
                    dof: dof as u8,
                    value,
                });
            }
        }
    }
    let solution = solve(&mesh, &problem).unwrap();
    let flux = stress_flux(&mesh, &solution.displacement, |_| MAT.d_matrix()).unwrap();
    let dual = |_: usize, s: &[f64]| stress_energy(MAT.e, MAT.nu, s);
    let found = estimate(&mesh, &flux, &[], dual, &go_on).unwrap();

    let block = &mesh.blocks[0];
    let mut truth = 0.0;
    for e in 0..block.len() {
        let conn = block.element(e);
        for (l, w) in rule() {
            let det = gradients(block.ty, &mesh.nodes, conn, l).unwrap().1;
            let mut s = harmonic(position(&mesh.nodes, conn, &shape(block.ty, l))).1;
            for (k, w) in sample_weights(flux.points(), l)
                .iter()
                .enumerate()
                .take(flux.points())
            {
                for (s, v) in s.iter_mut().zip(flux.at(e, k)) {
                    *s -= w * v;
                }
            }
            truth += w / 6.0 * det * dual(e, &s);
        }
    }
    let index = found.error / truth.sqrt();
    assert!((0.9..1.1).contains(&index), "effectivity {index}");

    let nodal_error = |r: &Recovered| {
        r.nodal(mesh.nodes.len())
            .chunks(6)
            .zip(&mesh.nodes)
            .flat_map(|(s, p)| {
                let want = harmonic(*p).1;
                (0..6).map(move |i| (s[i] - want[i]).powi(2))
            })
            .sum::<f64>()
            .sqrt()
    };
    let average = average_flux(&mesh, &flux, &[]).unwrap();
    let share = nodal_error(found.recovered.as_ref().unwrap()) / nodal_error(&average);
    assert!(share < best_share, "recovered over average {share}");
}

#[test]
fn effectivity_is_near_one_for_linear_elements() {
    effectivity(6, false, 0.9);
}

#[test]
fn effectivity_is_near_one_for_parabolic_elements() {
    effectivity(4, true, 0.6);
}

/// Two bars side by side at the same strain: each has its own constant
/// stress. That jump is right and no error.
#[test]
fn a_material_border_is_no_error() {
    let g = linspace(0.0, 1.0, 4);
    let mesh = box_tet4(&g, &g, &g);
    let block = &mesh.blocks[0];
    let left: Vec<bool> = (0..block.len())
        .map(|e| {
            let c = block.element(e);
            c.iter().map(|&n| mesh.nodes[n as usize][0]).sum::<f64>() < 2.0
        })
        .collect();
    let stiffness = |l: bool| if l { 1.0 } else { 5.0 };
    let regions: Vec<u32> = left.iter().map(|&l| u32::from(l)).collect();
    let flux = Flux::new(&mesh, 1, left.iter().map(|&l| stiffness(l)).collect()).unwrap();
    let dual = |e: usize, s: &[f64]| s[0] * s[0] / stiffness(left[e]);

    let apart = estimate(&mesh, &flux, &regions, dual, &go_on).unwrap();
    assert!(apart.percent() < 1e-9);
    let recovered = apart.recovered.as_ref().unwrap();
    for (e, &l) in left.iter().enumerate() {
        for a in 0..4 {
            assert!((recovered.at(e, a)[0] - stiffness(l)).abs() < 1e-9);
        }
    }
    let mixed = estimate(&mesh, &flux, &[], dual, &go_on).unwrap();
    assert!(mixed.percent() > 5.0);
}

/// Heat goes through the same code: a linear temperature gives a constant
/// flux and no error; a square one is judged wrong in linear elements.
#[test]
fn a_heat_flux_is_a_flux() {
    let mesh = cube(3, false);
    let conductivity = 50.0;
    let of = |t: &dyn Fn([f64; 3]) -> f64| {
        let nodal: Vec<f64> = mesh.nodes.iter().map(|p| t(*p)).collect();
        let flux = gradient_flux(&mesh, &nodal, 1, 3, |s, q| {
            for (q, g) in q.iter_mut().zip(s.gradient[0]) {
                *q = -conductivity * g;
            }
        })
        .unwrap();
        let dual = |_: usize, q: &[f64]| q.iter().map(|q| q * q).sum::<f64>() / conductivity;
        estimate(&mesh, &flux, &[], dual, &go_on).unwrap()
    };
    let linear = of(&|p| 20.0 + 3.0 * p[0] - p[2]);
    // |q|^2 / k over the unit cube: 50 * (9 + 1).
    assert!((linear.norm.powi(2) - 500.0).abs() < 1e-8);
    assert!(linear.percent() < 1e-6);
    assert!(of(&|p| p[0] * p[0]).percent() > 5.0);
}

#[test]
fn doubtful_input_is_refused_by_name() {
    let mesh = cube(2, false);
    let count = mesh.element_count();
    assert_eq!(
        Flux::new(&mesh, 1, vec![0.0; 3]).unwrap_err(),
        EstimateError::WrongSize("the flux values")
    );
    let mut bad = vec![0.0; count];
    bad[7] = f64::NAN;
    assert_eq!(
        Flux::new(&mesh, 1, bad).unwrap_err(),
        EstimateError::NotFinite(7)
    );
    let flux = Flux::new(&mesh, 1, vec![1.0; count]).unwrap();
    let dual = |_: usize, s: &[f64]| s[0] * s[0];
    assert_eq!(
        estimate(&mesh, &flux, &[1, 2], dual, &go_on).unwrap_err(),
        EstimateError::WrongSize("the regions")
    );
    assert_eq!(
        estimate(&mesh, &flux, &[], dual, &|| true).unwrap_err(),
        EstimateError::Stopped
    );
    assert_eq!(
        estimate(&mesh.to_tet10(), &flux, &[], dual, &go_on).unwrap_err(),
        EstimateError::WrongSize("the flux values")
    );
}
