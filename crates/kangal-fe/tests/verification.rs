// SPDX-License-Identifier: AGPL-3.0-or-later
//! Verification of the linear elastic solver against closed-form references.

use kangal_fe::{
    load_vector, modes, recover, solve, FeError, Load, Material, Problem, Restraint, SolveOptions,
};
use kangal_field::generate::{box_tet4, linspace};
use kangal_field::Mesh;

const MAT: Material = Material { e: 1000.0, nu: 0.3 };

fn relerr(got: f64, want: f64) -> f64 {
    (got - want).abs() / want.abs().max(1e-300)
}

/// Move interior corner nodes by a deterministic pseudo-random amount so the
/// mesh is irregular (straight-sided).
fn perturb_interior(mesh: &mut Mesh, lo: [f64; 3], hi: [f64; 3], amp: f64) {
    let mut seed = 12345u64;
    let mut rnd = || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((seed >> 33) as f64 / (1u64 << 31) as f64) - 0.5
    };
    for p in &mut mesh.nodes {
        let inside = (0..3).all(|i| p[i] > lo[i] + 1e-9 && p[i] < hi[i] - 1e-9);
        if inside {
            for c in p.iter_mut() {
                *c += amp * rnd();
            }
        }
    }
}

/// Patch test. Reference: a displacement field linear in x lies in the span
/// of both element types, so imposing it on the boundary of an irregular mesh
/// must reproduce it exactly inside, with constant stress D*eps (Zienkiewicz
/// and Taylor, The Finite Element Method, patch test requirement).
fn patch(tet10: bool) {
    let g = linspace(0.0, 3.0, 3);
    let mut mesh = box_tet4(&g, &g, &g);
    perturb_interior(&mut mesh, [0.0; 3], [3.0; 3], 0.5);
    if tet10 {
        mesh = mesh.to_tet10();
    }
    let a = [
        [1e-3, 2e-4, -3e-4],
        [5e-4, -2e-3, 1e-4],
        [-1e-4, 4e-4, 3e-3],
    ];
    let exact = |p: [f64; 3]| -> [f64; 3] {
        let mut u = [0.0; 3];
        for i in 0..3 {
            for j in 0..3 {
                u[i] += a[i][j] * p[j];
            }
        }
        u
    };
    let mut prob = Problem::new(MAT);
    for (id, p) in mesh.nodes.iter().enumerate() {
        let on_boundary = (0..3).any(|i| p[i].abs() < 1e-9 || (p[i] - 3.0).abs() < 1e-9);
        if on_boundary {
            let u = exact(*p);
            for d in 0..3 {
                prob.restraints.push(Restraint {
                    node: id as u32,
                    dof: d as u8,
                    value: u[d],
                });
            }
        }
    }
    let sol = solve(&mesh, &prob).unwrap();
    let mut worst_u = 0.0f64;
    for (id, p) in mesh.nodes.iter().enumerate() {
        let u = exact(*p);
        for d in 0..3 {
            worst_u = worst_u.max((sol.displacement[3 * id + d] - u[d]).abs());
        }
    }
    // Strain: eps_xx.. and engineering shear.
    let eps = [
        a[0][0],
        a[1][1],
        a[2][2],
        a[1][2] + a[2][1],
        a[0][2] + a[2][0],
        a[0][1] + a[1][0],
    ];
    let dm = MAT.d_matrix();
    let mut want = [0.0; 6];
    for i in 0..6 {
        for j in 0..6 {
            want[i] += dm[i][j] * eps[j];
        }
    }
    let st = recover(&mesh, &prob, &sol).unwrap();
    let mut worst_s = 0.0f64;
    for s in &st.nodal {
        for i in 0..6 {
            worst_s = worst_s.max((s[i] - want[i]).abs());
        }
    }
    println!("patch tet10={tet10}: max |du| = {worst_u:.2e}, max |dsigma| = {worst_s:.2e}");
    assert!(worst_u < 1e-12, "displacement error {worst_u}");
    assert!(worst_s < 1e-9, "stress error {worst_s}");
}

#[test]
fn patch_test_tet4() {
    patch(false);
}

#[test]
fn patch_test_tet10() {
    patch(true);
}

/// Bar under axial traction. Reference: sigma = P/A, u(L) = sigma L / E and
/// lateral strain -nu sigma / E (elementary uniaxial elasticity). Symmetry
/// planes remove rigid motion without constraining the Poisson contraction.
fn bar(tet10: bool) {
    let (l, w) = (4.0, 1.0);
    let mut mesh = box_tet4(
        &linspace(0.0, l, 4),
        &linspace(0.0, w, 2),
        &linspace(0.0, w, 2),
    );
    if tet10 {
        mesh = mesh.to_tet10();
    }
    let mut prob = Problem::new(MAT);
    prob.restrain_set(&mesh, "x0", [true, false, false], 0.0)
        .unwrap();
    prob.restrain_set(&mesh, "y0", [false, true, false], 0.0)
        .unwrap();
    prob.restrain_set(&mesh, "z0", [false, false, true], 0.0)
        .unwrap();
    let sigma = 2.0;
    prob.traction_on_faces(&mesh, [sigma, 0.0, 0.0], |f| {
        f.iter().all(|p| (p[0] - l).abs() < 1e-9)
    });
    let sol = solve(&mesh, &prob).unwrap();
    let want_u = sigma * l / MAT.e;
    let tip: Vec<usize> = mesh.node_sets["x1"].iter().map(|&n| n as usize).collect();
    let mut worst_u = 0.0f64;
    for &n in &tip {
        worst_u = worst_u.max(relerr(sol.displacement[3 * n], want_u));
    }
    let st = recover(&mesh, &prob, &sol).unwrap();
    let mut worst_s = 0.0f64;
    for s in &st.nodal {
        worst_s = worst_s.max(relerr(s[0], sigma));
    }
    let lateral = -MAT.nu * sigma / MAT.e * w;
    let n1 = mesh.node_sets["y1"][0] as usize; // a node on y = w
    let lat_err = relerr(sol.displacement[3 * n1 + 1], lateral);
    let rx: f64 = mesh.node_sets["x0"]
        .iter()
        .map(|&n| sol.reaction[3 * n as usize])
        .sum();
    let react_err = relerr(rx, -sigma * w * w);
    println!(
        "bar tet10={tet10}: tip u rel err {worst_u:.2e}, sigma rel err {worst_s:.2e}, lateral {lat_err:.2e}, reaction {react_err:.2e}"
    );
    assert!(worst_u < 1e-10 && worst_s < 1e-9 && lat_err < 1e-9 && react_err < 1e-10);
}

#[test]
fn axial_bar_tet4() {
    bar(false);
}

#[test]
fn axial_bar_tet10() {
    bar(true);
}

/// Hydrostatic pressure on a cube resting on three symmetry planes.
/// Reference: stress = -p in every direction, strain = -p(1-2nu)/E.
#[test]
fn pressure_cube() {
    let g = linspace(0.0, 2.0, 2);
    let mesh = box_tet4(&g, &g, &g).to_tet10();
    let mut prob = Problem::new(MAT);
    prob.restrain_set(&mesh, "x0", [true, false, false], 0.0)
        .unwrap();
    prob.restrain_set(&mesh, "y0", [false, true, false], 0.0)
        .unwrap();
    prob.restrain_set(&mesh, "z0", [false, false, true], 0.0)
        .unwrap();
    let p = 3.0;
    for (e, f) in mesh.boundary_faces(0) {
        let c = mesh.blocks[0].element(e);
        let tri = kangal_field::TET_FACES[f];
        let on_high = (0..3).any(|ax| {
            tri.iter()
                .all(|&k| (mesh.nodes[c[k] as usize][ax] - 2.0).abs() < 1e-9)
        });
        if on_high {
            prob.loads.push(Load::Pressure {
                element: e,
                face: f,
                pressure: p,
            });
        }
    }
    let sol = solve(&mesh, &prob).unwrap();
    let st = recover(&mesh, &prob, &sol).unwrap();
    let worst = st
        .nodal
        .iter()
        .map(|s| (0..3).map(|i| (s[i] + p).abs()).fold(0.0, f64::max))
        .fold(0.0, f64::max);
    let want_u = -p * (1.0 - 2.0 * MAT.nu) / MAT.e * 2.0;
    let u_err = relerr(
        sol.displacement[3 * mesh.node_sets["x1"][0] as usize],
        want_u,
    );
    println!("pressure cube: max |sigma + p| = {worst:.2e}, u rel err {u_err:.2e}");
    assert!(worst < 1e-9 && u_err < 1e-10);
}

/// Cantilever tip deflection. Reference: Euler-Bernoulli, delta = P L^3 /
/// (3 E I) with I = b h^3 / 12. The finite shear stiffness of a stocky beam
/// (Timoshenko, factor about 1% at L/h = 10) and the fully clamped root add
/// a few percent of extra flexibility or stiffness, hence the 5% tolerance.
#[test]
fn cantilever_euler_bernoulli() {
    let (l, h, p) = (10.0, 1.0, 1.0);
    let mesh = box_tet4(
        &linspace(0.0, l, 20),
        &linspace(0.0, h, 2),
        &linspace(0.0, h, 2),
    )
    .to_tet10();
    let mut prob = Problem::new(MAT);
    prob.restrain_set(&mesh, "x0", [true, true, true], 0.0)
        .unwrap();
    prob.traction_on_faces(&mesh, [0.0, -p / (h * h), 0.0], |f| {
        f.iter().all(|q| (q[0] - l).abs() < 1e-9)
    });
    let sol = solve(&mesh, &prob).unwrap();
    let tip = &mesh.node_sets["x1"];
    let mean: f64 = tip
        .iter()
        .map(|&n| sol.displacement[3 * n as usize + 1])
        .sum::<f64>()
        / tip.len() as f64;
    let i = h.powi(4) / 12.0;
    let eb = p * l.powi(3) / (3.0 * MAT.e * i);
    let err = relerr(-mean, eb);
    println!(
        "cantilever: fem {:.5}, Euler-Bernoulli {eb:.5}, rel err {err:.3}",
        -mean
    );
    assert!(err < 0.05);
}

/// Plate with a circular hole in tension (plane strain, one element layer).
/// Reference: Kirsch solution for an infinite plate, sigma_max = 3 sigma at
/// the hole edge across the load axis and sigma_xx = -sigma at the pole on
/// the load axis. The plate half width is 10 hole radii, so a finite-width
/// correction of a few percent is expected; tolerance 10%.
#[test]
fn plate_with_hole_kirsch() {
    let (r, big, t, sigma) = (1.0f64, 10.0f64, 0.5f64, 1.0f64);
    let (nr, na, g) = (14usize, 20usize, 4.0f64);
    let radial: Vec<f64> = (0..=nr)
        .map(|i| ((g * i as f64 / nr as f64).exp() - 1.0) / (g.exp() - 1.0))
        .collect();
    let mut mesh = box_tet4(&radial, &linspace(0.0, 1.0, na), &linspace(0.0, t, 1)).to_tet10();
    mesh.map_nodes(|p| {
        let th = p[1] * std::f64::consts::FRAC_PI_2;
        let (c, s) = (th.cos(), th.sin());
        let sc = big / c.max(s);
        [
            (1.0 - p[0]) * r * c + p[0] * sc * c,
            (1.0 - p[0]) * r * s + p[0] * sc * s,
            p[2],
        ]
    });
    let mut prob = Problem::new(MAT);
    for (id, q) in mesh.nodes.iter().enumerate() {
        for (dof, c) in [(0u8, q[0]), (1, q[1]), (2, q[2])] {
            let fix = match dof {
                2 => c.abs() < 1e-12 || (c - t).abs() < 1e-12, // plane strain
                _ => c.abs() < 1e-12,                          // symmetry planes
            };
            if fix {
                prob.restraints.push(Restraint {
                    node: id as u32,
                    dof,
                    value: 0.0,
                });
            }
        }
    }
    prob.traction_on_faces(&mesh, [0.0, sigma, 0.0], |f| {
        f.iter().all(|q| (q[1] - big).abs() < 1e-9)
    });
    let sol = solve(&mesh, &prob).unwrap();
    let st = recover(&mesh, &prob, &sol).unwrap();
    let find = |x: f64, y: f64| {
        mesh.nodes
            .iter()
            .position(|q| (q[0] - x).abs() < 1e-9 && (q[1] - y).abs() < 1e-9 && q[2].abs() < 1e-9)
            .unwrap()
    };
    let kt = st.nodal[find(r, 0.0)][1] / sigma;
    let pole = st.nodal[find(0.0, r)][0] / sigma;
    println!("hole: Kt = {kt:.4} (Kirsch 3), pole sigma_xx/sigma = {pole:.4} (Kirsch -1)");
    assert!(relerr(kt, 3.0) < 0.10, "Kt {kt}");
    assert!((pole + 1.0).abs() < 0.10, "pole {pole}");
}

/// Constants no material has, and results of another mesh, are refused.
#[test]
fn unusable_input_is_refused_before_it_is_computed_with() {
    let mesh = kangal_field::generate::box_tet4(&[0.0, 1.0], &[0.0, 1.0], &[0.0, 1.0]);
    let solve_with = |e: f64, nu: f64| {
        let mut p = Problem::new(Material { e, nu });
        p.restrain_set(&mesh, "x0", [true; 3], 0.0).unwrap();
        let modes = modes(&mesh, &p, 1.0, 1, &SolveOptions::default()).map(|_| ());
        (solve(&mesh, &p).map(|_| ()), modes, p)
    };
    for (e, nu) in [
        (0.0, 0.3),
        (-1.0, 0.3),
        (f64::NAN, 0.3),
        (f64::INFINITY, 0.3),
        (1.0, 0.5),
        (1.0, -1.0),
        (1.0, f64::NAN),
    ] {
        let (still, moving, _) = solve_with(e, nu);
        assert_eq!(still, Err(FeError::BadMaterial), "{e} {nu}");
        assert_eq!(moving, Err(FeError::BadMaterial), "{e} {nu}");
    }
    let (still, _, p) = solve_with(1.0, 0.3);
    assert_eq!(still, Ok(()));
    let mut short = solve(&mesh, &p).unwrap();
    short.displacement.pop();
    assert_eq!(
        recover(&mesh, &p, &short).map(|_| ()),
        Err(FeError::BadReference)
    );
    let nothing = kangal_field::Mesh::default();
    let load = Load::Traction {
        element: 0,
        face: 0,
        traction: [1.0; 3],
    };
    let loaded = Problem {
        loads: vec![load],
        ..p
    };
    // It names an element that is not there.
    assert_eq!(load_vector(&nothing, &loaded), Err(FeError::BadReference));
}
