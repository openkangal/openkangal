// SPDX-License-Identifier: AGPL-3.0-or-later
//! Searches whose values come with their slopes: fewer points when these are
//! right, and an end all the same when they mislead
//! (docs/design/goal-search.md, "Slopes").

use kangal_optimize::{search, Answer, Goal, Limit, Search, Sense, Settings, Study, Variable};

/// A cantilever, its width and height: mass, and how much of the stress and
/// of the bending allowed is used.
fn cantilever(p: &[f64]) -> [f64; 3] {
    let (b, h) = (p[0], p[1]);
    let (force, length, young) = (500.0, 200.0, 2.1e5);
    [
        7.85e-6 * b * h * length,
        6.0 * force * length / (b * h * h) / 120.0,
        4.0 * force * f64::powi(length, 3) / (young * b * h.powi(3)) / 0.5,
    ]
}

/// The slopes by hand: each value is a product of powers.
fn slopes(p: &[f64]) -> Vec<Option<Vec<f64>>> {
    let v = cantilever(p);
    let powers = [[1.0, 1.0], [-1.0, -2.0], [-1.0, -3.0]];
    let of = |(v, k): (f64, [f64; 2])| Some(vec![k[0] * v / p[0], k[1] * v / p[1]]);
    v.into_iter().zip(powers).map(of).collect()
}

fn plain(p: &[f64]) -> Answer {
    let v = cantilever(p);
    Answer::of(&v[..1], &v[1..])
}

fn run(with_slopes: bool, seed: u64, mut f: impl FnMut(&[f64]) -> Answer) -> Search {
    let study = Study {
        variables: vec![Variable::new("b", 5.0, 40.0), Variable::new("h", 5.0, 60.0)],
        goals: vec![Goal {
            name: "mass".into(),
            sense: Sense::Least,
        }],
        limits: vec![Limit::at_most("stress", 1.0), Limit::at_most("bend", 1.0)],
    };
    let settings = Settings {
        points: 40,
        start: Some(vec![26.0, 38.0]),
        seed,
        slopes: with_slopes,
        ..Settings::default()
    };
    search(study, settings, &mut f, &mut |_| {}, &|| false).unwrap()
}

/// The narrowest one as high as its stiffness asks for: less mass has none.
fn least() -> f64 {
    let bend = cantilever(&[5.0, 1.0])[2];
    let stress = cantilever(&[5.0, 1.0])[1];
    let height = bend.cbrt().max(stress.sqrt());
    cantilever(&[5.0, height])[0]
}

/// After how many points it is within 1 % of the best there is.
fn found_after(own: &Search) -> Option<usize> {
    let good = |p: &kangal_optimize::Point| {
        p.allowed && p.values().is_some_and(|v| v.goals[0] < 1.01 * least())
    };
    own.points().iter().position(good).map(|n| n + 1)
}

#[test]
fn slopes_spare_points() {
    let (mut without, mut with) = (0, 0);
    for seed in 1..5 {
        let own = run(false, seed, plain);
        without += found_after(&own).expect("found");
        let own = run(true, seed, |p| plain(p).with_slopes(slopes(p)));
        with += found_after(&own).expect("found with slopes");
        assert!(own.foretold().iter().all(|f| f.helps()));
    }
    println!("{without} points without, {with} with slopes, in four searches");
    assert!(4 * with < 3 * without, "{with} for {without}");
}

#[test]
fn wrong_slopes_are_found_out() {
    let turned = |p: &[f64]| {
        let turn = |s: Option<Vec<f64>>| s.map(|s| s.into_iter().map(|v| -v).collect());
        plain(p).with_slopes(slopes(p).into_iter().map(turn).collect())
    };
    let own = run(true, 1, turned);
    let best = own.best().unwrap().values().unwrap().goals[0];
    assert!(best < 1.02 * least(), "{best} for {}", least());
    assert!(own.foretold().iter().all(|f| !f.helps()));
}

/// Slopes of only some values, some of them no numbers; then none at all.
#[test]
fn what_has_no_slopes_is_searched_as_ever() {
    let some = |p: &[f64]| {
        let mut own = slopes(p);
        own[1] = None;
        own[2] = Some(vec![f64::NAN, 0.0]);
        plain(p).with_slopes(own)
    };
    let own = run(true, 2, some);
    assert!(found_after(&own).is_some());
    let told = own.foretold();
    assert!(told[0].of > 0 && told[1].of == 0 && told[2].of == 0);

    // Promised and not there: the first look is as large as usual.
    let own = run(true, 2, plain);
    assert!(found_after(&own).is_some());
    assert!(own.foretold().iter().all(|f| f.of == 0));
}
