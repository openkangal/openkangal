// SPDX-License-Identifier: AGPL-3.0-or-later
//! Worked examples of others, recomputed. Tolerances are the digits printed.

use crate::failure::{Criterion, Mode};
use crate::test_materials::{carbon, close};
use crate::{Kind, Lamina, Laminate, Loads, PlyMaterial, Stack, Surroundings};

/// S. Dag, ME 451 (METU), files 7.1 and 7.3: [0/90/0], layers of 5 mm, there in
/// MPa and m.
fn metu() -> Laminate {
    Laminate::new(&Stack::of(0, &[0.0, 90.0, 0.0]), &[carbon()]).unwrap()
}

const COLD: Surroundings = Surroundings {
    warmer: -75.0,
    moisture: 0.0,
    shrunk: false,
};

#[test]
fn stiffness_of_three_thick_layers() {
    let s = metu().stiffness();
    close(s.a[0][0], 1869.842182e3, 1e-9);
    close(s.a[0][1], 43.45386666e3, 1e-9);
    close(s.a[1][1], 1012.517281e3, 1e-9);
    close(s.a[2][2], 107.55e3, 1e-9);
    close(s.d[0][0], 0.04934828925e9, 1e-9);
    close(s.d[0][1], 0.0008147599997e9, 1e-9);
    close(s.d[1][1], 0.004695950685e9, 1e-9);
    close(s.d[2][2], 0.0020165625e9, 1e-9);
    for v in s.b.iter().flatten() {
        assert!(v.abs() < 1e-6, "coupling {v}");
    }
}

#[test]
fn first_failure_by_tsai_wu() {
    let loads = Loads::forces(1.0, 0.0, 0.0);
    let v = metu()
        .reserves(&loads, &Surroundings::default(), Criterion::TSAI_WU)
        .unwrap();
    close(v.layers[0].reserve.factor, 13.39441731e3, 1e-8);
    let critical = v.critical().unwrap();
    assert_eq!(critical.layer, 1);
    assert_eq!(critical.reserve.mode, Mode::AcrossPull);
    close(critical.reserve.factor, 7.276559802e3, 1e-8);
    let at = Loads::forces(critical.reserve.factor, 0.0, 0.0);
    let r = metu().response(&at, &Surroundings::default()).unwrap();
    close(r.strain[0], 0.003895421991, 1e-8);
}

#[test]
fn stresses_and_first_failure_after_cooling() {
    let l = metu();
    let r = l.response(&Loads::default(), &COLD).unwrap();
    close(r.strain[0], -0.0000697695513817, 1e-8);
    close(r.strain[1], -0.000194969027118, 1e-8);
    let states = l.states(&r, &COLD);
    close(states[0].stress[0], -8.088415421, 1e-8);
    close(states[0].stress[1], 15.24419063, 1e-8);
    close(states[3].stress[0], -30.48838126, 1e-8);
    close(states[3].stress[1], 16.17683086, 1e-8);
    let loads = Loads::forces(1.0, 0.0, 0.0);
    let v = l.reserves(&loads, &COLD, Criterion::TSAI_WU).unwrap();
    close(v.layers[0].reserve.factor, 10.99660719e3, 1e-8);
    close(v.layers[1].reserve.factor, 4.278762324e3, 1e-8);
}

/// D. Roylance, MIT 3.11, example 2: [0/90] of high modulus carbon, in Pa.
#[test]
fn two_crossed_layers() {
    let own = Lamina::new(230e9, 6.6e9, 0.25, 4.8e9);
    let m = PlyMaterial::new("Carbon", Kind::OneDirection, 0.5, own);
    let l = Laminate::new(&Stack::of(0, &[0.0, 90.0]), &[m]).unwrap();
    let s = l.stiffness();
    close(s.a[0][0], 0.1185e12, 5e-4);
    close(s.a[0][1], 0.1653e10, 5e-4);
    close(s.a[2][2], 0.48e10, 5e-4);
    close(s.b[0][0], -0.2798e11, 5e-4);
    close(s.b[1][1], 0.2798e11, 5e-4);
    close(s.d[0][0], 0.9876e10, 5e-4);
    close(s.d[0][1], 0.1377e9, 5e-4);
    let c = s.compliance(1.0).unwrap();
    close(c[0][0], 0.2548e-10, 5e-4);
    close(c[0][1], -0.3554e-12, 5e-4);
    close(c[0][3], 0.7218e-10, 5e-4);
    close(c[3][3], 0.3058e-9, 5e-4);
    close(c[3][4], -0.4265e-11, 5e-4);
    close(l.plane_constants().unwrap().ex, 39.2e9, 2e-3);
}

/// Same source, example 1: one layer of aramid at 30 degrees, 11.33 GPa.
#[test]
fn one_slanted_layer() {
    let own = Lamina::new(82e9, 4e9, 0.25, 2.8e9);
    let m = PlyMaterial::new("Aramid", Kind::OneDirection, 1.0, own);
    let l = Laminate::new(&Stack::of(0, &[30.0]), &[m]).unwrap();
    let c = l.stiffness().compliance(1.0).unwrap();
    close(l.plane_constants().unwrap().ex, 11.33e9, 1e-3);
    // Four digits were kept at every step there.
    close(c[0][1], -0.1968e-10, 2e-3);
    close(c[0][2], -0.1222e-9, 2e-3);
    close(c[1][2], -0.8370e-10, 2e-3);
    close(c[2][2], 0.2905e-9, 2e-3);
}

/// A. T. Nettles, NASA RP-1351, in inches and pounds. Its layers are listed
/// from the top. It rounds the smaller Poisson's ratio to 0.02 before it goes
/// on, so the layer is taken from its printed stiffnesses and not from the
/// moduli (20.01 and 1.301 million psi), which differ by 0.015 percent.
fn nasa(from_top: &[f64]) -> Laminate {
    let (q11, q22, nu12) = (20_130_785.0, 1_308_853.0, 0.3);
    let share = 1.0 - nu12 * nu12 * q22 / q11;
    let own = Lamina::new(q11 * share, q22 * share, nu12, 1.001e6);
    let own = own.with_heat(-0.072e-6, 32.4e-6);
    let m = PlyMaterial::new("AS4/3501-6", Kind::OneDirection, 0.005, own);
    let angles: Vec<f64> = from_top.iter().rev().copied().collect();
    Laminate::new(&Stack::of(0, &angles), &[m]).unwrap()
}

#[test]
fn three_different_layers_example_9() {
    let l = nasa(&[45.0, 0.0, 90.0]);
    let s = l.stiffness();
    close(s.a[0][0], 139_984.0, 1e-4);
    close(s.a[0][1], 26_703.0, 1e-4);
    close(s.a[0][2], 23_527.0, 1e-4);
    close(s.a[2][2], 35_828.0, 1e-4);
    close(s.b[0][0], 131.2, 1e-3);
    close(s.b[1][1], -339.4, 1e-3);
    close(s.b[0][2], 117.6, 1e-3);
    close(s.d[0][0], 1.275, 1e-3);
    close(s.d[1][1], 3.628, 1e-3);
    close(s.d[2][2], 0.845, 1e-3);
    // The printed inverse carries the rounding of its steps (8.5, 18.1, 55.2,
    // 1.41, 0.706, 2.79, -0.633). These are the printed stiffnesses inverted
    // in one step by a separate script.
    let c = s.compliance(0.015).unwrap();
    for (i, j, wanted) in [
        (0, 0, 8.448e-6),
        (1, 1, 18.03e-6),
        (2, 2, 55.06e-6),
        (3, 3, 1.406),
        (4, 4, 0.7056),
        (5, 5, 2.776),
        (3, 5, -0.6356),
    ] {
        close(c[i][j], wanted, 1e-3);
    }
    let cooled = Surroundings {
        warmer: -280.0,
        moisture: 0.0,
        shrunk: false,
    };
    let free = l.free_loads(&cooled);
    // Printed as -112.6, -112.6, 21.91, 0.1093, -0.1084, 0.1095: differences of
    // large numbers from strains of four digits. The separate script again:
    let wanted = [-112.6675, -112.6675, 21.7742, 0.108871, -0.108871, 0.108871];
    for (is, wanted) in free.iter().zip(wanted) {
        close(*is, wanted, 1e-4);
    }
}

#[test]
fn bent_two_layers_example_8() {
    let l = nasa(&[0.0, 45.0]);
    let moment = Loads::moments(2.5, 0.0, 0.0);
    let r = l.response(&moment, &Surroundings::default()).unwrap();
    close(r.curvature[0], 2.05 * 2.5, 6e-3);
    // Printed as -0.366, the inverse of a matrix already rounded to three
    // digits; without that rounding the printed stiffnesses give -0.3717.
    close(r.curvature[1], -0.3717 * 2.5, 1e-3);
    close(r.curvature[2], -1.37 * 2.5, 6e-3);
    // The height without strain along x: 0.002 in.
    close(-r.strain[0] / r.curvature[0], 0.002, 2e-2);
}
