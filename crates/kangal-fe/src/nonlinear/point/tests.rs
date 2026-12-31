// SPDX-License-Identifier: AGPL-3.0-or-later
//! Laws at a single point: von Mises metal with mixed hardening against
//! numbers worked out apart from this code, and what every law has to keep to.

use super::super::test_parts::{close, metal, steel};
use super::super::{Beyond, Creep, Faster, Hardening, Law};
use super::*;

type Six = [f64; 6];

const YOUNG: f64 = 210_000.0;
/// Yields at 250 MPa and gains 2000 MPa for a plastic strain of 1.
const GAIN: f64 = 2_000.0;
const MOVING: f64 = 0.4;

fn curve() -> Hardening {
    let points = vec![[0.0, 250.0], [1.0, 250.0 + GAIN]];
    Hardening::table(points, Beyond::Hold).moving(MOVING)
}

fn own(law: Law) -> OwnLaw {
    OwnLaw::new(BuiltIn::new(law).unwrap())
}

fn step(strain: Six, before: Six, seconds: f64) -> PointStep {
    PointStep {
        strain,
        before,
        seconds,
        size: 0.0,
        mean: None,
        slope: true,
    }
}

/// The answer, and what is kept then.
fn ask(law: &OwnLaw, step: &PointStep, kept: &[f64]) -> (PointAnswer, Vec<f64>) {
    let mut keeps = kept.to_vec();
    let answer = law.answer(step, kept, &mut keeps).unwrap();
    (answer, keeps)
}

fn fresh(law: &OwnLaw) -> Vec<f64> {
    vec![0.0; law.about().numbers.len()]
}

const FIRST: Six = [3e-3, -1e-3, -1e-3, 0.0, 0.0, 4e-3];
const SECOND: Six = [2e-3, 1e-3, -0.5e-3, 0.3e-3, -0.7e-3, 1e-3];

fn near(got: &[f64], want: &[f64], off: f64) {
    for (g, w) in got.iter().zip(want) {
        assert!((g - w).abs() <= off, "{got:?} is not {want:?}");
    }
}

fn largest(m: &[[f64; 6]; 6]) -> f64 {
    m.iter().flatten().fold(0.0, |s, v| s.max(v.abs()))
}

fn apart(a: &[[f64; 6]; 6], b: &[[f64; 6]; 6]) -> f64 {
    let each = a.iter().flatten().zip(b.iter().flatten());
    each.fold(0.0_f64, |s, (a, b)| s.max((a - b).abs())) / largest(b)
}

/// Numbers between -1 and 1, always the same ones.
fn random(seed: &mut u64) -> f64 {
    *seed = seed
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    (*seed >> 33) as f64 / f64::from(1u32 << 30) - 1.0
}

#[test]
fn metal_returns_to_its_surface_in_two_steps() {
    let law = own(metal(curve()));
    let (a, kept) = ask(&law, &step(FIRST, [0.0; 6], 0.0), &fresh(&law));
    let stress = [303.483217, 110.758392, 110.758392, 0.0, 0.0, 96.362413];
    near(&a.stress, &stress, 2e-6);
    close(kept[12], 0.00247548976904, 1e-9, "plastic strain");
    let back = [0.998024, -0.499012, -0.499012, 0.0, 0.0, 0.748518];
    near(&kept[6..12], &back, 2e-6);
    let d = a.slope.unwrap();
    let got = [d[0][0], d[0][1], d[0][5], d[3][3], d[5][5]];
    let want = [
        189269.837284,
        167865.081358,
        -13388.225193,
        24090.603156,
        14049.434261,
    ];
    near(&got, &want, 2e-4);
    assert!(a.lost > 0.0 && a.stored > 0.0);
    let (b, after) = ask(&law, &step(SECOND, FIRST, 0.0), &kept);
    let stress = [
        363.07623, 554.292458, 395.131311, 15.916115, -37.137601, -95.608114,
    ];
    near(&b.stress, &stress, 1e-5);
    close(after[12], 0.00302324516526, 1e-9, "plastic strain");
}

/// The slope against differences, slow and with a stress that rises with the
/// speed of flow.
#[test]
fn the_slope_is_the_change_of_the_stress() {
    let fast = |law| metal(curve().with_speed(Some(law)));
    let laws = [
        (metal(curve()), 0.0),
        (
            fast(Faster::Power {
                reference: 40.4,
                exponent: 5.0,
            }),
            0.01,
        ),
        (
            fast(Faster::Log {
                factor: 0.05,
                reference: 1e-3,
            }),
            0.01,
        ),
        (steel(), 0.0),
    ];
    for (law, seconds) in laws {
        let law = own(law);
        let (_, kept) = ask(&law, &step(FIRST, [0.0; 6], seconds), &fresh(&law));
        let next = step(SECOND, FIRST, seconds);
        let slope = ask(&law, &next, &kept).0.slope.unwrap();
        let found = slope_by_differences(&*law.0, &next, &kept).unwrap();
        // With speed the plastic strain is found to a part of 1e-10 only.
        let off = if seconds > 0.0 { 1e-4 } else { 1e-8 };
        assert!(apart(&found, &slope) < off, "{}", apart(&found, &slope));
    }
}

/// What every law must do, at random steps from random states.
#[test]
fn every_law_keeps_to_the_rules() {
    let creep = Creep::steady(1e-16, 5.0);
    let creeping = Law::Creeping {
        young: YOUNG,
        poisson: 0.3,
        hardening: Some(curve().moving(0.0)),
        creep,
    };
    for law in [steel(), metal(curve()), creeping] {
        let law = own(law);
        let mut seed = 5;
        for _ in 0..20 {
            let first: Six = std::array::from_fn(|_| 4e-3 * random(&mut seed));
            let second: Six = std::array::from_fn(|k| first[k] + 2e-3 * random(&mut seed));
            let seconds = 3600.0;
            let (a, kept) = ask(&law, &step(first, [0.0; 6], seconds), &fresh(&law));
            let next = step(second, first, seconds);
            let (b, keeps) = ask(&law, &next, &kept);
            assert!(a.lost >= 0.0 && b.lost >= 0.0, "{} {}", a.lost, b.lost);
            assert!(a.flowed >= 0.0 && b.flowed >= 0.0);
            // Nothing is remembered elsewhere.
            assert_eq!(ask(&law, &next, &kept), (b, keeps));
            let slope = b.slope.unwrap();
            let turned: [Six; 6] = std::array::from_fn(|i| slope.map(|row| row[i]));
            assert!(apart(&turned, &slope) < 1e-12, "symmetric");
            let found = slope_by_differences(&*law.0, &next, &kept).unwrap();
            assert!(apart(&found, &slope) < 1e-5, "{}", apart(&found, &slope));
        }
    }
}

/// A path straight in the strain from nothing: one step or two halves.
#[test]
fn half_steps_lead_to_the_same_place() {
    let law = own(metal(curve()));
    let half = FIRST.map(|v| 0.5 * v);
    let (_, kept) = ask(&law, &step(half, [0.0; 6], 0.0), &fresh(&law));
    let (two, _) = ask(&law, &step(FIRST, half, 0.0), &kept);
    let (one, _) = ask(&law, &step(FIRST, [0.0; 6], 0.0), &fresh(&law));
    near(&two.stress, &one.stress, 1e-9 * 303.0);
}

/// A bar along x: closed answers for pulling, and for pushing back until it
/// yields again.
#[test]
fn a_bar_follows_from_any_law() {
    let law = own(metal(curve()));
    let pulled = |strain: f64, from: &Freed, kept: &[f64]| {
        let mut guess = from.strain;
        guess[0] = strain;
        let mut keeps = kept.to_vec();
        let out = freed(&law, &step(guess, from.strain, 0.0), &BAR, kept, &mut keeps);
        (out.unwrap(), keeps)
    };
    let mut keeps = fresh(&law);
    let new = fresh(&law);
    let still = freed(&law, &step([0.0; 6], [0.0; 6], 0.0), &BAR, &new, &mut keeps).unwrap();
    assert_eq!(still.rounds, 1);
    close(still.answer.slope.unwrap()[0][0], YOUNG, 1e-10, "Young");
    let (out, kept) = pulled(0.01, &still, &new);
    let p = (0.01 - 250.0 / YOUNG) / (1.0 + GAIN / YOUNG);
    let stress = 250.0 + GAIN * p;
    close(kept[12], p, 1e-7, "plastic strain");
    close(out.answer.stress[0], stress, 1e-7, "stress");
    let slope = YOUNG * GAIN / (YOUNG + GAIN);
    close(out.answer.slope.unwrap()[0][0], slope, 1e-7, "slope");
    assert!(out.answer.slope.unwrap()[1] == [0.0; 6]);
    // The surface has moved: it yields sooner on the way back.
    let again = stress - 2.0 * (250.0 + (1.0 - MOVING) * GAIN * p);
    let at = 0.01 + (again - stress) / YOUNG;
    let (before, _) = pulled(at + 1e-6, &out, &kept);
    close(before.answer.stress[0], again + 0.21, 1e-7, "elastic");
    let (after, _) = pulled(at - 1e-5, &out, &kept);
    let stress = again - 1e-5 * slope;
    close(after.answer.stress[0], stress, 1e-7, "yields again");
}

/// From far away the wrapper settles as fast as Newton's method does: that
/// needs the slope that belongs to the step.
#[test]
fn a_bar_settles_in_few_rounds() {
    let law = own(metal(curve()));
    let (_, kept) = ask(&law, &step(FIRST, [0.0; 6], 0.0), &fresh(&law));
    let (_, kept) = ask(&law, &step(SECOND, FIRST, 0.0), &kept);
    let mut guess = SECOND;
    guess[0] = 0.01;
    let mut keeps = kept.clone();
    let out = freed(&law, &step(guess, SECOND, 0.0), &BAR, &kept, &mut keeps).unwrap();
    assert!(out.rounds <= 6, "{}", out.rounds);
}

/// A sheet of an elastic law: plane stress.
#[test]
fn a_sheet_has_no_stress_across() {
    let law = own(steel());
    let strain = [1e-3, 0.5e-3, 0.0, 0.0, 0.0, 0.4e-3];
    let new = fresh(&law);
    let mut keeps = new.clone();
    let out = freed(&law, &step(strain, [0.0; 6], 0.0), &SHEET, &new, &mut keeps).unwrap();
    let plate = YOUNG / (1.0 - 0.09);
    let want = [
        plate * (1e-3 + 0.3 * 0.5e-3),
        plate * (0.5e-3 + 0.3 * 1e-3),
        0.0,
        0.0,
        0.0,
        YOUNG / 2.6 * 0.4e-3,
    ];
    near(&out.answer.stress, &want, 1e-6);
    close(out.strain[2], -0.3 / 0.7 * 1.5e-3, 1e-9, "thinner");
    let d = out.answer.slope.unwrap();
    near(
        &[d[0][0], d[0][1], d[5][5]],
        &[plate, 0.3 * plate, YOUNG / 2.6],
        1e-4,
    );
}

/// Springs along the axes of the material, each of its own stiffness.
#[derive(Debug)]
struct Fibres;

impl PointLaw for Fibres {
    fn about(&self) -> About {
        About {
            numbers: &[],
            shear: 1_000.0,
            bulk: 3_000.0,
            shares_volume: false,
            needs_time: false,
            symmetric: true,
            stiffens: false,
            lets_go: None,
        }
    }

    fn answer(&self, s: &PointStep, _: &[f64], _: &mut [f64]) -> Result<PointAnswer, PointFault> {
        let stiff = [9_000.0, 2_000.0, 1_000.0, 500.0, 600.0, 700.0];
        let stress: Six = std::array::from_fn(|k| stiff[k] * s.strain[k]);
        let work: f64 = stress.iter().zip(&s.strain).map(|(a, b)| a * b).sum();
        Ok(PointAnswer {
            stress,
            slope: None,
            stored: 0.5 * work,
            lost: 0.0,
            flowed: 0.0,
            crept: 0.0,
        })
    }
}

/// With the first axis of the material along y the stiff direction is y; the
/// energy does not depend on who looks.
#[test]
fn a_law_with_directions_turns_with_them() {
    let axes = [[0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];
    let turned = OwnLaw::new(Turned::new(OwnLaw::new(Fibres), axes));
    assert_eq!(turned.unusable(), None);
    let strain = [1e-3, 2e-3, 3e-3, 4e-3, 5e-3, 6e-3];
    let (out, _) = ask(&turned, &step(strain, [0.0; 6], 0.0), &[]);
    // yz of the body is 1-3 of the material, xz is -2-3, xy is -1-2.
    near(&out.stress, &[2.0, 18.0, 3.0, 2.4, 2.5, 4.2], 1e-12);
    let d = out.slope.unwrap();
    let diagonal: Six = std::array::from_fn(|k| d[k][k]);
    let want = [2_000.0, 9_000.0, 1_000.0, 600.0, 500.0, 700.0];
    near(&diagonal, &want, 1e-3);
    // Any turn of metal, which has no directions, changes nothing.
    let (s, c) = 0.7f64.sin_cos();
    let any = [[c, s, 0.0], [-s, c, 0.0], [0.0, 0.0, 1.0]];
    let plain = own(metal(curve()));
    let same = OwnLaw::new(Turned::new(plain.clone(), any));
    let (a, _) = ask(&plain, &step(FIRST, [0.0; 6], 0.0), &fresh(&plain));
    let (b, _) = ask(&same, &step(FIRST, [0.0; 6], 0.0), &fresh(&plain));
    near(&b.stress, &a.stress, 1e-9);
    assert!(apart(&b.slope.unwrap(), &a.slope.unwrap()) < 1e-12);
    let slanted = [[1.0, 0.1, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let slanted = OwnLaw::new(Turned::new(plain, slanted));
    assert!(slanted.unusable().is_some());
}

/// The end of a curve that says no more is told, and rubber is no law of small
/// strains.
#[test]
fn what_has_no_answer_says_so() {
    let ends = Hardening::table(vec![[0.0, 250.0], [1e-3, 260.0]], Beyond::Refuse);
    let law = own(metal(ends));
    let mut keeps = fresh(&law);
    let out = law.answer(&step(FIRST, [0.0; 6], 0.0), &fresh(&law), &mut keeps);
    assert!(matches!(out, Err(PointFault::EndOfData(_))), "{out:?}");
    assert!(BuiltIn::new(Law::neo_hooke(1.0, 100.0)).is_none());
}
