// SPDX-License-Identifier: AGPL-3.0-or-later
//! A search that asks how the results change with the dimensions
//! (docs/design/design-loop.md, "Slopes"): what the world says of its answers
//! reaches the goals through the blocks between, and spares designs.

mod common;

use common::Drawn;
use kangal_artisan::{CancelToken, NodeId, PortRef, Value};
use kangal_loop::*;

/// A cantilever 200 mm long with a force of 500 N at its end.
#[derive(Default)]
struct Cantilever {
    solved: usize,
    followed: usize,
    /// What the changes are multiplied by.
    off: f64,
}

fn numbers(design: &[Setting]) -> [(&'static str, f64); 3] {
    let of = |name: &str| design.iter().find(|s| s.of == name).unwrap().value;
    let (width, height) = (of("width"), of("height"));
    [
        ("mass", 7.85e-6 * width * height * 200.0),
        ("stress", 6.0 * 500.0 * 200.0 / (width * height * height)),
        (
            "bend",
            4.0 * 500.0 * 200f64.powi(3) / (2.1e5 * width * height.powi(3)),
        ),
    ]
}

impl World for Cantilever {
    fn now(&self, of: &str) -> Result<f64, String> {
        Ok(if of == "width" { 26.0 } else { 38.0 })
    }

    fn stamp(&self, _varied: &[String]) -> u64 {
        1
    }

    fn compute(
        &mut self,
        design: &[Setting],
        asks: &[Ask],
        _cancel: &CancelToken,
    ) -> Result<Answers, String> {
        self.solved += 1;
        let all = numbers(design);
        let answer = |ask: &Ask| {
            let name = ask.options["number"].to_string();
            let own = all.iter().find(|(n, _)| *n == name);
            let value = own.map(|(_, v)| vec![Value::Number(*v)]);
            value.ok_or_else(|| format!("there is no {name}"))
        };
        Ok(asks.iter().map(|a| (a.clone(), answer(a))).collect())
    }

    fn slopes(
        &mut self,
        design: &[Setting],
        asks: &[Ask],
        by: &[String],
        _cancel: &CancelToken,
    ) -> Slopes {
        self.followed += 1;
        let of = |ask: &Ask, dimension: &String| {
            let name = ask.options["number"].to_string();
            let at = |h: f64| {
                let mut own = design.to_vec();
                let s = own.iter_mut().find(|s| s.of == *dimension).unwrap();
                s.value += h;
                let all = numbers(&own);
                all.iter().find(|(n, _)| *n == name).unwrap().1
            };
            self.off * (at(1e-4) - at(-1e-4)) / 2e-4
        };
        let all = asks
            .iter()
            .filter(|a| a.options["number"].to_string() != "bend");
        let one = |a: &Ask| (a.clone(), Ok(by.iter().map(|d| of(a, d)).collect()));
        all.map(one).collect()
    }
}

struct Searched {
    drawn: Drawn,
    height: NodeId,
    mass: NodeId,
    stress: NodeId,
    bend: NodeId,
    search: NodeId,
}

/// Least mass with the stress and, when it is asked for, the bending limited.
fn searched(slopes: bool, with_bend: bool) -> Searched {
    let mut drawn = Drawn::new("width");
    let height = drawn.varied("height");
    for (id, high) in [(drawn.variable, 40.0), (height, 60.0)] {
        drawn.set(id, "low", Value::Number(5.0));
        drawn.set(id, "high", Value::Number(high));
    }
    let mass = drawn.result("mass");
    let stress = drawn.at_most(drawn.stress, 120.0);
    let bend = drawn.result("bend");
    let bend = drawn.at_most(bend, 0.5);
    let search = drawn.node(SEARCH);
    drawn.wire((mass, "value"), (search, "least"));
    drawn.wire((stress, "use"), (search, "limits"));
    if with_bend {
        drawn.wire((bend, "use"), (search, "limits"));
    }
    drawn.set(search, "slopes", Value::Bool(slopes));
    Searched {
        drawn,
        height,
        mass,
        stress,
        bend,
        search,
    }
}

fn run(out: &Searched, off: f64) -> (Cantilever, History) {
    let mut world = Cantilever {
        off,
        ..Cantilever::default()
    };
    let mut history = History::default();
    out.drawn.run(&mut world, &mut history, How::All);
    (world, history)
}

fn slope(round: &Round, of: (NodeId, &str), by: NodeId) -> f64 {
    let port = PortRef::new(of.0, of.1);
    let own = round.slopes.of.iter().find(|(p, _)| *p == port).unwrap();
    own.1.iter().find(|(v, _)| *v == by).unwrap().1
}

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-5 * b.abs(), "{a} is not {b}");
}

#[test]
fn the_changes_reach_goals_and_limits_through_the_blocks() {
    let out = searched(true, true);
    let (world, history) = run(&out, 1.0);
    assert_eq!(world.solved, world.followed);
    let round = &history.rounds[0];
    let [width, height] = [out.drawn.variable, out.height].map(|id| {
        let own = round.design.iter().find(|d| d.0 == id);
        own.unwrap().1
    });
    let mass = round.number(&PortRef::new(out.mass, "value")).unwrap();
    let used = round.number(&PortRef::new(out.stress, "use")).unwrap();
    let by_width = |of| slope(round, of, out.drawn.variable);
    let by_height = |of| slope(round, of, out.height);
    near(by_width((out.mass, "value")), mass / width);
    near(by_height((out.mass, "value")), mass / height);
    // Of the part of the limit that is used, not of the stress.
    near(by_width((out.stress, "use")), -used / width);
    near(by_height((out.stress, "use")), -2.0 * used / height);

    // Nothing is known of the bending: it is said, and the search goes on.
    assert_eq!(round.slopes.of.len(), 2);
    assert_eq!(round.slopes.missing.len(), 1);
    let bend = PortRef::new(out.bend, "use");
    let told = |port: &PortRef| history.told.iter().find(|t| t.of == *port).unwrap();
    assert_eq!((told(&bend).count, told(&bend).used), (0, false));
    assert!(told(&PortRef::new(out.stress, "use")).used);
    assert!(history.best.as_ref().unwrap().allowed);

    // Kept with the graph, and read again.
    let text = serde_json::to_string(&history).unwrap();
    assert_eq!(serde_json::from_str::<History>(&text).unwrap(), history);
}

#[test]
fn a_search_with_slopes_computes_fewer_designs() {
    // The least height for the stress at the least width.
    let least = 7.85e-6 * 5.0 * 1000f64.sqrt() * 200.0;
    let count = |history: &History, mass: NodeId| {
        let best = history.best.as_ref().unwrap();
        let round = &history.series()[best.rounds[0]];
        let mass = round.number(&PortRef::new(mass, "value")).unwrap();
        assert!(best.allowed && mass < 1.01 * least, "{mass} for {least}");
        history.rounds.len()
    };
    let without = searched(false, false);
    let (world, history) = run(&without, 1.0);
    assert_eq!(world.followed, 0);
    let many = count(&history, without.mass);
    let with = searched(true, false);
    let few = count(&run(&with, 1.0).1, with.mass);
    // Slopes that point the wrong way are found out.
    let wrong = run(&with, -1.0).1;
    count(&wrong, with.mass);
    assert!(wrong.told.iter().all(|t| !t.used), "{:?}", wrong.told);
    println!("{many} designs without slopes, {few} with them");
    assert!(few < many, "{few} for {many}");
}

/// Two dimensions follow one variable: the changes of both add up.
#[test]
fn a_dimension_that_follows_another_counts() {
    let mut out = searched(true, false);
    let d = &mut out.drawn;
    d.set(out.height, "low", Value::Text(String::new()));
    d.set(out.height, "high", Value::Text(String::new()));
    let twice = d.maths("math.multiply@1", (d.variable, "value"), 2.0);
    d.wire((twice, "result"), (out.height, "value"));
    let (_, history) = run(&out, 1.0);
    let round = &history.rounds[0];
    let width = round.design.iter().find(|d| d.0 == out.drawn.variable);
    let width = width.unwrap().1;
    let mass = round.number(&PortRef::new(out.mass, "value")).unwrap();
    near(
        slope(round, (out.mass, "value"), out.drawn.variable),
        2.0 * mass / width,
    );
}

/// Step by step from the design as it is: far fewer still, however wide the
/// ranges are.
#[test]
fn a_search_by_steps_needs_a_handful_of_designs() {
    let least = 7.85e-6 * 5.0 * 1000f64.sqrt() * 200.0;
    let mut out = searched(false, false);
    out.drawn.set(out.search, "steps", Value::Bool(true));
    assert_eq!(least_designs(&out.drawn.graph, &out.drawn.blocks), Some(2));
    let (world, history) = run(&out, 1.0);
    // The first design is the one there is.
    let first: Vec<f64> = history.rounds[0].design.iter().map(|d| d.1).collect();
    assert_eq!(first, [26.0, 38.0]);
    let best = history.best.as_ref().unwrap();
    let round = &history.series()[best.rounds[0]];
    let mass = round.number(&PortRef::new(out.mass, "value")).unwrap();
    println!("{} designs, {mass} for {least}", world.solved);
    assert!(best.allowed && mass < 1.02 * least);
    assert!(world.solved <= 16, "{}", world.solved);
}
