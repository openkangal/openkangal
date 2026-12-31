// SPDX-License-Identifier: AGPL-3.0-or-later
//! Strain life against its own equations and simple histories.

use crate::curve_tests::near;
use crate::estimate::{strain_life, Metal};
use crate::judge::Judge;
use crate::strain::Local;
use crate::{StrainLife, StrainMean, Strength};

fn steel() -> StrainLife {
    strain_life(600.0, 206_000.0, Metal::Steel).unwrap()
}

/// 600 MPa over 206 GPa is 0.0029: the first branch of the rule.
#[test]
fn the_uniform_material_law_by_hand() {
    let s = steel();
    assert!(s.estimated);
    near(s.strength, 900.0, 1e-12);
    near(s.ductility, 0.59, 1e-12);
    near(s.cyclic_strength, 990.0, 1e-12);
    // 1200 MPa: psi = 1.375 - 125 * 1200 / 206000.
    let hard = strain_life(1200.0, 206_000.0, Metal::Steel).unwrap();
    near(
        hard.ductility,
        0.59 * (1.375 - 150_000.0 / 206_000.0),
        1e-12,
    );
    assert!(strain_life(600.0, 1e5, Metal::Copper).is_err());
}

#[test]
fn neubers_product_is_kept() {
    let s = steel();
    for elastic in [1.0, 200.0, 600.0, 2000.0, -900.0] {
        let l = s.neuber(elastic);
        near(l.stress * l.strain, elastic * elastic / s.young, 1e-10);
        assert!(l.stress.abs() <= elastic.abs() && l.stress * elastic > 0.0);
    }
    // Far below yielding nothing is redistributed.
    near(s.neuber(10.0).stress, 10.0, 1e-6);
}

/// The life put back into the equation gives the strain amplitude.
#[test]
fn lives_satisfy_coffin_and_manson() {
    let mut s = steel();
    for amplitude in [0.002, 0.005, 0.02] {
        let stress = 350.0;
        let at = |sign: f64, mean: f64| Local {
            stress: mean + sign * stress,
            strain: sign * amplitude,
        };
        s.mean = StrainMean::None;
        let r = 2.0 * s.cycles(at(1.0, 0.0), at(-1.0, 0.0));
        let e = 900.0 / s.young * r.powf(-0.087) + 0.59 * r.powf(-0.58);
        near(e, amplitude, 1e-10);
        s.mean = StrainMean::Morrow;
        let r = 2.0 * s.cycles(at(1.0, 100.0), at(-1.0, 100.0));
        let e = 800.0 / s.young * r.powf(-0.087) + 0.59 * r.powf(-0.58);
        near(e, amplitude, 1e-10);
        s.mean = StrainMean::SmithWatsonTopper;
        let r = 2.0 * s.cycles(at(1.0, 100.0), at(-1.0, 100.0));
        let p = 900.0f64.powi(2) / s.young * r.powf(-0.174) + 900.0 * 0.59 * r.powf(-0.667);
        near(p, 450.0 * amplitude, 1e-10);
    }
}

/// A pulsating load beyond yielding: the first peak on the cyclic curve, the
/// way back on the doubled one, so the mean stress has fallen below half of
/// the elastic one.
#[test]
fn a_loop_after_an_overload_relaxes_the_mean_stress() {
    let s = steel();
    let top = s.neuber(700.0);
    let low = s.reach(0.0, Some((700.0, top)));
    let half = s.neuber(350.0);
    near(low.stress, top.stress - 2.0 * half.stress, 1e-12);
    near(low.strain, top.strain - 2.0 * half.strain, 1e-12);
    assert!(0.5 * (top.stress + low.stress) < 0.5 * 350.0);
    let judge = Judge::new(&Strength::Strain(s), None).unwrap();
    near(judge.cycles(350.0, 350.0), s.cycles(top, low), 1e-12);
}

/// Strain life tends to Basquin's line `S = sf (2N)^b` as the plastic parts
/// vanish: at 100 MPa they are less than a thousandth of the strain.
#[test]
fn many_cycles_are_elastic() {
    let mut s = steel();
    s.mean = StrainMean::None;
    let life = Judge::new(&Strength::Strain(s), None).unwrap();
    let basquin = 0.5 * (100.0f64 / 900.0).powf(-1.0 / 0.087);
    near(life.cycles(100.0, 0.0), basquin, 0.01);
}

#[test]
fn a_rough_surface_shortens_long_lives_most() {
    let smooth = steel();
    let rough = StrainLife {
        factor: 0.8,
        ..smooth
    };
    let ratio = |s: f64| {
        let life = |m: StrainLife| {
            Judge::new(&Strength::Strain(m), None)
                .unwrap()
                .cycles(s, 0.0)
        };
        life(rough) / life(smooth)
    };
    assert!(ratio(250.0) < 0.3);
    assert!(ratio(1500.0) > 0.7 && ratio(1500.0) < 1.0);
}

/// The tests behind the material: stress amplitude, strain amplitude and
/// reversals. Its fitted law lies within a factor of two of their lives.
#[test]
fn the_shaft_steel_lives_as_long_as_in_its_tests() {
    let m = kangal_matdata::builtin::find("Steel 4340, 1240 MPa").unwrap();
    let s = StrainLife::of(&m, 293.15).unwrap();
    assert!(!s.estimated);
    for (stress, strain, reversals) in [
        (1158.0, 0.045_92, 145.0),
        (951.0, 0.029_41, 327.0),
        (751.0, 0.010_62, 1920.0),
        (672.0, 0.004_90, 11_635.0),
    ] {
        let at = |sign: f64| Local {
            stress: sign * stress,
            strain: sign * strain,
        };
        let s = StrainLife {
            mean: StrainMean::None,
            ..s
        };
        let ratio: f64 = 2.0 * s.cycles(at(1.0), at(-1.0)) / reversals;
        assert!((0.5..2.0).contains(&ratio), "{strain}: {ratio}");
    }
}
