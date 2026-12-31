// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is foretold from earlier runs, on runs whose law is known.

use super::*;

const PART: &str = "a part";

/// A run of `n` elements that keeps to t = 2 + 1e-4 n + 1e-10 F with F = n^2.
fn run(n: usize) -> Past {
    let work = (n as f64).powi(2);
    Past {
        kind: "static".into(),
        part: PART.into(),
        elements: n,
        threads: 4,
        seconds: 2.0 + 1e-4 * n as f64 + 1e-10 * work,
        mesh_seconds: None,
        factors: 1,
        bytes: (8.0 * (n as f64).powf(4.0 / 3.0)) as usize,
        work,
    }
}

fn of(runs: impl IntoIterator<Item = Past>) -> History {
    let mut out = History::default();
    runs.into_iter().for_each(|r| out.add(r));
    out
}

fn ask(elements: usize) -> Ask<'static> {
    Ask {
        kind: "static",
        part: PART,
        elements,
        threads: 4,
        meshes: false,
        by_round: false,
    }
}

fn near(got: f64, want: f64, within: f64) {
    assert!((got / want - 1.0).abs() < within, "{got} for {want}");
}

static SIZES: [usize; 6] = [10_000, 20_000, 50_000, 100_000, 200_000, 400_000];

/// Runs that keep to a law tell the next one exactly.
#[test]
fn a_law_is_found_again() {
    let told = of(SIZES.map(run)).tell(&ask(800_000)).unwrap();
    let want = run(800_000);
    for s in told.seconds {
        near(s, want.seconds, 1e-3);
    }
    near(told.bytes.unwrap(), want.bytes as f64, 1e-3);
    assert_eq!(told.runs, 6);
}

/// Of a kind, or with threads, nothing is known of, nothing is told.
#[test]
fn nothing_is_made_up() {
    let past = of(SIZES.map(run));
    assert_eq!(History::default().tell(&ask(1000)), None);
    let other = Ask {
        kind: "frequency",
        ..ask(1000)
    };
    assert_eq!(past.tell(&other), None);
    let fewer = Ask {
        threads: 1,
        ..ask(1000)
    };
    assert_eq!(past.tell(&fewer), None);
}

/// One run: the span holds both what the elements and what the
/// multiplications would make of it.
#[test]
fn one_run_tells_a_wide_span() {
    let past = of([run(100_000)]);
    let own = run(100_000).seconds;
    let [least, middle, most] = past.tell(&ask(100_000)).unwrap().seconds;
    near(least, own / 2.0, 1e-9);
    near(middle, own, 1e-9);
    near(most, 2.0 * own, 1e-9);
    let [least, middle, most] = past.tell(&ask(200_000)).unwrap().seconds;
    near(least, own, 1e-9);
    near(middle, own * 8f64.sqrt(), 1e-9);
    near(most, 8.0 * own, 1e-9);
    let known = run(200_000).seconds;
    assert!(least < known && known < most);
}

/// Three to four runs: half to double about the law. From five on the span is
/// what the runs are off by themselves.
#[test]
fn the_span_follows_the_runs() {
    let few = of(SIZES[..4].iter().map(|n| run(*n)));
    let [least, middle, most] = few.tell(&ask(200_000)).unwrap().seconds;
    near(middle, run(200_000).seconds, 1e-3);
    near(most / least, 4.0, 1e-9);
    let uneven = SIZES.iter().chain(&SIZES).enumerate().map(|(i, n)| Past {
        seconds: run(*n).seconds * if (i + i / 6) % 2 == 0 { 1.25 } else { 0.8 },
        ..run(*n)
    });
    let [least, middle, most] = of(uneven).tell(&ask(200_000)).unwrap().seconds;
    let known = run(200_000).seconds;
    assert!(least < known && known < most && least < middle && middle < most);
    assert!(most / least < 4.0, "{least} {most}");
}

/// Two meshes of the same part say how its equations grow; a sheet grows
/// slower than a block.
#[test]
fn two_meshes_of_the_part_tell_the_growth() {
    let sheet = |n: usize| Past {
        bytes: 1000 * n,
        work: (n as f64).powf(1.5),
        ..run(n)
    };
    let told = of([sheet(10_000), sheet(40_000)]).tell(&ask(160_000));
    near(told.unwrap().bytes.unwrap(), 160e6, 1e-9);
    let other = Ask {
        part: "another",
        ..ask(160_000)
    };
    let told = of([sheet(10_000), sheet(40_000)]).tell(&other);
    near(
        told.unwrap().bytes.unwrap(),
        40e6 * 4f64.powf(4.0 / 3.0),
        1e-6,
    );
}

/// A study in rounds is told by the round; a mesh to be made is added to the
/// time of a whole one.
#[test]
fn rounds_and_meshes() {
    let slow = Past {
        seconds: 300.0,
        factors: 30,
        ..run(50_000)
    };
    let round = Ask {
        by_round: true,
        meshes: true,
        ..ask(50_000)
    };
    near(of([slow]).tell(&round).unwrap().seconds[1], 10.0, 1e-9);
    let meshed = Past {
        mesh_seconds: Some(5.0),
        ..run(50_000)
    };
    let with = Ask {
        meshes: true,
        ..ask(100_000)
    };
    let past = of([meshed]);
    let alone = past.tell(&ask(100_000)).unwrap().seconds[1];
    near(past.tell(&with).unwrap().seconds[1], alone + 10.0, 1e-9);
}

/// A part that took several tries takes them again; before that a wide span is
/// told from other parts, and nothing where no mesh was made.
#[test]
fn a_mesh_is_told_from_those_made_here() {
    let mut past = History::default();
    assert_eq!(past.tell_mesh(PART, 10_000, 4), None);
    past.add_mesh("another", 20_000, 4, 10.0);
    let told = past.tell_mesh(PART, 10_000, 4).unwrap();
    assert!(!told.own && told.runs == 1);
    for (got, want) in told.seconds.into_iter().zip([1.0, 5.0, 50.0]) {
        near(got, want, 1e-9);
    }
    // It is no study of any kind.
    assert_eq!(past.tell(&ask(10_000)), None);
    past.add_mesh(PART, 9_000, 4, 162.0);
    let told = past.tell_mesh(PART, 10_000, 4).unwrap();
    assert!(told.own && told.runs == 1);
    near(told.seconds[1], 180.0, 1e-9);
    near(told.seconds[0], 90.0, 1e-9);
    near(told.seconds[2], 360.0, 1e-9);
    // With other threads it is still the best that is known.
    near(
        past.tell_mesh(PART, 10_000, 2).unwrap().seconds[1],
        180.0,
        1e-9,
    );
}

/// What was solved by iteration has no factor to tell the memory of.
#[test]
fn iteration_has_no_memory_to_tell() {
    let by_steps = Past {
        factors: 0,
        bytes: 0,
        work: 0.0,
        ..run(100_000)
    };
    let own = by_steps.seconds;
    let told = of([by_steps]).tell(&ask(200_000)).unwrap();
    assert_eq!(told.bytes, None);
    near(told.seconds[1], 2.0 * own, 1e-9);
}

#[test]
fn the_list_is_kept_and_wiped() {
    let mut past = of(SIZES.map(run));
    let text = past.take_change().unwrap();
    assert_eq!(past.take_change(), None);
    let again = History::from_json(&text);
    assert_eq!(again.tell(&ask(1000)), past.tell(&ask(1000)));
    assert!(History::from_json("no list").is_empty());
    past.wipe();
    assert_eq!(past.take_change().as_deref(), Some("[]"));
    past.wipe();
    assert_eq!(past.take_change(), None);
    for _ in 0..KEPT + 3 {
        past.add(run(1000));
    }
    assert_eq!(past.runs.len(), KEPT);
    // A run without a time is no run.
    past.add(Past {
        seconds: 0.0,
        ..run(7)
    });
    assert_eq!(past.runs.len(), KEPT);
}

#[test]
fn times_are_told_in_round_numbers() {
    let told = [0.2, 7.4, 33.0, 59.0, 100.0, 595.0, 3500.0, 9000.0, 90_000.0].map(about);
    let want = [
        "1 s", "7 s", "35 s", "1 min", "2 min", "10 min", "1 h", "2.5 h", "25 h",
    ];
    assert_eq!(told, want);
}
