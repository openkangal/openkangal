// SPDX-License-Identifier: AGPL-3.0-or-later
//! Searches that go step by step along the slopes
//! (docs/design/goal-search.md, "Steps").

use kangal_optimize::{search, Answer, Goal, Limit, Search, Sense, Settings, Study, Variable};

const PARTS: usize = 8;

/// A beam of eight lengths that sticks out of a wall, each as high as it likes:
/// its volume, the largest stress of each length and how far its end goes
/// down, as parts of what is allowed.
fn beam(h: &[f64]) -> Vec<f64> {
    let part = 100.0 / PARTS as f64;
    let mut out = vec![h.iter().sum::<f64>() * part * 10.0];
    let mut bend = 0.0;
    for (i, h) in h.iter().enumerate() {
        let near = 100.0 - i as f64 * part;
        out.push(6.0 * 1000.0 * near / (10.0 * h * h) / 150.0);
        let far = near - part;
        bend += 4.0 * 1000.0 * (near.powi(3) - far.powi(3)) / (2.1e5 * 10.0 * h.powi(3));
    }
    out.push(bend / 0.35);
    out
}

fn answer(h: &[f64]) -> Answer {
    let v = beam(h);
    let slope = |n: usize, i: usize| {
        let at = |by: f64| {
            let mut own = h.to_vec();
            own[i] += by;
            beam(&own)[n]
        };
        (at(1e-5) - at(-1e-5)) / 2e-5
    };
    let slopes = (0..v.len()).map(|n| Some((0..PARTS).map(|i| slope(n, i)).collect()));
    Answer::of(&v[..1], &v[1..]).with_slopes(slopes.collect())
}

fn study() -> Study {
    let of = |i: usize| Variable::new(format!("h{i}"), 5.0, 60.0);
    let limit = |i: usize| Limit::at_most(format!("limit {i}"), 1.0);
    Study {
        variables: (0..PARTS).map(of).collect(),
        goals: vec![Goal {
            name: "volume".into(),
            sense: Sense::Least,
        }],
        limits: (0..=PARTS).map(limit).collect(),
    }
}

fn settings(start: f64, points: usize) -> Settings {
    Settings {
        points,
        start: Some(vec![start; PARTS]),
        slopes: true,
        steps: true,
        ..Settings::default()
    }
}

fn run(study: Study, settings: Settings, mut f: impl FnMut(&[f64]) -> Answer) -> Search {
    search(study, settings, &mut f, &mut |_| {}, &|| false).unwrap()
}

fn least(own: &Search) -> f64 {
    own.best().unwrap().values().unwrap().goals[0]
}

/// With the bending limited alone the best height is known: each length goes
/// with the fourth root of `near³ - far³`.
fn by_hand() -> f64 {
    let part = 100.0 / PARTS as f64;
    let of = |i: usize| {
        let near = 100.0 - i as f64 * part;
        4.0 * 1000.0 * (near.powi(3) - (near - part).powi(3)) / (2.1e5 * 10.0 * 0.35)
    };
    let all: Vec<f64> = (0..PARTS).map(of).collect();
    let sum: f64 = all.iter().map(|c| c.powf(0.25)).sum();
    all.iter().map(|c| c.powf(0.25) * sum.cbrt()).sum::<f64>() * part * 10.0
}

#[test]
fn eight_dimensions_under_nine_limits_need_few_steps() {
    // From a design that keeps the limits and from one that does not.
    for start in [50.0, 12.0] {
        let own = run(study(), settings(start, 40), answer);
        let count = own.points().len();
        println!("from {start}: {} after {count}", least(&own));
        assert!(least(&own) >= 0.999 * by_hand());
        assert!(count < 25, "{count}");
        if start == 50.0 {
            let first = own.points()[0].values().unwrap().goals[0];
            assert!(least(&own) < 0.6 * first);
        }
    }
    // Both ends are the same.
    let [a, b] = [50.0, 12.0].map(|s| least(&run(study(), settings(s, 40), answer)));
    assert!((a / b - 1.0).abs() < 5e-3, "{a} {b}");
}

#[test]
fn the_bending_alone_ends_at_the_heights_by_hand() {
    let only = |h: &[f64]| {
        let Answer::Values(v) = answer(h) else {
            unreachable!()
        };
        let slopes = vec![v.slopes[0].clone(), v.slopes[PARTS + 1].clone()];
        Answer::of(&v.goals, &v.limits[PARTS..]).with_slopes(slopes)
    };
    let study = Study {
        limits: vec![Limit::at_most("bend", 1.0)],
        ..study()
    };
    let own = run(study, settings(30.0, 40), only);
    assert!(
        (least(&own) / by_hand() - 1.0).abs() < 2e-3,
        "{}",
        least(&own)
    );
}

/// Every design that is called better is: each new best one keeps the limits
/// and is lighter, whatever noise the numbers have.
#[test]
fn noise_does_not_send_it_astray() {
    let mut count = 0u32;
    let rough = |h: &[f64]| {
        count += 1;
        let Answer::Values(mut v) = answer(h) else {
            unreachable!()
        };
        // A new mesh for every design: 1 % in the results, 10 % in the slopes.
        let noise = |n: usize| (f64::from(count) * 12.9898 + n as f64 * 78.233).sin();
        for (n, own) in v.limits.iter_mut().enumerate() {
            *own *= 1.0 + 0.01 * noise(n);
        }
        for (n, own) in v.slopes.iter_mut().flatten().enumerate() {
            own.iter_mut().for_each(|s| *s *= 1.0 + 0.1 * noise(50 + n));
        }
        Answer::Values(v)
    };
    let own = run(study(), settings(50.0, 40), rough);
    let clean = least(&run(study(), settings(50.0, 40), answer));
    assert!(own.best().unwrap().allowed);
    assert!(least(&own) < 1.04 * clean, "{} {clean}", least(&own));
}

#[test]
fn it_goes_on_where_it_stopped() {
    let whole = run(study(), settings(50.0, 40), answer);
    let told: Vec<_> = (whole.points().iter().take(3))
        .map(|p| (p.at.clone(), p.answer.clone()))
        .collect();
    let mut again = Search::going_on(study(), settings(50.0, 40), &told).unwrap();
    assert_eq!(again.next(1)[0], whole.points()[3].at);
    // One after the other: a second waits for what the first brings.
    assert!(again.next(1).is_empty() && !again.is_done());
}

/// Slopes that all point the wrong way: the search does without them.
#[test]
fn slopes_that_mislead_give_way_to_the_search() {
    let turned = |h: &[f64]| {
        let Answer::Values(mut v) = answer(h) else {
            unreachable!()
        };
        for own in v.slopes.iter_mut().flatten() {
            own.iter_mut().for_each(|s| *s = -*s);
        }
        Answer::Values(v)
    };
    let own = run(study(), settings(50.0, 40), turned);
    assert!(own.points().len() > 6);
    let first = own.points()[0].values().unwrap().goals[0];
    assert!(least(&own) < first);
}

/// Sheets come in whole steps, and a part that cannot be made is no step.
#[test]
fn steps_of_a_gauge_and_designs_that_fail() {
    let mut own_study = study();
    own_study.variables[0] = Variable::new("h0", 5.0, 60.0).stepped(1.0);
    let some = |h: &[f64]| match h[7] < 14.0 {
        true => Answer::Failed("the end is too thin".into()),
        false => answer(h),
    };
    let own = run(own_study, settings(50.0, 40), some);
    let best = own.best().unwrap();
    assert_eq!(best.at[0].fract(), 0.0);
    assert!(best.at[7] >= 14.0);
    let first = own.points()[0].values().unwrap().goals[0];
    assert!(least(&own) < 0.65 * first, "{} of {first}", least(&own));
}
