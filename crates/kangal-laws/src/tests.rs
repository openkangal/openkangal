// SPDX-License-Identifier: AGPL-3.0-or-later
//! Every law against numbers worked out apart from this code, and its slope
//! against differences.

use crate::*;
use kangal_fe::nonlinear::point::{
    freed, slope_by_differences, OwnLaw, PointAnswer, PointFault, PointStep, BAR,
};

type Six = [f64; 6];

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

fn milli(v: Six) -> Six {
    v.map(|v| 1e-3 * v)
}

fn plus(a: Six, b: Six) -> Six {
    std::array::from_fn(|k| a[k] + b[k])
}

fn fresh(law: &dyn PointLaw) -> Vec<f64> {
    vec![0.0; law.about().numbers.len()]
}

/// The answer, and what is kept then.
fn ask(law: &dyn PointLaw, s: &PointStep, kept: &[f64]) -> (PointAnswer, Vec<f64>) {
    assert_eq!(law.fault(), None);
    let mut keeps = kept.to_vec();
    let answer = law.answer(s, kept, &mut keeps).unwrap();
    (answer, keeps)
}

fn near(got: &[f64], want: &[f64], off: f64) {
    assert_eq!(got.len(), want.len());
    for (g, w) in got.iter().zip(want) {
        assert!((g - w).abs() <= off, "{got:?} is not {want:?}");
    }
}

/// The slope is the change of the stress, as a part of its largest number.
fn slope_fits(law: &dyn PointLaw, s: &PointStep, kept: &[f64], off: f64) {
    let own = ask(law, s, kept).0.slope.unwrap();
    let found = six::symmetric(&slope_by_differences(law, s, kept).unwrap());
    let largest = own.iter().flatten().fold(0.0f64, |m, v| m.max(v.abs()));
    for (a, b) in own.iter().flatten().zip(found.iter().flatten()) {
        assert!((a - b).abs() <= off * largest, "{own:?} is not {found:?}");
    }
}

/// A bar pulled along x, a step after the other.
struct Bar {
    law: OwnLaw,
    strain: Six,
    kept: Vec<f64>,
    lost: f64,
}

impl Bar {
    fn new(law: impl PointLaw + 'static) -> Bar {
        let law = OwnLaw::new(law);
        Bar {
            kept: vec![0.0; law.about().numbers.len()],
            law,
            strain: [0.0; 6],
            lost: 0.0,
        }
    }

    /// The stress at the strain `to`.
    fn go(&mut self, to: f64, seconds: f64) -> f64 {
        let mut guess = self.strain;
        guess[0] = to;
        let s = step(guess, self.strain, seconds);
        let mut keeps = self.kept.clone();
        let out = freed(&self.law, &s, &BAR, &self.kept, &mut keeps).unwrap();
        (self.kept, self.strain) = (keeps, out.strain);
        self.lost += out.answer.lost;
        out.answer.stress[0]
    }
}

fn steel() -> Moduli {
    Moduli::new(210_000.0, 0.3)
}

fn drifting() -> Drifting {
    let part = |stiffness, forgets| Middle { stiffness, forgets };
    Drifting {
        moduli: steel(),
        flow: Flow::Levelling {
            first: 200.0,
            gain: 100.0,
            speed: 10.0,
        },
        middles: [part(60_000.0, 600.0), part(8_000.0, 50.0), part(0.0, 0.0)],
        longest: f64::INFINITY,
    }
}

#[test]
fn drifting_yield_in_two_steps() {
    let law = drifting();
    let first = milli([3.0, -1.0, -1.0, 0.0, 0.0, 4.0]);
    let (a, kept) = ask(&law, &step(first, [0.0; 6], 0.0), &fresh(&law));
    let want = [
        315.186880612,
        104.906559694,
        104.906559694,
        0.0,
        0.0,
        105.140160459,
    ];
    near(&a.stress, &want, 1e-6);
    near(&[a.flowed], &[0.0023796457716], 1e-11);
    let second = plus(first, milli([-1.0, 2.0, 0.5, 0.3, -0.7, -3.0]));
    let next = step(second, first, 0.0);
    let (b, after) = ask(&law, &next, &kept);
    let want = [
        390.581593953,
        531.110159454,
        390.808246593,
        14.030191286,
        -32.737113001,
        -70.264282751,
    ];
    near(&b.stress, &want, 1e-6);
    near(&after[24..], &[0.00309565223226], 1e-11);
    let d = b.slope.unwrap();
    let sideways = 0.5 * (157_148.0222 + 158_074.6568);
    near(&[d[0][0], d[0][1]], &[227_997.6095, sideways], 1e-3);
    slope_fits(&law, &next, &kept, 1e-7);
    assert!(b.lost > 0.0);
    // A step that would forget too much is cut.
    let short = Drifting {
        longest: Drifting::LONGEST,
        ..law
    };
    let mut keeps = kept.clone();
    let cut = short.answer(&next, &kept, &mut keeps);
    assert_eq!(cut.map(drop), Ok(()));
    let mut keeps = fresh(&short);
    let cut = short.answer(&step(first, [0.0; 6], 0.0), &fresh(&short), &mut keeps);
    assert!(
        matches!(cut, Err(PointFault::TooLong(s)) if s < 0.4),
        "{cut:?}"
    );
}

/// Plastic strain to and fro by 0.004: the middles end at the sum of their
/// `C / g tanh(g e)`.
#[test]
fn a_loop_settles_at_its_height() {
    let law = Drifting {
        flow: Flow::Levelling {
            first: 200.0,
            gain: 0.0,
            speed: 0.0,
        },
        ..drifting()
    };
    let height = 200.0 + 129.947_537_005;
    // The elastic strain of the settled height goes on top.
    let end = 0.004 + height / 210_000.0;
    const STEPS: usize = 200;
    let mut bar = Bar::new(law);
    let mut tops = Vec::new();
    for half in 0..24 {
        let to = if half % 2 == 0 { end } else { -end };
        let from = bar.strain[0];
        let mut stress = 0.0;
        for k in 1..=STEPS {
            stress = bar.go(from + (to - from) * k as f64 / STEPS as f64, 0.0);
        }
        tops.push(stress);
    }
    let [.., top, bottom] = tops[..] else {
        panic!()
    };
    assert!((top / height - 1.0).abs() < 0.004, "{top}");
    assert!((bottom / height + 1.0).abs() < 0.004, "{bottom}");
}

/// One middle under a stress between 150 + R and -100 - R drifts by the same
/// strain each cycle: `(1 / g) ln((S² - 100²) / (S² - 150²))`.
#[test]
fn a_mean_stress_drifts_by_the_closed_amount() {
    let one = Middle {
        stiffness: 60_000.0,
        forgets: 300.0,
    };
    let law = Drifting {
        flow: Flow::Points(vec![[0.0, 200.0]]),
        middles: [one, Middle::default(), Middle::default()],
        ..drifting()
    };
    let mut bar = Bar::new(law);
    let mut ends = Vec::new();
    for _ in 0..4 {
        for (goal, steps) in [(350.0, 200), (-300.0, 200)] {
            let from = bar.kept[6] * 1.5 + 200.0 * f64::signum(goal);
            for k in 1..=steps {
                let want = from + (goal - from) * f64::from(k) / f64::from(steps);
                pulled_to(&mut bar, want);
            }
        }
        ends.push(bar.kept[0]);
    }
    let drift = ends[3] - ends[2];
    assert!((drift / 0.001_796_655_002_44 - 1.0).abs() < 0.02, "{drift}");
}

/// Finds the strain of a stress: the stress rises with the strain.
fn pulled_to(bar: &mut Bar, stress: f64) {
    let start = (bar.strain, bar.kept.clone(), bar.lost);
    let (mut low, mut high) = (start.0[0] - 3e-3, start.0[0] + 3e-3);
    for _ in 0..45 {
        (bar.strain, bar.kept, bar.lost) = (start.0, start.1.clone(), start.2);
        let to = 0.5 * (low + high);
        match bar.go(to, 0.0) > stress {
            true => high = to,
            false => low = to,
        }
    }
}

fn sheet() -> ByDirection {
    ByDirection {
        moduli: Moduli::new(70_000.0, 0.25),
        flow: Flow::Levelling {
            first: 200.0,
            gain: 200.0,
            speed: 20.0,
        },
        ratios: [1.00068, 0.906397, 1.02738, 0.851434, 0.799066, 0.909194],
    }
}

#[test]
fn yield_by_direction_in_one_step() {
    let law = sheet();
    let strain = milli([4.0, -3.0, 1.0, 2.0, -1.0, 5.0]);
    let s = step(strain, [0.0; 6], 0.0);
    let (a, kept) = ask(&law, &s, &fresh(&law));
    let want = [
        180.603800093,
        3.430585633,
        95.965614274,
        22.987579739,
        -10.644364389,
        61.962614855,
    ];
    near(&a.stress, &want, 1e-6);
    near(&[a.flowed], &[0.0026045916025], 1e-11);
    slope_fits(&law, &s, &fresh(&law), 1e-7);
    // The volume of the flow stays.
    assert!((kept[0] + kept[1] + kept[2]).abs() < 1e-15);
    // With all ratios 1 it is von Mises.
    let round = ByDirection {
        ratios: [1.0; 6],
        ..law
    };
    let same = Drifting {
        moduli: round.moduli,
        flow: round.flow.clone(),
        middles: [Middle::default(); MIDDLES],
        longest: Drifting::LONGEST,
    };
    let (a, b) = (
        ask(&round, &s, &fresh(&round)).0,
        ask(&same, &s, &fresh(&same)).0,
    );
    near(&a.stress, &b.stress, 1e-7);
}

#[test]
fn a_sheet_narrows_as_its_ratios_say() {
    let r = [1.740_329, 1.415_316, 1.087_878];
    let found = ByDirection::ratios_of_sheet(r);
    // The same metal, measured by the pull along x instead.
    let own = sheet().ratios.map(|v| v / 1.00068);
    near(
        &[found[1], found[2], found[5]],
        &[own[1], own[2], own[5]],
        1e-5,
    );
    let far = |ratios| ByDirection { ratios, ..sheet() }.fault();
    assert_eq!(far([1.0, 1.0, 3.0, 1.0, 1.0, 1.0]), None);
    // It would never yield some way.
    assert!(far([1.0, 1.0, 0.4, 1.0, 1.0, 1.0]).is_some());
    assert!(far([1.0, 1.0, 0.0, 1.0, 1.0, 1.0]).is_some());
}

fn staged() -> Staged {
    Staged {
        moduli: Moduli::new(170_000.0, 0.3),
        reference: 100.0,
        first: [2e-3, 2.0],
        settles: [0.02, 2.0],
        even: [1e-5, 5.0],
        third: None,
        speed: 1.0,
        uneven: f64::INFINITY,
    }
}

const HOUR: f64 = 3600.0;

/// A bolt held at its length, with even creep `1e-16 s^5`: backward steps give
/// 62.015 MPa after 1000 h in 500 steps, 61.898 in endless ones.
#[test]
fn a_held_bolt_loses_its_stress() {
    let law = Staged {
        first: [0.0, 1.0],
        settles: [0.0, 1.0],
        even: [1e-16 * 1e10, 5.0],
        ..staged()
    };
    let mut bar = Bar::new(law);
    let held = 300.0 / 170_000.0;
    assert!((bar.go(held, 0.0) - 300.0).abs() < 1e-6);
    let mut stress = 0.0;
    for _ in 0..500 {
        stress = bar.go(held, 2.0 * HOUR);
    }
    assert!((stress - 62.015).abs() < 1e-3, "{stress}");
}

/// The strain of a bar under `stress` that crept by `creep`.
fn crept(stress: f64, creep: f64) -> Six {
    let pulled = stress / 170_000.0;
    let across = -0.3 * pulled - 0.5 * creep;
    [pulled + creep, across, across, 0.0, 0.0, 0.0]
}

/// 100 h at 100 MPa, then 50 h at 150 MPa.
#[test]
fn the_stages_add_up() {
    let law = staged();
    let first = crept(100.0, 0.002_729_329_353_43);
    let (a, kept) = ask(&law, &step(first, [0.0; 6], 100.0 * HOUR), &fresh(&law));
    near(&a.stress[..2], &[100.0, 0.0], 1e-5);
    let second = crept(150.0, 0.009_004_848_470_78);
    let next = step(second, first, 50.0 * HOUR);
    let (b, after) = ask(&law, &next, &kept);
    near(&b.stress[..2], &[150.0, 0.0], 1e-5);
    near(&[after[6] + after[7]], &[0.009_004_848_470_78], 1e-10);
    slope_fits(&law, &next, &kept, 1e-4);
    // So long a step from 100 to 150 MPa is cut.
    let even = Staged {
        uneven: Staged::UNEVEN,
        ..law
    };
    let mut keeps = kept.clone();
    let cut = even.answer(&next, &kept, &mut keeps);
    assert_eq!(cut.err(), Some(PointFault::TooLong(0.5)));
}

/// `A = 1e-15, n = 5, B = 1e-15, m = 6` at 100 MPa.
#[test]
fn the_third_stage_runs_away() {
    let third = ThirdStage {
        life: 142.857_142_857,
        exponent: 6.0,
    };
    let law = Staged {
        first: [0.0, 1.0],
        settles: [0.0, 1.0],
        even: [1e-5, 5.0],
        third: Some(third),
        ..staged()
    };
    assert_eq!(law.fault(), None);
    let creep = 0.002_410_262_66;
    let strain = crept(100.0, creep);
    let hours = 0.9 * third.life;
    let (a, kept) = ask(&law, &step(strain, [0.0; 6], hours * HOUR), &fresh(&law));
    assert!((a.stress[0] - 100.0).abs() < 1e-4, "{:?}", a.stress);
    near(&kept[7..9], &[creep, 0.280_314_327], 1e-7);
    slope_fits(
        &law,
        &step(strain, [0.0; 6], hours * HOUR),
        &fresh(&law),
        1e-4,
    );
    // What it would have to creep is more than breaks it.
    let mut keeps = kept.clone();
    let next = step(strain.map(|v| 4.0 * v), strain, 0.2 * third.life * HOUR);
    let gone = law.answer(&next, &kept, &mut keeps);
    assert!(gone.is_err(), "{gone:?}");
}

fn solder(kelvin: f64) -> Solder {
    Solder {
        moduli: Moduli::new(40_000.0, 0.36),
        fluidity: Solder::fluidity(3501.0, 9320.0, kelvin),
        multiplier: 4.0,
        sensitivity: 0.25,
        ends_at: 30.2,
        end_exponent: 0.01,
        hardening: 180_000.0,
        hardening_exponent: 1.78,
        starts_at: 21.0,
        longest: Solder::LONGEST,
    }
}

#[test]
fn solder_carries_more_when_it_is_pulled_fast() {
    let cases = [
        (298.15, 1e-3, 42.085_032, 41.9209),
        (298.15, 1e-5, 30.436_727, 30.3271),
        (398.15, 1e-3, 22.830_195, 22.7524),
        (398.15, 1e-5, 13.036_174, 12.9950),
    ];
    for (kelvin, speed, settled, pulled) in cases {
        let law = solder(kelvin);
        assert!((law.settled(speed) - settled).abs() < 1e-5);
        let mut bar = Bar::new(law);
        let mut stress = 0.0;
        for k in 1..=400 {
            stress = bar.go(0.02 * f64::from(k) / 400.0, 0.02 / 400.0 / speed);
        }
        assert!(
            (stress / pulled - 1.0).abs() < 1e-3,
            "{stress} for {pulled}"
        );
    }
}

#[test]
fn the_slope_of_solder_is_its_change() {
    let law = solder(298.15);
    let first = milli([0.4, -0.2, -0.1, 0.0, 0.1, 0.3]);
    let (_, kept) = ask(&law, &step(first, [0.0; 6], 1.0), &fresh(&law));
    let next = step(first.map(|v| 1.3 * v), first, 1.0);
    slope_fits(&law, &next, &kept, 1e-4);
}

fn alloy() -> Alloy {
    let moduli = Moduli::new(55_000.0, 0.33);
    Alloy::at(moduli, 0.056, 7.4, [245.0, 230.0, 270.0, 280.0], 300.0)
}

#[test]
fn an_alloy_comes_back_along_a_loop() {
    let law = alloy();
    near(&law.up, &[407.0, 518.0], 1e-9);
    near(&law.back, &[222.0, 148.0], 1e-9);
    let mut bar = Bar::new(law);
    let course = [
        (0.02, 431.1062, 0.217_173),
        (0.04, 469.3701, f64::NAN),
        (0.066, 550.0, 1.0),
        (0.04, 196.1446, 0.650_602),
        (0.02, 170.3361, f64::NAN),
    ];
    for (to, stress, share) in course {
        let got = bar.go(to, 0.0);
        assert!((got - stress).abs() < 1e-3, "{got} for {stress}");
        assert!(share.is_nan() || (bar.kept[0] - share).abs() < 1e-6);
    }
    bar.go(0.0, 0.0);
    assert!(bar.kept[0].abs() < 1e-12);
    assert!((bar.lost - 15.54).abs() < 1e-6, "{}", bar.lost);
    // Too cold to come back by itself.
    let cold = Alloy::at(law.moduli, 0.056, 7.4, [245.0, 230.0, 270.0, 280.0], 275.0);
    assert!(cold.fault().is_some());
}

#[test]
fn the_slope_of_an_alloy_fits_on_every_branch() {
    let strain = milli([30.0, -12.0, -14.0, 4.0, -6.0, 10.0]);
    for share in [0.0, 0.95, 0.45] {
        slope_fits(&alloy(), &step(strain, strain, 0.0), &[share], 1e-7);
    }
}

fn seal() -> Seal {
    Seal {
        up: vec![
            [0.0, 0.0],
            [0.1, 5.0],
            [0.2, 20.0],
            [0.3, 45.0],
            [0.4, 80.0],
        ],
        back: vec![
            vec![[0.10, 0.0], [0.15, 4.0], [0.2, 20.0]],
            vec![[0.25, 0.0], [0.33, 20.0], [0.4, 80.0]],
        ],
        shear: 2.0,
    }
}

#[test]
fn a_seal_goes_back_between_its_measured_curves() {
    let law = seal();
    let at = |c: f64| [0.0, 0.0, -c, 0.0, 0.0, 0.0];
    let small = 1e-4 * 50.0 * 0.4;
    let (up, kept) = ask(&law, &step(at(0.3), [0.0; 6], 0.0), &fresh(&law));
    near(&[up.stress[2], kept[0]], &[-45.0, 0.3], small);
    assert!(up.lost > 0.0);
    for (c, pressure) in [(0.25, 16.135_714_3), (0.2, 3.909_375), (0.17, 0.0)] {
        let (a, after) = ask(&law, &step(at(c), at(0.3), 0.0), &kept);
        near(&[a.stress[2], after[0]], &[-pressure, 0.3], small);
        assert!(a.lost == 0.0 && a.stored < up.stored);
        slope_fits(&law, &step(at(c), at(0.3), 0.0), &kept, 1e-6);
    }
    // What went in is held or lost.
    let area = 0.25 + 1.25 + 3.25;
    near(&[up.stored + up.lost], &[area], small);
    let mut keeps = fresh(&law);
    let far = law.answer(&step(at(0.5), [0.0; 6], 0.0), &fresh(&law), &mut keeps);
    assert!(matches!(far, Err(PointFault::EndOfData(_))));
}
