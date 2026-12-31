// SPDX-License-Identifier: AGPL-3.0-or-later
//! Whole cases against hand calculations and states with a known answer.

use kangal_fatigue::*;

type Tensor = [f64; 6];

/// Endurance limit 250 MPa at a million cycles, slope 10; 600 MPa tensile,
/// 400 MPa yield strength.
fn steel() -> StressLife {
    let curve = SnCurve::slope(250.0, 1e6, 10.0, Some(-1.0)).unwrap();
    StressLife::new(curve, Some(600.0), Some(400.0))
}

fn pull(s: f64) -> Tensor {
    [s, 0.0, 0.0, 0.0, 0.0, 0.0]
}

fn shear(s: f64) -> Tensor {
    [0.0, 0.0, 0.0, 0.0, 0.0, s]
}

fn run(case: &FatigueCase) -> FatigueResult {
    compute(case, &mut |_| true).unwrap()
}

fn near(got: f64, want: f64, part: f64) {
    assert!((got / want - 1.0).abs() < part, "{got}, not {want}");
}

/// Zero to 300 MPa after Goodman: 150 / 250 + 150 / 600 = 0.85 of the limit;
/// zero to 400 MPa: a reversed 200 / (1 - 1/3) = 300 MPa.
#[test]
fn a_pulsating_pull_after_goodman() {
    let field = [pull(300.0), pull(400.0), pull(0.0), pull(-300.0)];
    let mut case = FatigueCase::new(&field, Loading::ZeroToMax, Strength::Stress(steel()));
    case.wanted = 1e5;
    let r = run(&case);
    assert_eq!(r.life[0], f64::INFINITY);
    assert_eq!(r.state[0], State::Endless);
    near(r.life[1], 1e6 * (250.0f64 / 300.0).powi(10), 1e-9);
    near(r.damage[1], 1e5 / r.life[1], 1e-12);
    assert_eq!((r.safety[2], r.life[2]), (f64::INFINITY, f64::INFINITY));
    // Compression has no credit and no harm from the mean: 150 of the limit.
    let s5 = 250.0 * 10f64.powf(0.1);
    near(r.safety[3], s5 / 150.0, 1e-9);
    // 1 / n = 150 / S + 150 / 600, with S of the wanted life.
    near(r.safety[0], 1.0 / (150.0 / s5 + 0.25), 1e-9);
    assert_eq!(r.worst.node, 1);
    case.wanted = 1e8;
    near(run(&case).safety[0], 1.0 / 0.85, 1e-9);
}

/// The wanted life at the load times the safety is the life there.
#[test]
fn the_safety_and_the_life_agree() {
    let field = [
        pull(170.0),
        shear(90.0),
        [80.0, -30.0, 10.0, 20.0, 0.0, 40.0],
    ];
    let history = Loading::History(vec![0.0, 1.0, -0.4, 0.7, 0.1, 0.9]);
    for measure in [
        Measure::SignedVonMises,
        Measure::LargestPrincipal,
        Measure::CriticalNormal,
        Measure::CriticalShear(0.3),
    ] {
        let mut case = FatigueCase::new(&field, history.clone(), Strength::Stress(steel()));
        case.measure = measure;
        case.wanted = 2e5;
        let r = run(&case);
        for node in 0..3 {
            let mut loaded = case.clone();
            loaded.scale = r.safety[node];
            near(run(&loaded).life[node], 2e5, 1e-3);
        }
    }
}

/// Two blocks: 10 cycles of 300 and 1000 of 260 MPa, reversed.
#[test]
fn a_spectrum_adds_up_after_miner() {
    let field = [pull(100.0)];
    let block = |s: f64, cycles: f64| Block {
        max: s,
        min: -s,
        cycles,
    };
    let loading = Loading::Blocks(vec![block(3.0, 10.0), block(2.6, 1000.0)]);
    let case = FatigueCase::new(&field, loading, Strength::Stress(steel()));
    let n = |s: f64| 1e6 * (250.0f64 / s).powi(10);
    near(
        run(&case).life[0],
        1.0 / (10.0 / n(300.0) + 1000.0 / n(260.0)),
        1e-9,
    );
}

#[test]
fn small_cycles_count_when_told_to() {
    let field = [pull(100.0)];
    let loading = Loading::Blocks(vec![
        Block {
            max: 3.0,
            min: -3.0,
            cycles: 1.0,
        },
        Block {
            max: 2.0,
            min: -2.0,
            cycles: 1e4,
        },
    ]);
    let mut strength = steel();
    let n = |s: f64, k: i32| 1e6 * (250.0f64 / s).powi(k);
    for (below, small) in [
        (Below::AsCurve, 0.0),
        (Below::Flatter, 1e4 / n(200.0, 19)),
        (Below::SameSlope, 1e4 / n(200.0, 10)),
    ] {
        strength.below = below;
        let case = FatigueCase::new(&field, loading.clone(), Strength::Stress(strength.clone()));
        let r = run(&case);
        near(r.life[0], 1.0 / (1.0 / n(300.0, 10) + small), 1e-9);
        let free = r.notes.contains(&Note::SmallCyclesFree(1));
        assert_eq!(free, below == Below::AsCurve);
    }
}

/// A shaft that turns under a constant bending force: at every point of the
/// surface the pull goes round as a sine. The two static cases are bending
/// about two axes.
#[test]
fn a_turning_shaft_is_reversed_everywhere() {
    let points = 12;
    let angle = |i: usize| i as f64 * std::f64::consts::TAU / points as f64;
    let about = |f: fn(f64) -> f64| -> Vec<Tensor> {
        (0..points).map(|i| pull(300.0 * f(angle(i)))).collect()
    };
    let (y, z) = (about(f64::sin), about(f64::cos));
    let steps = (0..24)
        .map(|i| {
            let turn = i as f64 * std::f64::consts::TAU / 24.0;
            vec![turn.sin(), turn.cos()]
        })
        .collect();
    let mut case = FatigueCase::combined(
        vec![&y, &z],
        Loading::Combined(steps),
        Strength::Stress(steel()),
    );
    let want = 1e6 * (250.0f64 / 300.0).powi(10);
    for measure in [
        Measure::CriticalShear(0.3),
        Measure::CriticalNormal,
        Measure::SignedVonMises,
        Measure::LargestPrincipal,
    ] {
        case.measure = measure;
        for life in run(&case).life {
            near(life, want, 1e-3);
        }
    }
}

/// Reversed shear: von Mises gives sqrt(3) times the shear, the principal
/// stress the shear itself, Findley's plane is worked out by hand:
/// `t (1 + k²)^½` against `s/2 (k + (1 + k²)^½)` of a pull.
#[test]
fn reversed_shear_by_every_measure() {
    let field = [shear(180.0)];
    let mut case = FatigueCase::new(&field, Loading::Reversed, Strength::Stress(steel()));
    case.wanted = 1e7;
    let k = 0.3f64;
    let root = k.hypot(1.0);
    for (measure, reversed) in [
        (Measure::SignedVonMises, 180.0 * 3f64.sqrt()),
        (Measure::LargestPrincipal, 180.0),
        (Measure::CriticalNormal, 180.0),
        (Measure::CriticalShear(k), 2.0 * 180.0 * root / (k + root)),
    ] {
        case.measure = measure;
        near(run(&case).safety[0], 250.0 / reversed, 1e-4);
    }
}

/// Pull and shear a quarter turn apart: the signed von Mises stress of
/// 200 and 200/sqrt(3) MPa stays level, the planes still see a change.
#[test]
fn turning_principal_stresses_are_seen_by_the_planes() {
    let (a, b) = ([pull(260.0)], [shear(260.0 / 3f64.sqrt())]);
    let steps = (0..36)
        .map(|i| {
            let (sin, cos) = (i as f64 * std::f64::consts::PI / 18.0).sin_cos();
            vec![cos, sin]
        })
        .collect();
    let mut case = FatigueCase::combined(
        vec![&a, &b],
        Loading::Combined(steps),
        Strength::Stress(steel()),
    );
    assert_eq!(case.measure, Measure::CriticalShear(0.3));
    case.wanted = 1e7;
    let r = run(&case);
    // Never better than the pull alone, never worse than both in step.
    assert!(r.safety[0] <= 250.0 / 260.0 * 1.0001, "{}", r.safety[0]);
    assert!(r.safety[0] > 250.0 / (260.0 * 2f64.sqrt()));
}

/// A tightened bolt: 300 MPa always there, 50 MPa of load to and fro. After
/// Goodman 50 n / 250 + 300 / 600 = 1 gives n = 2.5.
#[test]
fn a_constant_stress_is_a_mean_that_does_not_grow() {
    let (load, tight) = ([pull(50.0)], [pull(300.0)]);
    let mut case = FatigueCase::new(&load, Loading::Reversed, Strength::Stress(steel()));
    case.constant = Some(&tight);
    case.wanted = 1e7;
    near(run(&case).safety[0], 2.5, 1e-9);
    case.loading = Loading::ZeroToMax;
    // 25 n / 250 + (300 + 25 n) / 600 = 1.
    near(run(&case).safety[0], 0.5 / (0.1 + 25.0 / 600.0), 1e-9);
    case.overload = Overload::Amplitude;
    near(run(&case).safety[0], (1.0 - 325.0 / 600.0) / 0.1, 1e-9);
}

#[test]
fn what_lies_outside_the_curve_is_said() {
    let field = [pull(570.0), pull(650.0), pull(100.0)];
    let mut strength = steel();
    let mut case = FatigueCase::new(
        &field,
        Loading::Ratio(0.9),
        Strength::Stress(strength.clone()),
    );
    // Means of 541, 617 and 95 MPa; the first is a reversed 28.5 / 0.0975 = 292.
    let r = run(&case);
    assert_eq!(r.state, [State::Finite, State::Broken, State::Endless]);
    assert_eq!((r.life[1], r.worst.node), (0.0, 1));
    assert!(r.safety[1] < 1.0 && r.safety[1] > 0.8);
    assert!(r.notes.contains(&Note::Yielding(2)) && r.notes.contains(&Note::Broken(1)));
    strength.mean = MeanStress::None;
    case.strength = Strength::Stress(strength);
    case.loading = Loading::Reversed;
    assert_eq!(run(&case).state[1], State::AboveCurve);
}

#[test]
fn strain_life_sees_the_overload_that_stress_life_cannot() {
    let field = [pull(700.0)];
    let life = estimate::strain_life(600.0, 206_000.0, estimate::Metal::Steel).unwrap();
    let mut factors: Vec<f64> = [0.3, -0.3].repeat(50);
    let mut case = FatigueCase::new(
        &field,
        Loading::History(factors.clone()),
        Strength::Strain(life),
    );
    case.wanted = 100.0;
    let quiet = run(&case);
    factors.push(1.0);
    case.loading = Loading::History(factors);
    let loaded = run(&case);
    assert!(loaded.life[0] < 0.2 * quiet.life[0]);
    assert_eq!(loaded.notes, [Note::Estimated]);
    let mut at_limit = case.clone();
    at_limit.scale = loaded.safety[0];
    near(run(&at_limit).life[0], 100.0, 1e-6);
}

#[test]
fn data_for_diagrams() {
    let field = [pull(100.0)];
    let loading = Loading::History(vec![0.0, 3.0, 1.0, 2.0, -1.0]);
    let case = FatigueCase::new(&field, loading, Strength::Stress(steel()));
    let cycles = node_cycles(&case, 0).unwrap();
    assert_eq!(cycles.len(), 2);
    let m = RainflowMatrix::of(&cycles, 4).unwrap();
    assert_eq!(m.ranges, [0.0, 100.0, 200.0, 300.0, 400.0]);
    assert_eq!(m.counts[3].iter().sum::<f64>(), 1.0);
    assert_eq!(m.counts[1].iter().sum::<f64>(), 1.0);
    let s = sensitivity(&case, 0, &[1.0, 1.1, 1.3]).unwrap();
    assert!(s[0].life >= s[1].life && s[1].life > s[2].life);
    near(s[0].safety, 1.1 * s[1].safety, 1e-9);
}

/// 300 MPa reversed on a slope of 10: five percent more stress take
/// 1 - 1.05^-10 = 39 percent of the life.
#[test]
fn an_error_of_the_stress_is_a_larger_one_of_the_life() {
    let field = [pull(300.0), pull(200.0)];
    let mut case = FatigueCase::new(&field, Loading::Reversed, Strength::Stress(steel()));
    case.wanted = 9e4;
    let r = run(&case);
    let q = judge_quality(&case, &r, 0.05).unwrap();
    let n = hand::basquin_cycles(300.0, 250.0, 1e6, 10.0);
    near(q.shortest, n * 1.05f64.powi(-10), 1e-9);
    near(q.longest, n * 0.95f64.powi(-10), 1e-9);
    assert_eq!((q.verdict, q.outside), (Verdict::Holds, 0));
    case.wanted = 1.2e5;
    let q = judge_quality(&case, &run(&case), 0.05).unwrap();
    assert_eq!(q.verdict, Verdict::Uncertain);
    case.wanted = 1e6;
    let q = judge_quality(&case, &run(&case), 0.05).unwrap();
    assert_eq!(q.verdict, Verdict::Fails);
    assert!(judge_quality(&case, &r, 1.5).is_err());
}

#[test]
fn the_hand_formulas_agree() {
    let field = [pull(300.0)];
    let mut case = FatigueCase::new(&field, Loading::ZeroToMax, Strength::Stress(steel()));
    case.wanted = 1e7;
    near(
        run(&case).safety[0],
        hand::goodman_safety(150.0, 150.0, 250.0, 600.0),
        1e-9,
    );
    near(
        hand::miner_repeats(&[(1.0, 100.0), (3.0, 100.0)]),
        25.0,
        1e-12,
    );
    near(hand::rupture_hours(24_000.0, 1000.0, 20.0), 1e4, 1e-9);
    near(hand::robinson_repeats(&[(2.0, 100.0)]), 50.0, 1e-12);
}

#[test]
fn refusals_have_a_reason() {
    static SHORT: [Tensor; 1] = [[100.0, 0.0, 0.0, 0.0, 0.0, 0.0]];
    let field = [pull(100.0); 2];
    let case = FatigueCase::new(&field, Loading::Reversed, Strength::Stress(steel()));
    let error = |change: &dyn Fn(&mut FatigueCase)| {
        let mut c = case.clone();
        change(&mut c);
        compute(&c, &mut |_| true).unwrap_err()
    };
    assert_eq!(
        error(&|c| c.constant = Some(&SHORT)),
        FatigueError::Sizes {
            expected: 2,
            got: 1
        }
    );
    assert_eq!(
        error(&|c| c.loading = Loading::between_two()),
        FatigueError::Factors { cases: 1, given: 2 }
    );
    let without = |c: &mut FatigueCase| {
        if let Strength::Stress(s) = &mut c.strength {
            s.tensile = None;
        }
    };
    assert_eq!(
        error(&without),
        FatigueError::Missing("the tensile strength")
    );
    assert!(matches!(
        error(&|c| c.loading = Loading::Ratio(1.0)),
        FatigueError::BadInput(_)
    ));
    assert!(matches!(
        error(&|c| c.wanted = 0.0),
        FatigueError::BadInput(_)
    ));
    assert_eq!(compute(&case, &mut |_| false), Err(FatigueError::Stopped));
}

/// The slowest way: every plane searched at each node, then the safety; two
/// cases that take turns, and two events that come more or less often.
#[test]
#[ignore = "a measurement"]
fn the_time_of_a_large_mesh() {
    let state = |i: usize| (i as f64 * 0.37).sin() * 200.0;
    let field = |shift: usize| -> Vec<Tensor> {
        (0..100_000)
            .map(|n| std::array::from_fn(|k| state(6 * n + k + shift)))
            .collect()
    };
    let (a, b) = (field(0), field(3));
    let event = |own: [f64; 2], times: f64| Event {
        steps: vec![vec![0.0; 2], own.to_vec()],
        times,
    };
    let events = Loading::Events(
        vec![event([1.0, 0.0], 1.0), event([0.0, 1.0], 1e4)],
        Meeting::Never,
    );
    for (name, loading) in [
        ("two cases", Loading::between_two()),
        ("two events", events),
    ] {
        for measure in [Measure::CriticalShear(0.3), Measure::CriticalNormal] {
            let mut case =
                FatigueCase::combined(vec![&a, &b], loading.clone(), Strength::Stress(steel()));
            case.measure = measure;
            let start = std::time::Instant::now();
            let r = run(&case);
            let sum: f64 = r.safety.iter().filter(|s| s.is_finite()).sum();
            println!("{name}, {measure:?}: {:?}, sum {sum}", start.elapsed());
        }
    }
}

/// Slope 5 with 200 MPa at a million, the mean not counted. A pull of 200 MPa
/// that comes 1000 times and a push of 150 that comes 10 000 times are, met as
/// badly as they can, 1000 cycles between both and 9000 pushes: 5.50 times the
/// damage of each by itself. On a searched plane and with one field the same.
#[test]
fn events_that_meet_do_more_than_each_by_itself() {
    let curve = SnCurve::slope(200.0, 1e6, 5.0, None).unwrap();
    let life = StressLife {
        below: Below::SameSlope,
        ..StressLife::new(curve, None, None)
    };
    let (a, b, one) = ([pull(200.0)], [pull(-150.0)], [pull(1.0)]);
    let event = |ends: [&[f64]; 2], times: f64| Event {
        steps: ends.map(<[f64]>::to_vec).into(),
        times,
    };
    let two = vec![
        event([&[0.0, 0.0], &[1.0, 0.0]], 1000.0),
        event([&[0.0, 0.0], &[0.0, 1.0]], 10_000.0),
    ];
    let single = vec![
        event([&[0.0], &[200.0]], 1000.0),
        event([&[0.0], &[-150.0]], 10_000.0),
    ];
    let n = |range: f64| 1e6 * (400.0f64 / range).powi(5);
    let met = 1000.0 / n(350.0) + 9000.0 / n(150.0);
    let apart = 1000.0 / n(200.0) + 10_000.0 / n(150.0);
    near(met, 0.000580, 1e-3);
    near(met / apart, 5.50, 1e-3);
    let strength = Strength::Stress(life);
    let of = |meeting| {
        let loading = Loading::Events(two.clone(), meeting);
        let case = FatigueCase::combined(vec![&a, &b], loading, strength.clone());
        FatigueCase {
            measure: Measure::CriticalNormal,
            ..case
        }
    };
    near(run(&of(Meeting::Worst)).life[0], 1.0 / met, 1e-6);
    near(run(&of(Meeting::Never)).life[0], 1.0 / apart, 1e-6);
    // One after the other they meet once.
    let once = 1.0 / n(350.0) + 999.0 / n(200.0) + 9_999.0 / n(150.0);
    near(run(&of(Meeting::InOrder)).life[0], 1.0 / once, 1e-6);
    let hardest = worst_meeting(&of(Meeting::Worst), 0).unwrap().unwrap();
    assert_eq!((hardest.events, hardest.cycle.count), ([0, 1], 1000.0));
    near(hardest.share, 1000.0 / n(350.0) / met, 1e-6);
    let case = FatigueCase::new(&one, Loading::Events(single, Meeting::Worst), strength);
    let r = run(&case);
    near(r.life[0], 1.0 / met, 1e-9);
    // The damage goes with the fifth power of the loads.
    near(r.safety[0], (1.0 / met / 1e6f64).powf(0.2), 1e-6);
    let counted = counted(&case, 0, 40).unwrap();
    assert_eq!((counted.len(), counted[0].count), (2, 1000.0));
}
