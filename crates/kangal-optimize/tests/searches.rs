// SPDX-License-Identifier: AGPL-3.0-or-later
//! Searches with known answers.

use kangal_optimize::{
    hypervolume, search, Answer, Goal, Limit, Search, Sense, Settings, Study, StudyError, Told,
    Variable,
};
use std::f64::consts::PI;

fn least(name: &str) -> Goal {
    Goal {
        name: name.into(),
        sense: Sense::Least,
    }
}

fn run(study: Study, points: usize, mut f: impl FnMut(&[f64]) -> Answer) -> Search {
    let settings = Settings {
        points,
        ..Settings::default()
    };
    search(study, settings, &mut f, &mut |_| {}, &|| false).unwrap()
}

/// Branin's function, least value 0.397887 at three places.
#[test]
fn branin() {
    let study = Study {
        variables: vec![
            Variable::new("x", -5.0, 10.0),
            Variable::new("y", 0.0, 15.0),
        ],
        goals: vec![least("f")],
        limits: vec![],
    };
    let own = run(study, 45, |p| {
        let (x, y) = (p[0], p[1]);
        let a = y - 5.1 / (4.0 * PI * PI) * x * x + 5.0 / PI * x - 6.0;
        Answer::of(
            &[a * a + 10.0 * (1.0 - 1.0 / (8.0 * PI)) * x.cos() + 10.0],
            &[],
        )
    });
    let best = own.best().unwrap();
    let f = best.values().unwrap().goals[0];
    println!("{f} at {:?} after {} points", best.at, own.points().len());
    assert!(f - 0.397_887 < 0.004, "{f}");
}

/// Hartmann's function of three variables, least value -3.86278.
#[test]
fn hartmann() {
    const A: [[f64; 3]; 4] = [
        [3.0, 10.0, 30.0],
        [0.1, 10.0, 35.0],
        [3.0, 10.0, 30.0],
        [0.1, 10.0, 35.0],
    ];
    const P: [[f64; 3]; 4] = [
        [0.3689, 0.1170, 0.2673],
        [0.4699, 0.4387, 0.7470],
        [0.1091, 0.8732, 0.5547],
        [0.0381, 0.5743, 0.8828],
    ];
    let study = Study {
        variables: ["x", "y", "z"].map(|n| Variable::new(n, 0.0, 1.0)).to_vec(),
        goals: vec![Goal {
            name: "f".into(),
            sense: Sense::Most,
        }],
        limits: vec![],
    };
    let own = run(study, 50, |p| {
        let term = |i: usize| -> f64 {
            let r: f64 = (0..3).map(|j| A[i][j] * (p[j] - P[i][j]).powi(2)).sum();
            [1.0, 1.2, 3.0, 3.2][i] * (-r).exp()
        };
        Answer::of(&[(0..4).map(term).sum()], &[])
    });
    let f = own.best().unwrap().values().unwrap().goals[0];
    println!("{f} after {} points", own.points().len());
    assert!(3.862_78 - f < 0.01, "{f}");
}

const FORCE: f64 = 2000.0;
const LENGTH: f64 = 300.0;
const YOUNG: f64 = 70_000.0;

/// A cantilever of width `b` and height `h`: mass, stress, displacement and
/// first frequency by beam theory. Taller than six widths it does not
/// rebuild.
fn cantilever(p: &[f64]) -> Answer {
    let (b, h) = (p[0], p[1]);
    if h > 6.0 * b {
        return Answer::Refused("too slender".into());
    }
    let mass = 2.7e-9 * b * h * LENGTH;
    let stress = 6.0 * FORCE * LENGTH / (b * h * h);
    let sag = 4.0 * FORCE * LENGTH.powi(3) / (YOUNG * b * h.powi(3));
    let frequency =
        1.875f64.powi(2) / (2.0 * PI) * (YOUNG * h * h / (12.0 * 2.7e-9 * LENGTH.powi(4))).sqrt();
    Answer::of(&[mass], &[stress, sag, frequency])
}

/// By hand: the mass falls as the section gets slender, down to the edge of
/// what rebuilds, `h = 6 b`. There the stress asks for `b³ = 6 F L / (36 σ)`
/// and the displacement for `b⁴ = 4 F L³ / (216 E δ)`; the larger `b` counts.
#[test]
fn a_cantilever_sized_by_hand() {
    let (stress, sag) = (120.0, 1.5);
    let by_stress = (6.0 * FORCE * LENGTH / (36.0 * stress)).cbrt();
    let by_sag = (4.0 * FORCE * LENGTH.powi(3) / (216.0 * YOUNG * sag)).powf(0.25);
    let b = by_stress.max(by_sag);
    let want = 2.7e-9 * 6.0 * b * b * LENGTH;
    let study = Study {
        variables: vec![
            Variable::new("b", 5.0, 40.0),
            Variable::new("h", 20.0, 120.0),
        ],
        goals: vec![least("mass")],
        limits: vec![
            Limit::at_most("stress", stress),
            Limit::at_most("displacement", sag),
            Limit::at_least("frequency", 100.0),
        ],
    };
    let own = run(study, 40, cantilever);
    let best = own.best().unwrap();
    let mass = best.values().unwrap().goals[0];
    let failed = own.points().iter().filter(|p| p.values().is_none()).count();
    println!(
        "{mass} for {want} at {:?} by hand {b}; {} points, {failed} failed",
        best.at,
        own.points().len()
    );
    assert!(best.allowed && mass >= want * (1.0 - 1e-9));
    assert!(mass < 1.03 * want, "{mass} for {want}");
    assert!(failed > 0);
    // The width counts for the mass, and both do for the stress.
    let effects = own.effects(0);
    assert!(effects.iter().all(|e| *e > 0.2), "{effects:?}");
}

/// A height that cannot be built is tried once; those below it never.
#[test]
fn nothing_is_tried_behind_a_refusal() {
    let study = Study {
        variables: vec![Variable::new("t", -4.0, 20.0)],
        goals: vec![least("mass")],
        limits: vec![Limit::at_most("stress", 60.0)],
    };
    let settings = Settings {
        points: 12,
        start: Some(vec![10.0]),
        ..Settings::default()
    };
    let mut compute = |p: &[f64]| match p[0] {
        t if t <= 0.0 => Answer::Refused("no height".into()),
        t => Answer::of(&[t], &[3600.0 / (t * t)]),
    };
    let own = search(study, settings, &mut compute, &mut |_| {}, &|| false).unwrap();
    let tried: Vec<f64> = own.points().iter().map(|p| p.at[0]).collect();
    println!("{tried:?}");
    let refused: Vec<f64> = tried.iter().copied().filter(|t| *t <= 0.0).collect();
    assert!(refused.len() <= 2, "{refused:?}");
    assert!(refused.windows(2).all(|w| w[1] > w[0]), "{refused:?}");
    let best = own.best().unwrap().at[0];
    assert!((60f64.sqrt()..8.0).contains(&best), "{best}");
}

/// The section to carry a force: less mass the thinner, 7.75 by the limit.
fn thickness(first: f64) -> (Study, Settings, fn(f64) -> Answer) {
    let study = Study {
        variables: vec![Variable::new("t", 4.0, 20.0)],
        goals: vec![least("mass")],
        limits: vec![Limit::at_most("stress", 60.0)],
    };
    let settings = Settings {
        points: 14,
        start: Some(vec![first]),
        ..Settings::default()
    };
    let of: fn(f64) -> Answer = |t| Answer::of(&[t], &[3600.0 / (t * t)]);
    (study, settings, of)
}

/// A good design that ran out of time stands between the start and the
/// best: the best is found all the same.
#[test]
fn a_computation_that_ran_out_of_time_shuts_out_nothing() {
    let (study, settings, of) = thickness(12.0);
    let known = [
        (vec![12.0], of(12.0)),
        (vec![9.0], Answer::Unfinished("no time left".into())),
    ];
    let mut own = Search::going_on(study, settings, &known).unwrap();
    while let Some(at) = own.next(1).pop() {
        own.tell(&at, of(at[0]));
    }
    let best = own.best().unwrap().at[0];
    println!("{best} after {} points", own.points().len());
    assert!((60f64.sqrt()..8.0).contains(&best), "{best}");
}

#[test]
fn a_point_told_again_counts_with_its_values() {
    let (study, settings, of) = thickness(8.0);
    let mut own = Search::new(study, settings).unwrap();
    let at = own.next(1).pop().unwrap();
    own.tell(&at, Answer::Unfinished("no memory left".into()));
    assert!(own.best().is_none() && !own.points()[0].allowed);
    assert_eq!(own.tell_again(0, of(at[0])), Told::Taken);
    assert_eq!(own.best().unwrap().at, at);
    assert_eq!(own.points().len(), 1);
    // There is no such point, or no such answer.
    assert_eq!(own.tell_again(1, of(at[0])), Told::Unusable);
    let short = Answer::of(&[], &[]);
    assert_eq!(own.tell_again(0, short), Told::Unusable);
    assert!(own.best().is_some());
}

#[test]
fn steps_and_two_goals() {
    // Mass against displacement of the cantilever, 5 mm steps in the width.
    // On the front the height is at its most: only the width trades.
    let study = Study {
        variables: vec![
            Variable::new("b", 20.0, 60.0).stepped(5.0),
            Variable::new("h", 20.0, 120.0),
        ],
        goals: vec![least("mass"), least("displacement")],
        limits: vec![Limit::at_most("stress", 100.0)],
    };
    let own = run(study, 50, |p| match cantilever(p) {
        Answer::Values(v) => Answer::of(&[v.goals[0], v.limits[1]], &v.limits[..1]),
        failed => failed,
    });
    let front = own.front();
    for p in &front {
        assert!((p.at[0] / 5.0).fract().abs() < 1e-9 && p.allowed);
    }
    let costs: Vec<[f64; 2]> = front
        .iter()
        .map(|p| {
            let g = &p.values().unwrap().goals;
            [g[0] * 1e6, g[1]]
        })
        .collect();
    // The true front on a fine grid.
    let mut all = Vec::new();
    for b in (20..=60).step_by(5) {
        for h in 0..=1000 {
            if let Answer::Values(v) = cantilever(&[f64::from(b), 20.0 + 0.1 * f64::from(h)]) {
                if v.limits[0] <= 100.0 {
                    all.push([v.goals[0] * 1e6, v.limits[1]]);
                }
            }
        }
    }
    let corner = [6000.0, 3.0];
    let part = hypervolume(&costs, corner) / hypervolume(&all, corner);
    println!("{} points on the front, {part} of its area", front.len());
    assert!(front.len() >= 8 && part > 0.97, "{part}");
}

/// Several points at a time, computed side by side, do not fall together, and find the
/// end of a bent valley (Rosenbrock's) within 80 points as one at a time do.
#[test]
fn points_for_computations_side_by_side() {
    let study = Study {
        variables: vec![Variable::new("x", -2.0, 2.0), Variable::new("y", -2.0, 2.0)],
        goals: vec![least("f")],
        limits: vec![],
    };
    let mut own = Search::new(
        study,
        Settings {
            points: 80,
            ..Settings::default()
        },
    )
    .unwrap();
    loop {
        let points = own.next(4);
        if points.is_empty() {
            break;
        }
        for (n, p) in points.iter().enumerate() {
            for q in &points[..n] {
                assert!((p[0] - q[0]).hypot(p[1] - q[1]) > 1e-3);
            }
        }
        for p in points {
            let f = (1.0 - p[0]).powi(2) + 20.0 * (p[1] - p[0] * p[0]).powi(2);
            own.tell(&p, Answer::of(&[f], &[]));
        }
    }
    let best = own.best().unwrap();
    println!("{:?}", best);
    assert!(best.values().unwrap().goals[0] < 1e-4);
    assert!(own.points().len() <= 80);
    // The course through the best point is least there.
    let course = own.course(&best.at, 0, 0, 40);
    let low = course.iter().min_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
    assert!((low.0 - best.at[0]).abs() < 0.2);
}

#[test]
fn what_cannot_be_searched_is_said() {
    let study = |variables, goals| Study {
        variables,
        goals,
        limits: vec![],
    };
    let new = |s, points| {
        Search::new(
            s,
            Settings {
                points,
                ..Settings::default()
            },
        )
        .map(|_| ())
    };
    let x = || vec![Variable::new("x", 0.0, 1.0)];
    assert_eq!(
        new(study(vec![], vec![least("f")]), 20),
        Err(StudyError::NoVariable)
    );
    assert_eq!(new(study(x(), vec![]), 20), Err(StudyError::Goals(0)));
    let empty = vec![Variable::new("wall", 3.0, 3.0)];
    assert_eq!(
        new(study(empty, vec![least("f")]), 20),
        Err(StudyError::Range("wall".into()))
    );
    assert_eq!(
        new(study(x(), vec![least("f")]), 2),
        Err(StudyError::TooFewPoints { needed: 3 })
    );
    // A step so small that the range has no number of them.
    let fine = vec![Variable::new("wall", 0.0, 1.0).stepped(1e-310)];
    assert_eq!(
        new(study(fine, vec![least("f")]), 20),
        Err(StudyError::Range("wall".into()))
    );
    // Nothing ever works: it ends all the same, without a best.
    let own = run(study(x(), vec![least("f")]), 12, |_| {
        Answer::Failed("no".into())
    });
    assert!(own.best().is_none() && own.points().len() == 12);
}

/// A search kept and gone on with ends as near as one in a single run, and
/// computes none of its points again.
#[test]
fn a_search_goes_on_from_known_points() {
    let study = || Study {
        variables: vec![Variable::new("x", -2.0, 4.0), Variable::new("y", -3.0, 3.0)],
        goals: vec![least("f")],
        limits: vec![],
    };
    let f = |p: &[f64]| Answer::of(&[(p[0] - 1.0).powi(2) + 2.0 * (p[1] + 0.5).powi(2)], &[]);
    // Once within the first look, once after it.
    for before in [3, 12] {
        let known: Vec<(Vec<f64>, Answer)> = (run(study(), 24, f).points().iter().take(before))
            .map(|p| (p.at.clone(), p.answer.clone()))
            .collect();
        let settings = Settings {
            points: 24,
            ..Settings::default()
        };
        let mut own = Search::going_on(study(), settings, &known).unwrap();
        while let Some(at) = own.next(1).pop() {
            assert!(!known.iter().any(|(k, _)| *k == at), "{at:?} again");
            let answer = f(&at);
            own.tell(&at, answer);
        }
        assert_eq!(own.points()[..before].len(), before);
        assert!(own.points().len() <= 24);
        let best = own.best().unwrap().values().unwrap().goals[0];
        println!("{best} from {before} points");
        assert!(best < 0.01, "{best}");
    }
}

/// What a search on `x` from 0 to 1 is told of a parabola with its least at 0.3.
fn parabola(points: usize) -> (Study, Settings, fn(&[f64]) -> Answer) {
    let study = Study {
        variables: vec![Variable::new("x", 0.0, 1.0)],
        goals: vec![least("f")],
        limits: vec![],
    };
    let settings = Settings {
        points,
        ..Settings::default()
    };
    (study, settings, |p| {
        Answer::of(&[(p[0] - 0.3).powi(2)], &[])
    })
}

/// Computes what `own` asks for to its end: every point lies in the range.
fn finish(own: &mut Search, f: fn(&[f64]) -> Answer) {
    while let Some(at) = own.next(1).pop() {
        assert!(at.len() == 1 && (0.0..=1.0).contains(&at[0]), "{at:?}");
        assert_eq!(own.tell(&at, f(&at)), Told::Taken);
    }
}

#[test]
fn what_is_no_number_counts_as_failed_and_leads_nowhere() {
    let (study, settings, f) = parabola(24);
    let mut own = Search::new(study, settings).unwrap();
    let good = || Answer::of(&[-1.0], &[]);
    let places: [&[f64]; 6] = [
        &[f64::NAN],
        &[f64::INFINITY],
        &[f64::NEG_INFINITY],
        &[1e300],
        &[],
        &[0.5, 0.5],
    ];
    for at in places {
        assert_eq!(own.tell(at, good()), Told::Unusable, "{at:?}");
    }
    for v in [f64::NAN, f64::INFINITY, 1e200] {
        let answer = Answer::of(&[v], &[]);
        assert_eq!(own.tell(&[0.9], answer), Told::Unusable, "{v}");
    }
    assert!(own.best().is_none() && own.points().len() == 9);
    finish(&mut own, f);
    let best = own.best().unwrap();
    assert!((best.at[0] - 0.3).abs() < 0.05, "{best:?}");
}

/// The best known point lies outside: the search stays in the range.
#[test]
fn a_known_point_outside_the_range_leads_nobody_there() {
    let (study, settings, f) = parabola(24);
    let known = [5.0, 0.0, 0.2, 0.4, 0.6, 0.8, 1.0].map(|x| {
        let answer = if x > 1.0 {
            Answer::of(&[-100.0], &[])
        } else {
            f(&[x])
        };
        (vec![x], answer)
    });
    let mut own = Search::going_on(study, settings, &known).unwrap();
    finish(&mut own, f);
    assert!(own.points().len() > known.len());
}

/// Square tubes one can buy, as width and wall in mm.
const TUBES: [[f64; 2]; 8] = [
    [20.0, 1.5],
    [40.0, 2.0],
    [25.0, 1.5],
    [30.0, 3.0],
    [40.0, 1.5],
    [25.0, 2.0],
    [60.0, 2.0],
    [30.0, 1.5],
];

/// The area of a tube, and how much of its strength a bending moment uses.
fn tube([width, wall]: [f64; 2]) -> (f64, f64) {
    let inside = width - 2.0 * wall;
    let area = width * width - inside * inside;
    let modulus = (width.powi(4) - inside.powi(4)) / (6.0 * width);
    (area, 150_000.0 / modulus / 160.0)
}

/// The lightest tube that holds, from sizes in no order: only sizes of the
/// list are tried, each once at most, and the search ends with them.
#[test]
fn a_stock_size_is_chosen_and_nothing_between() {
    let study = Study {
        variables: vec![Variable::of_choices("tube", TUBES.len())],
        goals: vec![least("area")],
        limits: vec![Limit::at_most("use", 1.0)],
    };
    let mut seen = Vec::new();
    let own = run(study, 30, |p| {
        assert_eq!(p[0].fract(), 0.0);
        seen.push(p[0] as usize);
        let (area, used) = tube(TUBES[p[0] as usize]);
        Answer::of(&[area], &[used])
    });
    let all = (0..TUBES.len()).filter(|i| tube(TUBES[*i]).1 <= 1.0);
    let by_hand = all.min_by(|a, b| tube(TUBES[*a]).0.total_cmp(&tube(TUBES[*b]).0));
    assert_eq!(own.best().unwrap().at[0] as usize, by_hand.unwrap());
    seen.sort();
    let count = seen.len();
    seen.dedup();
    assert_eq!(seen.len(), count, "a size was computed twice");
}

/// A material beside a thickness: every material has a best thickness of its
/// own, and the numbers of the materials say nothing.
#[test]
fn a_choice_beside_a_range_finds_the_best_pair() {
    // Density and strength: the least mass of a bar is their ratio.
    const MATERIALS: [[f64; 2]; 4] = [[7.85, 235.0], [2.7, 160.0], [8.9, 70.0], [4.43, 880.0]];
    let study = Study {
        variables: vec![
            Variable::of_choices("material", MATERIALS.len()),
            Variable::new("thickness", 0.5, 30.0),
        ],
        goals: vec![least("mass")],
        limits: vec![Limit::at_most("use", 1.0)],
    };
    let own = run(study, 40, |p| {
        let [density, strength] = MATERIALS[p[0] as usize];
        Answer::of(&[density * p[1]], &[1000.0 / p[1] / strength])
    });
    let best = own.best().unwrap();
    let exact = 4.43 * 1000.0 / 880.0;
    let mass = best.values().unwrap().goals[0];
    assert_eq!(best.at[0], 3.0);
    assert!(mass < 1.05 * exact, "{mass} against {exact}");
}
