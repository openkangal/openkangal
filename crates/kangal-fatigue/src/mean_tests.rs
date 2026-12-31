// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mean stress corrections against hand calculations.

use crate::curve_tests::near;
use crate::judge::Judge;
use crate::mean::Limits;
use crate::{haigh_line, MeanStress, SnCurve, Strength, StressLife};

const LIMITS: Limits = Limits {
    tensile: Some(600.0),
    yielding: Some(400.0),
};

#[test]
fn equivalent_amplitudes_by_hand() {
    let of = |m: MeanStress| m.reversed(150.0, 200.0, LIMITS);
    near(of(MeanStress::None), 150.0, 1e-12);
    near(of(MeanStress::Goodman), 225.0, 1e-12);
    near(of(MeanStress::Soderberg), 300.0, 1e-12);
    near(of(MeanStress::Gerber), 168.75, 1e-12);
    near(of(MeanStress::SmithWatsonTopper), 52500f64.sqrt(), 1e-12);
    near(
        of(MeanStress::Walker(0.7)),
        350f64.powf(0.3) * 150f64.powf(0.7),
        1e-12,
    );
}

#[test]
fn compression_gives_no_credit_and_strength_ends_it() {
    for m in [
        MeanStress::Goodman,
        MeanStress::Soderberg,
        MeanStress::Gerber,
    ] {
        assert_eq!(m.reversed(150.0, -200.0, LIMITS), 150.0);
        assert_eq!(m.reversed(1.0, 600.0, LIMITS), f64::INFINITY);
    }
    let swt = MeanStress::SmithWatsonTopper;
    assert_eq!(swt.reversed(150.0, -200.0, LIMITS), 0.0);
}

/// The four fields join without a step, with the slopes of the rule.
#[test]
fn the_sensitivity_has_four_fields() {
    let m = 0.3;
    let of = |mean: f64| MeanStress::Sensitivity(m).reversed(100.0, mean, LIMITS);
    near(of(0.0), 100.0, 1e-12);
    near(of(100.0), 130.0, 1e-12);
    near(of(-100.0), 70.0, 1e-12);
    near(of(-500.0), 70.0, 1e-12);
    // 1.3 * (100 + 0.1 * 300) / 1.1 at a load ratio of 0.5.
    near(of(300.0), 1.3 * 130.0 / 1.1, 1e-12);
    near(of(900.0), of(300.0), 1e-12);
    for edge in [-100.0, 100.0, 300.0] {
        near(of(edge + 1e-9), of(edge - 1e-9), 1e-9);
    }
}

/// Goodman's line is straight: curves at three stress ratios made from it
/// must give it back between them.
#[test]
fn curves_at_several_ratios_give_back_the_line_they_come_from() {
    let main = SnCurve::slope(250.0, 1e6, 10.0, Some(-1.0)).unwrap();
    // On the ray mean = q * amplitude Goodman allows S / (1 + q S / Rm).
    let at = |r: f64| {
        let q = (1.0 + r) / (1.0 - r);
        let points = (0..=60).map(|i| {
            let n = 1e3 * 10f64.powf(i as f64 / 20.0);
            let s = 250.0 * (1e6 / n).powf(0.1);
            [n, s / (1.0 + q * s / 600.0)]
        });
        SnCurve::table(points.collect(), Some(r), true)
    };
    let mut by_curves = StressLife::new(main, Some(600.0), None);
    let goodman = Judge::new(&Strength::Stress(by_curves.clone()), None).unwrap();
    by_curves.mean = MeanStress::Curves(vec![at(0.5), at(0.0)]);
    let curves = Judge::new(&Strength::Stress(by_curves), None).unwrap();
    for (a, m) in [
        (250.0, 50.0),
        (200.0, 180.0),
        (180.0, 250.0),
        (150.0, 300.0),
    ] {
        near(curves.cycles(a, m), goodman.cycles(a, m), 2e-3);
    }
    assert_eq!(curves.cycles(100.0, 150.0), f64::INFINITY);
    assert_eq!(goodman.cycles(100.0, 150.0), f64::INFINITY);
}

/// A curve of pulsating tests corrected back and forth is itself.
#[test]
fn a_curve_at_another_ratio_keeps_its_own_life() {
    let curve = SnCurve::slope(180.0, 1e6, 8.0, Some(0.0)).unwrap();
    for mean in [
        MeanStress::Goodman,
        MeanStress::Gerber,
        MeanStress::SmithWatsonTopper,
        MeanStress::Sensitivity(0.2),
    ] {
        let mut s = StressLife::new(curve.clone(), Some(900.0), None);
        s.mean = mean;
        let judge = Judge::new(&Strength::Stress(s), None).unwrap();
        near(judge.cycles(180.0, 180.0), 1e6, 1e-9);
        let top = 180.0 * 1e3f64.powf(1.0 / 8.0);
        near(judge.cycles(top, top), 1e3, 1e-9);
    }
}

#[test]
fn the_haigh_line_of_goodman_is_straight() {
    let curve = SnCurve::slope(250.0, 1e6, 10.0, Some(-1.0)).unwrap();
    let s = Strength::Stress(StressLife::new(curve, Some(600.0), None));
    let line = haigh_line(&s, 1e7, &[-100.0, 0.0, 300.0, 600.0]).unwrap();
    let got: Vec<f64> = line.iter().map(|p| p.amplitude).collect();
    near(got[0], 250.0, 1e-9);
    near(got[1], 250.0, 1e-9);
    near(got[2], 125.0, 1e-9);
    assert_eq!(got[3], 0.0);
}

#[test]
fn the_material_chooses_the_correction_it_has_data_for() {
    use kangal_matdata::{Unit, Value};
    let mut m = kangal_matdata::builtin::find("Steel S355").unwrap();
    let t = 293.15;
    assert_eq!(MeanStress::of(&m, t), Ok(MeanStress::Goodman));
    m.mean_sensitivity = Some(Value::constant(0.3, Unit::One));
    assert_eq!(MeanStress::of(&m, t), Ok(MeanStress::Sensitivity(0.3)));
    let mut other = m.sn_curve.clone().unwrap();
    other.stress_ratio = Some(0.0);
    m.sn_other_ratios.push(other);
    let Ok(MeanStress::Curves(curves)) = MeanStress::of(&m, t) else {
        panic!("the curves come first");
    };
    assert_eq!(curves[0].stress_ratio, Some(0.0));
}

/// The life takes the material's own data: a cycle from nothing lies on the
/// curve tested that way, not on Goodman's line.
#[test]
fn the_life_of_a_material_uses_its_own_data_of_the_mean_stress() {
    use kangal_matdata::{Unit, Value};
    let t = 293.15;
    let mut m = kangal_matdata::builtin::find("Steel S355").unwrap();
    m.sn_curve.as_mut().unwrap().stress_ratio = Some(-1.0);
    let of = |m: &kangal_matdata::Material| StressLife::of(m, t).unwrap();
    assert_eq!(of(&m).mean, MeanStress::Goodman);
    m.mean_sensitivity = Some(Value::constant(0.3, Unit::One));
    assert_eq!(of(&m).mean, MeanStress::Sensitivity(0.3));
    let mut other = m.sn_curve.clone().unwrap();
    other.stress_ratio = Some(0.0);
    for p in other.curves.iter_mut().flat_map(|c| &mut c.points) {
        p[1] *= 0.6;
    }
    m.sn_other_ratios.push(other.clone());
    let own = of(&m);
    let more = SnCurve::others_of(&m, t).unwrap();
    let [cycles, amplitude] = more[0].points[0];
    let judge = Judge::new(&Strength::Stress(own), None).unwrap();
    near(judge.cycles(amplitude, amplitude), cycles, 1e-6);

    // Tests in the heat alone say nothing at room temperature.
    m.sn_other_ratios[0].curves[0].temperature = Some(700.0);
    assert_eq!(of(&m).mean, MeanStress::Sensitivity(0.3));
    // A curve for every ratio is not corrected.
    m.sn_other_ratios[0] = other;
    m.sn_curve.as_mut().unwrap().stress_ratio = None;
    assert_eq!(of(&m).mean, MeanStress::None);
}
