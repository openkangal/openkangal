// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the stiffness, of directions and of damping.

use crate::elastic::Matrix6;
use crate::*;

const T: f64 = ROOM_TEMPERATURE;

fn mpa(v: f64) -> Value {
    Value::constant(v, Unit::MPa)
}

fn one(v: f64) -> Value {
    Value::constant(v, Unit::One)
}

fn isotropic(e: f64, nu: f64) -> Elasticity {
    Elasticity::Isotropic {
        young: mpa(e),
        poisson: one(nu),
    }
}

fn orthotropic(young: [f64; 3], poisson: [f64; 3], shear: [f64; 3]) -> Elasticity {
    Elasticity::Orthotropic(Box::new(Orthotropic {
        young: young.map(mpa),
        poisson: poisson.map(one),
        shear: shear.map(mpa),
    }))
}

fn times(d: &Matrix6, e: [f64; 6]) -> [f64; 6] {
    d.map(|row| row.iter().zip(e).map(|(a, b)| a * b).sum())
}

fn near(a: &[f64], b: &[f64], tolerance: f64) {
    assert_eq!(a.len(), b.len());
    for (x, y) in a.iter().zip(b) {
        assert!((x - y).abs() <= tolerance, "{a:?} instead of {b:?}");
    }
}

#[test]
fn the_isotropic_stiffness_has_the_lame_constants() {
    let (e, nu) = (210_000.0, 0.3);
    let d = isotropic(e, nu).stiffness_at(T).unwrap();
    let lambda = e * nu / ((1.0 + nu) * (1.0 - 2.0 * nu));
    let mu = e / (2.0 * (1.0 + nu));
    let l2m = lambda + 2.0 * mu;
    near(&d[0], &[l2m, lambda, lambda, 0.0, 0.0, 0.0], 1e-6);
    near(&d[2], &[lambda, lambda, l2m, 0.0, 0.0, 0.0], 1e-6);
    near(&d[4], &[0.0, 0.0, 0.0, 0.0, mu, 0.0], 1e-6);
}

#[test]
fn an_orthotropic_bar_pulled_along_each_axis_strains_by_its_constants() {
    let (e, nu, g) = (
        [11_000.0, 1700.0, 900.0],
        [0.56, 0.45, 0.35],
        [300.0, 890.0, 980.0],
    );
    let d = orthotropic(e, nu, g).stiffness_at(T).unwrap();
    let [yz, xz, xy] = nu;
    let pulls = [
        [1.0 / e[0], -xy / e[0], -xz / e[0], 0.0, 0.0, 0.0],
        [-xy / e[0], 1.0 / e[1], -yz / e[1], 0.0, 0.0, 0.0],
        [-xz / e[0], -yz / e[1], 1.0 / e[2], 0.0, 0.0, 0.0],
        [0.0, 0.0, 0.0, 1.0 / g[0], 0.0, 0.0],
        [0.0, 0.0, 0.0, 0.0, 1.0 / g[1], 0.0],
        [0.0, 0.0, 0.0, 0.0, 0.0, 1.0 / g[2]],
    ];
    for (i, strain) in pulls.into_iter().enumerate() {
        let mut unit = [0.0; 6];
        unit[i] = 1.0;
        near(&times(&d, strain), &unit, 1e-12);
    }
}

#[test]
fn contradicting_constants_are_refused() {
    let refused = |e: Elasticity| e.stiffness_at(T).unwrap_err();
    assert_eq!(refused(isotropic(2e5, 0.5)), DataError::PoissonRange(0.5));
    assert_eq!(refused(isotropic(2e5, -1.0)), DataError::PoissonRange(-1.0));
    assert_eq!(refused(isotropic(0.0, 0.3)), DataError::NotPositive(0.0));
    let (e, g) = ([10_000.0, 1000.0, 1000.0], [500.0; 3]);
    // The limit of νxy is sqrt(Ex/Ey) = 3.162 with the others zero.
    assert!(orthotropic(e, [0.0, 0.0, 3.1], g).stiffness_at(T).is_ok());
    let over = orthotropic(e, [0.0, 0.0, 3.2], g);
    assert_eq!(refused(over), DataError::NotPositiveDefinite);
    // Each ratio possible alone, together not: isotropic with 0.6.
    let together = orthotropic([1000.0; 3], [0.6; 3], g);
    assert_eq!(refused(together), DataError::NotPositiveDefinite);
    assert_eq!(
        orthotropic(e, [0.0; 3], g).isotropic_at(T),
        Err(DataError::NeedsIsotropic)
    );
}

#[test]
fn turning_leaves_an_isotropic_stiffness_as_it_is() {
    let d = isotropic(70_000.0, 0.33).stiffness_at(T).unwrap();
    let frame = Frame::new([1.0, 2.0, -0.5], [0.3, 0.1, 1.0]).unwrap();
    frame.check().unwrap();
    for (a, b) in frame.turn_stiffness(&d).iter().zip(&d) {
        near(a, b, 1e-8);
    }
}

#[test]
fn a_quarter_turn_swaps_the_axes() {
    let (e, nu, g) = (
        [11_000.0, 1700.0, 900.0],
        [0.56, 0.45, 0.35],
        [300.0, 890.0, 980.0],
    );
    let d = orthotropic(e, nu, g).stiffness_at(T).unwrap();
    // Material x along model y, material y along model -x.
    let frame = Frame::new([0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]).unwrap();
    let q = frame.turn_stiffness(&d);
    near(
        &[q[0][0], q[1][1], q[2][2], q[0][1], q[0][2], q[1][2]],
        &[d[1][1], d[0][0], d[2][2], d[0][1], d[1][2], d[0][2]],
        1e-8,
    );
    near(&[q[3][3], q[4][4], q[5][5]], &[890.0, 300.0, 980.0], 1e-9);
}

#[test]
fn the_modulus_at_an_angle_to_the_grain_follows_the_classic_formula() {
    let (e, nu, g) = ([11_000.0, 1700.0, 900.0], 0.35, 980.0);
    let d = orthotropic(e, [0.56, 0.45, nu], [300.0, 890.0, g])
        .stiffness_at(T)
        .unwrap();
    let (s, c) = 30.0_f64.to_radians().sin_cos();
    let frame = Frame::new([c, s, 0.0], [-s, c, 0.0]).unwrap();
    let q = frame.turn_stiffness(&d);
    // 1/E(30°) = c⁴/Ex + s⁴/Ey + s²c²(1/G - 2ν/Ex).
    let compliance =
        c.powi(4) / e[0] + s.powi(4) / e[1] + s * s * c * c * (1.0 / g - 2.0 * nu / e[0]);
    // The strain of a pull along model x, from the material axes.
    let along = [c * c, s * s, -s * c];
    let ex = along[0] / e[0] - nu * along[1] / e[0];
    let ey = along[1] / e[1] - nu * along[0] / e[0];
    let gxy = along[2] / g;
    let ez = -0.45 * along[0] / e[0] - 0.56 * along[1] / e[1];
    let strain = [
        ex * c * c + ey * s * s - gxy * s * c,
        ex * s * s + ey * c * c + gxy * s * c,
        ez,
        0.0,
        0.0,
        2.0 * (ex - ey) * s * c + gxy * (c * c - s * s),
    ];
    assert!((strain[0] - compliance).abs() < 1e-18);
    near(&times(&q, strain), &[1.0, 0.0, 0.0, 0.0, 0.0, 0.0], 1e-11);
}

#[test]
fn heat_and_expansion_turn_with_the_frame() {
    let frame = Frame::new([1.0, 1.0, 0.0], [-1.0, 1.0, 0.0]).unwrap();
    let k = frame.turn_principal([3.0, 1.0, 5.0]);
    near(&k[0], &[2.0, 1.0, 0.0], 1e-14);
    near(&k[1], &[1.0, 2.0, 0.0], 1e-14);
    near(&k[2], &[0.0, 0.0, 5.0], 1e-14);
    let e = frame.turn_strain([3.0, 1.0, 5.0]);
    near(&e, &[2.0, 2.0, 5.0, 0.0, 0.0, 2.0], 1e-14);
}

#[test]
fn a_frame_without_a_plane_is_refused() {
    let x = [1.0, 0.0, 0.0];
    assert_eq!(Frame::new(x, [2.0, 0.0, 0.0]), Err(DataError::BadFrame));
    assert_eq!(Frame::new([0.0; 3], x), Err(DataError::BadFrame));
    let skew = Frame {
        y: [0.1, 1.0, 0.0],
        ..Frame::MODEL
    };
    assert_eq!(skew.check(), Err(DataError::BadFrame));
}

#[test]
fn the_forms_of_damping_agree() {
    assert_eq!(Damping::Ratio(one(0.02)).ratio_at(T, 50.0), Ok(0.02));
    assert_eq!(Damping::LossFactor(one(0.04)).ratio_at(T, 50.0), Ok(0.02));
    // α/(2ω) + βω/2 at 100 rad/s: 0.01 + 0.005.
    let rayleigh = Damping::Rayleigh {
        mass: Value::constant(2.0, Unit::PerSecond),
        stiffness: Value::constant(1e-4, Unit::Second),
    };
    let ratio = rayleigh.ratio_at(T, 100.0).unwrap();
    assert!((ratio - 0.015).abs() < 1e-15);
    assert_eq!(rayleigh.ratio_at(T, 0.0), Err(DataError::BadArgument(0.0)));
    assert_eq!(
        Damping::Ratio(one(-0.1)).ratio_at(T, 1.0),
        Err(DataError::Negative(-0.1))
    );
}
