// SPDX-License-Identifier: AGPL-3.0-or-later
//! Foam, honeycomb, ground, concrete and cast iron against numbers worked
//! out apart from this code.

use crate::*;
use kangal_fe::nonlinear::point::{freed, OwnLaw, PointAnswer, PointFault, PointStep, SHEET};

type Six = [f64; 6];

fn step(strain: Six, before: Six) -> PointStep {
    PointStep {
        strain,
        before,
        seconds: 0.0,
        size: 10.0,
        mean: None,
        slope: true,
    }
}

fn milli(v: Six) -> Six {
    v.map(|v| 1e-3 * v)
}

fn ask(law: &dyn PointLaw, s: &PointStep, kept: &[f64]) -> (PointAnswer, Vec<f64>) {
    assert_eq!(law.fault(), None);
    let mut keeps = kept.to_vec();
    let answer = law.answer(s, kept, &mut keeps).unwrap();
    (answer, keeps)
}

fn fresh(law: &dyn PointLaw) -> Vec<f64> {
    vec![0.0; law.about().numbers.len()]
}

fn near(got: &[f64], want: &[f64], off: f64) {
    assert_eq!(got.len(), want.len());
    for (g, w) in got.iter().zip(want) {
        assert!((g - w).abs() <= off, "{got:?} is not {want:?}");
    }
}

/// Pressed along z by the strain `e`, the sides held.
fn pressed(e: f64) -> Six {
    [0.0, 0.0, -e, 0.0, 0.0, 0.0]
}

/// Walks through strains; the work done, that lost and that held at the end.
fn balance(law: &dyn PointLaw, path: &[Six]) -> [f64; 3] {
    let mut kept = fresh(law);
    let (mut before, mut stress) = ([0.0; 6], [0.0; 6]);
    let (mut work, mut lost, mut stored) = (0.0, 0.0, 0.0);
    for strain in path {
        let (own, keeps) = ask(law, &step(*strain, before), &kept);
        for k in 0..6 {
            work += 0.5 * (stress[k] + own.stress[k]) * (strain[k] - before[k]);
        }
        lost += own.lost;
        stored = own.stored;
        (kept, before, stress) = (keeps, *strain, own.stress);
    }
    [work, lost, stored]
}

fn foam(returns: f64) -> Foam {
    let at = |k: u32| {
        let u = 0.01 * f64::from(k);
        [u, 0.2 * (1.0 + 2.0 * u.powi(3) / (1.0 - u / 0.9))]
    };
    Foam {
        young: 12.0,
        crush: (0..=80).map(at).collect(),
        pull: 0.1,
        returns,
        faster: Vec::new(),
    }
}

#[test]
fn foam_crushes_by_its_curve_and_not_sideways() {
    let law = foam(0.0);
    let (own, kept) = ask(&law, &step(pressed(0.3), [0.0; 6]), &fresh(&law));
    // Straight lines between points of the curve 0.01 apart.
    near(
        &own.stress,
        &[0.0, 0.0, -0.209_780_950, 0.0, 0.0, 0.0],
        2e-5,
    );
    // Let go by a little it is elastic, pulled back it bears a tenth.
    let (back, _) = ask(&law, &step(pressed(0.29), pressed(0.3)), &kept);
    near(
        &back.stress,
        &[0.0, 0.0, own.stress[2] + 0.12, 0.0, 0.0, 0.0],
        1e-9,
    );
    let (pulled, _) = ask(&law, &step(pressed(0.2), pressed(0.3)), &kept);
    near(&pulled.stress, &[0.0, 0.0, 0.1, 0.0, 0.0, 0.0], 1e-9);
    // Full, it is as stiff as the block.
    let (full, _) = ask(&law, &step(pressed(2.0), pressed(1.9)), &fresh(&law));
    assert!(full.stress[2] < -1.0, "{:?}", full.stress);
}

#[test]
fn a_foam_of_a_known_solid_starts_to_crush_where_the_rule_says() {
    assert!((Foam::of_yielding(50.0, 0.05) - 0.167_705_098).abs() < 1e-9);
    assert!((Foam::full_at(0.05) - 0.916_667).abs() < 1e-6);
}

#[test]
fn foam_loses_what_it_does_not_give_back() {
    let there = (1..=300).map(|k| pressed(1e-3 * f64::from(k)));
    let back = (0..300).rev().map(|k| pressed(1e-3 * f64::from(k)));
    let path: Vec<Six> = there.chain(back).collect();
    for (returns, given) in [(0.0, 0.0), (1.0, 1.0)] {
        let law = Foam {
            pull: 1e-3,
            ..foam(returns)
        };
        let [work, lost, stored] = balance(&law, &path);
        let [up, ..] = balance(&law, &path[..300]);
        // What the corners between two steps leave.
        assert!(
            (work - lost - stored).abs() < 0.03 * up,
            "{work} {lost} {stored}"
        );
        let share = 1.0 - work / up;
        assert!((share - given).abs() < 0.2, "{returns}: {share}");
    }
}

#[test]
fn foam_carries_more_when_it_is_crushed_fast() {
    let law = Foam {
        faster: vec![[0.0, 1.0], [10.0, 1.5]],
        ..foam(0.0)
    };
    let at = |seconds: f64| {
        let s = PointStep {
            seconds,
            ..step(pressed(0.3), pressed(0.0))
        };
        ask(&law, &s, &fresh(&law)).0.stress[2]
    };
    let slow = at(0.0);
    // By 0.2592 in 0.02 s: beyond the last speed.
    assert!((at(0.02) / slow - 1.5).abs() < 1e-9);
}

/// Pressed alike from all sides it bears B, sheared A.
#[test]
fn foam_pressed_from_all_sides_has_its_own_strength() {
    let law = FoamAllRound {
        young: 12.0,
        filled: 0.05,
        shape: [0.2, 0.0, 1.0],
        mean: [0.1, 4.0, 2.0],
    };
    let (own, _) = ask(
        &law,
        &step([-0.1, -0.1, -0.1, 0.0, 0.0, 0.0], [0.0; 6]),
        &fresh(&law),
    );
    let filled = 0.05 * 0.3f64.exp();
    let want = -(0.1 + 4.0 * filled * filled);
    near(&own.stress, &[want, want, want, 0.0, 0.0, 0.0], 1e-12);
    let (own, _) = ask(
        &law,
        &step([0.0, 0.0, 0.0, 0.0, 0.0, 0.2], [0.0; 6]),
        &fresh(&law),
    );
    near(&own.stress[5..], &[0.2 / 3f64.sqrt()], 1e-12);
}

fn honeycomb() -> CurvesApart {
    let flat = |v: f64| vec![[0.0, v], [0.8, v]];
    CurvesApart {
        stiffness: [50.0, 50.0, 1000.0, 200.0, 200.0, 50.0],
        pushed: [flat(0.5), flat(0.5), flat(4.0)],
        pulled: [flat(1.0), flat(1.0), flat(6.0)],
        sheared: [flat(2.0), flat(2.0), flat(1.0)],
        full_at: 0.7,
        solid: Moduli::new(70_000.0, 0.33),
        solid_yields: 250.0,
    }
}

#[test]
fn honeycomb_bears_in_each_direction_by_its_own_curve() {
    let law = honeycomb();
    let strain = [0.0, 0.01, -0.1, 0.0, 0.05, 0.0];
    let (own, kept) = ask(&law, &step(strain, [0.0; 6]), &fresh(&law));
    // Stiffer by the share it is crushed.
    let crushed = 1.0 - (-0.09f64).exp();
    let stiff = 50.0 + crushed / 0.7 * (70_000.0 - 50.0);
    near(
        &own.stress,
        &[0.0, 1.0f64.min(0.01 * stiff), -4.0, 0.0, 2.0, 0.0],
        1e-9,
    );
    near(&kept[6..], &[crushed], 1e-12);
    // Full: the solid. Its mean stress has no end, its shape has.
    let (full, _) = ask(&law, &step(pressed(1.3), pressed(1.25)), &fresh(&law));
    let [_, _, z, ..] = full.stress;
    assert!(
        (full.stress[0] - z - 250.0).abs() < 1e-6,
        "{:?}",
        full.stress
    );
    assert!(z < -1_000.0);
}

fn ground() -> Friction {
    let angles = [30f64, 10.0].map(f64::to_radians);
    Friction {
        hardens: 50.0,
        ..Friction::of_angles(Moduli::new(20_000.0, 0.2), angles, 1.0, 0.0)
    }
}

#[test]
fn ground_bears_by_its_friction() {
    let law = ground();
    near(
        &[law.rise, law.opens, law.holds],
        &[1.2, 0.368_633_890, 2.078_460_969],
        1e-9,
    );
    let strain = milli([-3.0, 1.0, -0.5, 0.4, -1.0, 2.0]);
    let s = step(strain, [0.0; 6]);
    let (own, kept) = ask(&law, &s, &fresh(&law));
    let want = [
        -54.011_025_06,
        -13.530_575_73,
        -28.710_744_23,
        2.024_022_47,
        -5.060_056_17,
        10.120_112_33,
    ];
    near(&own.stress, &want, 1e-7);
    near(&kept[6..], &[0.001_051_369_289_017], 1e-13);
    near(
        &[kept[0] + kept[1] + kept[2]],
        &[0.000_387_570_350_549],
        1e-13,
    );
    // The slope is the mean of itself and its mirror.
    let found = kangal_fe::nonlinear::point::slope_by_differences(&law, &s, &fresh(&law));
    let found = six::symmetric(&found.unwrap());
    let slope = own.slope.unwrap();
    for (a, b) in slope.iter().flatten().zip(found.iter().flatten()) {
        assert!(
            (a - b).abs() < 1e-5 * 20_000.0,
            "{slope:?} is not {found:?}"
        );
    }
}

#[test]
fn ground_pulled_from_all_sides_ends_at_the_point() {
    let law = ground();
    let strain = milli([1.0, 1.2, 0.9, 0.1, 0.0, 0.0]);
    let (own, kept) = ask(&law, &step(strain, [0.0; 6]), &fresh(&law));
    let mean = 2.061_472_89;
    near(&own.stress, &[mean, mean, mean, 0.0, 0.0, 0.0], 1e-7);
    near(&kept[6..], &[0.007_906_129_96], 1e-9);
    // With a cut for pull it ends there.
    let cut = Friction { pull: 0.5, ..law };
    let (own, _) = ask(&cut, &step(strain, [0.0; 6]), &fresh(&cut));
    let sum: f64 = own.stress[..3].iter().sum();
    assert!((sum - 1.5).abs() < 1e-9, "{:?}", own.stress);
}

fn concrete(pressed: bool) -> Cracking {
    let moduli = Moduli::new(30_000.0, 0.2);
    Cracking {
        moduli,
        pull: 3.0,
        energy: 0.1,
        pressed: pressed.then(|| Friction::of_strengths(moduli, 30.0, 34.8, 0.0)),
    }
}

/// Torn along x with the sides held at no strain, an element of 10 mm takes
/// the energy of its crack; the stress of the sides is their part of it.
#[test]
fn a_crack_takes_its_energy() {
    let moduli = Moduli::new(30_000.0, 0.0);
    let law = Cracking {
        moduli,
        ..concrete(false)
    };
    let path: Vec<Six> = (1..=6000)
        .map(|k| {
            [
                2e-6 * f64::from(k) * (1.0 + 0.002 * f64::from(k)),
                0.0,
                0.0,
                0.0,
                0.0,
                0.0,
            ]
        })
        .collect();
    let [work, lost, _] = balance(&law, &path);
    // N/mm over a length of 10 mm.
    assert!((10.0 * work / 0.1 - 1.0).abs() < 0.01, "{work}");
    assert!((10.0 * lost / 0.1 - 1.0).abs() < 0.03, "{lost}");
}

#[test]
fn a_crack_closes_and_needs_small_elements() {
    let law = concrete(true);
    let open = milli([2.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
    let (own, kept) = ask(&law, &step(open, [0.0; 6]), &fresh(&law));
    assert!(own.stress[0] > 0.0 && own.stress[0] < 2.0 && kept[8] > 0.9);
    // Pressed again it bears as if it were whole.
    let shut = milli([-0.3, 0.0, 0.0, 0.0, 0.0, 0.0]);
    let whole = ask(&law, &step(shut, [0.0; 6]), &fresh(&law)).0.stress;
    let after = ask(&law, &step(shut, open), &kept).0.stress;
    near(&after, &whole, 1e-9);
    let long = longest_element(30_000.0, 3.0, 0.1);
    assert!((long - 666.666_667).abs() < 1e-5);
    let s = PointStep {
        size: 1.01 * long,
        ..step(open, [0.0; 6])
    };
    let mut keeps = fresh(&law);
    let own = law.answer(&s, &fresh(&law), &mut keeps);
    assert!(matches!(own, Err(PointFault::Failed(_))));
}

/// Pressed one way it bears its strength, two ways the larger one.
#[test]
fn concrete_is_crushed_at_its_strengths() {
    let law = OwnLaw::new(concrete(true));
    let (mut kept, mut before) = (vec![0.0; law.about().numbers.len()], [0.0; 6]);
    let mut last = [0.0; 6];
    for k in 1..=20 {
        let e = -2e-4 * f64::from(k);
        // Two directions pressed, the third free.
        let mut s = step([e, e, before[2], 0.0, 0.0, 0.0], before);
        s.slope = true;
        let mut keeps = kept.clone();
        let own = freed(&law, &s, &SHEET, &kept, &mut keeps).unwrap();
        (kept, before, last) = (keeps, own.strain, own.answer.stress);
    }
    near(&last[..3], &[-34.8, -34.8, 0.0], 1e-3);
}

fn iron() -> CastIron {
    CastIron {
        moduli: Moduli::new(110_000.0, 0.26),
        pulled: Flow::Points(vec![[0.0, 150.0]]),
        pressed: Flow::Points(vec![[0.0, 450.0]]),
    }
}

#[test]
fn cast_iron_yields_by_pull_and_later_by_push() {
    let law = iron();
    let at = |strain: Six| ask(&law, &step(milli(strain), [0.0; 6]), &fresh(&law));
    let (own, kept) = at([3.0, -1.0, -1.0, 0.0, 0.0, 0.0]);
    let side = -95.945_946;
    near(&own.stress, &[150.0, side, side, 0.0, 0.0, 0.0], 1e-5);
    near(&kept[6..], &[0.001_182_8, 0.0], 1e-7);
    let (own, kept) = at([-6.0, 1.6, 1.6, 0.0, 0.0, 0.0]);
    let side = -63.888_889;
    near(
        &own.stress,
        &[-513.888_889, side, side, 0.0, 0.0, 0.0],
        1e-5,
    );
    near(&kept[6..], &[0.0, 0.001_630_3], 1e-7);
    // Sheared it yields by pull.
    let (own, _) = at([0.0, 0.0, 0.0, 0.0, 0.0, 8.0]);
    let pull = crate::pulls::split(&own.stress).sorted()[0];
    assert!((pull - 150.0).abs() < 1e-6, "{:?}", own.stress);
    // Pulled two ways, neither goes above its strength.
    let (own, _) = at([3.0, 2.0, -1.0, 0.0, 0.0, 0.0]);
    near(&own.stress[..2], &[150.0, 150.0], 1e-6);
}

#[test]
fn unusable_values_are_refused() {
    let mut far = ground();
    far.opens = 2.0;
    assert!(far.fault().is_some());
    let wrong = CastIron {
        pressed: Flow::Points(vec![[0.0, 100.0]]),
        ..iron()
    };
    assert!(wrong.fault().is_some());
    let mut full = honeycomb();
    full.full_at = 1.2;
    assert!(full.fault().is_some());
    let mut soft = foam(0.0);
    soft.crush[0][0] = 0.1;
    assert!(soft.fault().is_some());
}
