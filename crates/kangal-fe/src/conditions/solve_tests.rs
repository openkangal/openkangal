// SPDX-License-Identifier: AGPL-3.0-or-later
//! Loads and supports solved together, against closed forms.

use super::test_parts::*;
use super::*;
use crate::{Material, Stresses};
use kangal_field::Mesh;
use std::f64::consts::FRAC_PI_2;

const ALPHA: f64 = 1.2e-5;

fn material(nu: f64) -> ThermalMaterial {
    ThermalMaterial::isotropic(Material { nu, ..STEEL }, ALPHA)
}

fn solved(mesh: &Mesh, m: ThermalMaterial, c: &Conditions) -> StaticSolution {
    let out = solve_conditions(mesh, PerElement::One(m.stiffness), c).unwrap();
    let b = out.balance(mesh, &c.load, [1.0, 2.0, 3.0]).unwrap();
    assert!(b.error < 1e-8, "{b:?}");
    out
}

fn stresses(
    mesh: &Mesh,
    m: ThermalMaterial,
    t: Option<Temperatures>,
    s: &StaticSolution,
) -> Stresses {
    element_stresses(mesh, PerElement::One(m), t, &s.displacement)
        .unwrap()
        .averaged(mesh)
        .unwrap()
}

/// A bar hanging from its top: σ = ρ g z above the lower end, everywhere,
/// when the top is pulled evenly. The displacements are parabolic, so Tet10
/// has the exact solution.
#[test]
fn a_hanging_bar_carries_its_weight() {
    let (w, l) = (10.0, 80.0);
    let mesh = block([w, w, l], [2, 2, 5], true);
    let m = material(0.3);
    // Heavy, so the numbers are not lost in rounding.
    let weight = 9.81e4;
    let per_volume = DENSITY * weight * NEWTON;
    let mut c = Conditions::new(&mesh);
    c.load = gravity(&mesh, PerElement::One(DENSITY), [0.0, 0.0, -weight]).unwrap();
    let hook = pressure(&mesh, &faces(&mesh, "z1"), |_| -per_volume * l).unwrap();
    c.load.add(&hook, 1.0).unwrap();
    let base = isostatic(&mesh).unwrap();
    c.supports = base.supports;
    let out = solved(&mesh, m, &c);
    let total = per_volume * w * w * l;
    assert!(out.reaction.values().iter().all(|r| r.abs() < 1e-7 * total));
    let s = stresses(&mesh, m, None, &out);
    for (p, s) in mesh.nodes.iter().zip(&s.nodal) {
        let want = [0.0, 0.0, per_volume * p[2], 0.0, 0.0, 0.0];
        for (got, want) in s.iter().zip(want) {
            near(*got, want, 1e-6 * per_volume * l);
        }
    }
}

/// The same bar with a clamped top (ν = 0, so the clamp does not disturb):
/// the lower end sinks by ρ g L² / 2E, the clamp carries the weight.
#[test]
fn a_clamped_hanging_bar_stretches() {
    let l = 80.0;
    let mesh = block([10.0, 10.0, l], [1, 1, 4], true);
    let g = 9.81e4;
    let mut c = Conditions::new(&mesh);
    c.load = gravity(&mesh, PerElement::One(DENSITY), [0.0, 0.0, -g]).unwrap();
    c.supports.clamp(&mesh, &mesh.node_sets["z1"]).unwrap();
    let out = solved(&mesh, material(0.0), &c);
    let want = -DENSITY * g * NEWTON * l * l / (2.0 * STEEL.e);
    for &n in &mesh.node_sets["z0"] {
        near(
            out.displacement[3 * n as usize + 2],
            want,
            1e-8 * want.abs(),
        );
    }
    let r = out.reaction.resultant(&mesh, [5.0, 5.0, 0.0]).unwrap();
    let total = 10.0 * 10.0 * l * DENSITY * g * NEWTON;
    near3(r.force, [0.0, 0.0, total], 1e-7 * total);
    near3(r.moment, [0.0; 3], 1e-5 * total);
}

/// Equal and opposite couples at the ends of a bar: σ = M z / I, the exact
/// solution of a beam and parabolic in the displacements.
#[test]
fn end_moments_bend_a_bar() {
    let (l, b, h, moment) = (60.0, 8.0, 12.0, 5000.0);
    let mesh = block([l, b, h], [4, 2, 2], true);
    let m = material(0.3);
    let mut c = Conditions::new(&mesh);
    for (set, sign) in [("x0", -1.0), ("x1", 1.0)] {
        let couple = [0.0, sign * moment, 0.0];
        let load = force_and_moment(&mesh, &faces(&mesh, set), [0.0; 3], couple, [0.0; 3]).unwrap();
        c.load.add(&load, 1.0).unwrap();
    }
    c.supports = isostatic(&mesh).unwrap().supports;
    let out = solved(&mesh, m, &c);
    let peak = moment * h / 2.0 / (b * h.powi(3) / 12.0);
    for (p, s) in mesh.nodes.iter().zip(&stresses(&mesh, m, None, &out).nodal) {
        near(s[0], peak * (p[2] - h / 2.0) / (h / 2.0), 1e-6 * peak);
        near(s[2], 0.0, 1e-6 * peak);
    }
}

fn quarter_symmetry(mesh: &Mesh) -> Supports {
    let mut out = Supports::default();
    for (set, normal) in [
        ("y0", [0.0, 1.0, 0.0]),
        ("y1", [1.0, 0.0, 0.0]),
        ("z0", [0.0, 0.0, 1.0]),
    ] {
        out.symmetry_plane(mesh, &mesh.node_sets[set], [0.0; 3], normal)
            .unwrap();
    }
    out
}

fn spinning(mesh: &Mesh, speed: f64) -> Conditions {
    let axis = Axis::new([0.0; 3], [0.0, 0.0, 1.0]).unwrap();
    let mut c = Conditions::new(mesh);
    c.load = rotation(mesh, PerElement::One(DENSITY), &axis, speed, 0.0).unwrap();
    c.supports = quarter_symmetry(mesh);
    c
}

/// Hoop stress and radial displacement of a thin rotating disc with a hole,
/// `load` being ρ ω².
fn disc(a: f64, b: f64, nu: f64, load: f64, r: f64) -> (f64, f64) {
    let k = (3.0 + nu) / 8.0 * load;
    let radial = k * (a * a + b * b - a * a * b * b / (r * r) - r * r);
    let hoop =
        k * (a * a + b * b + a * a * b * b / (r * r) - (1.0 + 3.0 * nu) / (3.0 + nu) * r * r);
    (hoop, r * (hoop - nu * radial) / STEEL.e)
}

/// A thin ring: σ = ρ ω² r², u = ρ ω² r³ / E.
#[test]
fn a_rotating_ring() {
    let (a, b, t, speed) = (99.0, 101.0, 2.0, 1000.0);
    let mesh = ring(&[a, 100.0, b], [0.0, FRAC_PI_2], 12, t);
    let m = material(0.3);
    let c = spinning(&mesh, speed);
    let out = solved(&mesh, m, &c);
    let load = DENSITY * NEWTON * speed * speed;
    // Half of the pull of the ring at the cut, by the balance of a quarter.
    let mut cut = 0.0;
    for &n in &mesh.node_sets["y0"] {
        cut += out.reaction.values()[3 * n as usize + 1];
    }
    let force = load * t * (b.powi(3) - a.powi(3)) / 3.0;
    near(cut, -force, 1e-3 * force);
    let n = node_near(&mesh, [100.0, 0.0, 0.0]) as usize;
    let u = load * 1e6 / STEEL.e;
    near(out.displacement[3 * n], u, 0.005 * u);
    let s = stresses(&mesh, m, None, &out).nodal[n];
    near(s[1], load * 1e4, 0.01 * load * 1e4);
}

#[test]
fn a_rotating_disc_with_a_hole() {
    let (a, b, nu, speed) = (20.0f64, 100.0f64, 0.3, 1000.0);
    let radii: Vec<f64> = (0..=12)
        .map(|i| a * (b / a).powf(i as f64 / 12.0))
        .collect();
    let mesh = ring(&radii, [0.0, FRAC_PI_2], 8, 2.0);
    let m = material(nu);
    let out = solved(&mesh, m, &spinning(&mesh, speed));
    let load = DENSITY * NEWTON * speed * speed;
    let (hoop, u) = disc(a, b, nu, load, a);
    let n = node_near(&mesh, [a, 0.0, 0.0]) as usize;
    near(out.displacement[3 * n], u, 0.005 * u);
    let s = stresses(&mesh, m, None, &out).nodal;
    near(s[n][1], hoop, 0.03 * hoop);
    let (hoop, u) = disc(a, b, nu, load, b);
    let n = node_near(&mesh, [b, 0.0, 0.0]) as usize;
    near(out.displacement[3 * n], u, 0.005 * u);
    near(s[n][1], hoop, 0.03 * hoop);
}

/// A part that can expand has no stress: at one temperature on any mesh, and
/// with a temperature that grows along a line on straight parabolic ones.
#[test]
fn free_expansion_gives_no_stress() {
    let linear = block([30.0, 10.0, 20.0], [3, 2, 2], false);
    let straight = block([30.0, 10.0, 20.0], [3, 2, 2], true);
    let curved = ring(&[20.0, 25.0, 32.0], [0.0, FRAC_PI_2], 5, 14.0);
    let m = material(0.3);
    for (mesh, slope) in [(&linear, 0.0), (&straight, 2.0), (&curved, 0.0)] {
        let at_nodes: Vec<f64> = mesh.nodes.iter().map(|p| 120.0 + slope * p[0]).collect();
        let t = Temperatures {
            at_nodes: &at_nodes,
            reference: 20.0,
        };
        let base = isostatic(mesh).unwrap();
        let first = mesh.nodes[base.nodes[0] as usize];
        let mut c = Conditions::new(mesh);
        c.load = thermal_load(mesh, PerElement::One(m), t).unwrap();
        c.supports = base.supports;
        let out = solved(mesh, m, &c);
        let held = STEEL.e * ALPHA * 100.0;
        for s in stresses(mesh, m, Some(t), &out).nodal.iter().flatten() {
            near(*s, 0.0, 1e-6 * held);
        }
        if slope == 0.0 {
            // Every distance from the held node grows by α ΔT.
            for (p, u) in mesh.nodes.iter().zip(out.displacement.chunks(3)) {
                let want = [0, 1, 2].map(|k| ALPHA * 100.0 * (p[k] - first[k]));
                near3([u[0], u[1], u[2]], want, 1e-9);
            }
        }
    }
}

/// Bent elements, warmer towards the top, of a material that grows only
/// upwards: `u_z = α z² / 2 · slope` is among the motions of the elements, and
/// the part takes it without any stress.
#[test]
fn an_uneven_warmth_leaves_no_stress_in_bent_elements() {
    let mesh = ring(&[20.0, 25.0, 32.0], [0.0, FRAC_PI_2], 5, 14.0);
    let mut m = material(0.3);
    m.expansion = [0.0, 0.0, ALPHA, 0.0, 0.0, 0.0];
    let at_nodes: Vec<f64> = mesh.nodes.iter().map(|p| 10.0 * p[2]).collect();
    let t = Temperatures {
        at_nodes: &at_nodes,
        reference: 0.0,
    };
    let mut c = Conditions::new(&mesh);
    c.load = thermal_load(&mesh, PerElement::One(m), t).unwrap();
    c.supports = isostatic(&mesh).unwrap().supports;
    let out = solved(&mesh, m, &c);
    let held = STEEL.e * ALPHA * 140.0;
    let got = stresses(&mesh, m, Some(t), &out);
    let most = got
        .nodal
        .iter()
        .flatten()
        .fold(0.0, |m: f64, s| m.max(s.abs()));
    println!("{most:e} MPa of {held}");
    near(most, 0.0, 1e-9 * held);
}

/// Held at both ends and warmed: σ = -E α ΔT along the bar, none across.
#[test]
fn a_bar_between_walls_is_pressed_by_heat() {
    for parabolic in [false, true] {
        let mesh = block([50.0, 10.0, 10.0], [4, 2, 2], parabolic);
        let m = material(0.3);
        let at_nodes = vec![80.0; mesh.nodes.len()];
        let t = Temperatures {
            at_nodes: &at_nodes,
            reference: 20.0,
        };
        let mut c = Conditions::new(&mesh);
        c.load = thermal_load(&mesh, PerElement::One(m), t).unwrap();
        let axes = AxisSystem::GLOBAL;
        for (set, k) in [("x0", 0), ("x1", 0), ("y0", 1), ("z0", 2)] {
            let mut values = [None; 3];
            values[k] = Some(0.0);
            c.supports
                .enforce(&mesh, &mesh.node_sets[set], &axes, values)
                .unwrap();
        }
        let out = solved(&mesh, m, &c);
        let want = STEEL.e * ALPHA * 60.0;
        for s in &stresses(&mesh, m, Some(t), &out).nodal {
            near(s[0], -want, 1e-7 * want);
            for x in &s[1..] {
                near(*x, 0.0, 1e-7 * want);
            }
        }
        let wall: f64 = mesh.node_sets["x1"]
            .iter()
            .map(|&n| out.reaction.values()[3 * n as usize])
            .sum();
        near(wall, -want * 100.0, 1e-6 * want * 100.0);
    }
}

/// Two bars in a row between walls: both carry the same stress,
/// σ = -ΔT (α1 + α2) / (1/E1 + 1/E2) for equal lengths. They expand only
/// along the bar, so the joint does not disturb.
#[test]
fn two_materials_share_the_heat_stress() {
    let mesh = block([40.0, 10.0, 10.0], [4, 1, 1], true);
    let of = |e: f64, alpha: f64| ThermalMaterial {
        stiffness: Material { e, nu: 0.0 }.d_matrix(),
        expansion: [alpha, 0.0, 0.0, 0.0, 0.0, 0.0],
    };
    let (left, right) = (of(210e3, 1.2e-5), of(70e3, 2.4e-5));
    let each: Vec<ThermalMaterial> = (0..mesh.element_count())
        .map(|e| {
            let conn = &mesh.blocks[0].element(e)[..4];
            let x = conn.iter().map(|&n| mesh.nodes[n as usize][0]).sum::<f64>() / 4.0;
            if x < 20.0 {
                left
            } else {
                right
            }
        })
        .collect();
    let stiffness: Vec<_> = each.iter().map(|m| m.stiffness).collect();
    let at_nodes = vec![50.0; mesh.nodes.len()];
    let t = Temperatures {
        at_nodes: &at_nodes,
        reference: 0.0,
    };
    let mut c = Conditions::new(&mesh);
    c.load = thermal_load(&mesh, PerElement::Each(&each), t).unwrap();
    for set in ["x0", "x1"] {
        c.supports.clamp(&mesh, &mesh.node_sets[set]).unwrap();
    }
    let out = solve_conditions(&mesh, PerElement::Each(&stiffness), &c).unwrap();
    let want = -50.0 * 3.6e-5 / (1.0 / 210e3 + 1.0 / 70e3);
    let s = element_stresses(&mesh, PerElement::Each(&each), Some(t), &out.displacement).unwrap();
    assert!(s
        .first
        .iter()
        .enumerate()
        .all(|(e, first)| *first == 10 * e));
    for s in &s.stress {
        near(s[0], want, 1e-7 * want.abs());
    }
}

/// The extended solution and the plain one of the crate agree.
#[test]
fn the_plain_solver_takes_the_same_loads() {
    let mesh = block([30.0, 10.0, 10.0], [3, 2, 2], true);
    let mut c = Conditions::new(&mesh);
    c.load = force_and_moment(
        &mesh,
        &faces(&mesh, "x1"),
        [5.0, 80.0, -30.0],
        [400.0, 0.0, 90.0],
        [35.0, 0.0, 0.0],
    )
    .unwrap();
    c.supports.clamp(&mesh, &mesh.node_sets["x0"]).unwrap();
    let ours = solved(&mesh, material(0.3), &c);
    let mut p = crate::Problem::new(STEEL);
    p.restrain_set(&mesh, "x0", [true; 3], 0.0).unwrap();
    p.loads = c.load.to_loads();
    let plain = crate::solve(&mesh, &p).unwrap();
    let largest = plain
        .displacement
        .iter()
        .fold(0.0f64, |m, u| m.max(u.abs()));
    for (a, b) in ours.displacement.iter().zip(&plain.displacement) {
        near(*a, *b, 1e-9 * largest);
    }
    for (a, b) in ours.reaction.values().iter().zip(&plain.reaction) {
        near(*a, *b, 1e-6);
    }
}
