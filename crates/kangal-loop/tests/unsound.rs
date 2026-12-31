// SPDX-License-Identifier: AGPL-3.0-or-later
//! What must not lead a run astray: rounds without end, values that are no
//! numbers, answers that are `false`, and what a file from elsewhere says.

mod common;

use common::Drawn;
use kangal_artisan::{CancelToken, GraphError, PortRef, Value};
use kangal_loop::*;

/// Gives the same answer for every design.
struct Fixed {
    now: f64,
    answer: Vec<Value>,
    computed: usize,
}

impl Fixed {
    fn new(answer: Vec<Value>) -> Fixed {
        Fixed {
            now: 5.0,
            answer,
            computed: 0,
        }
    }
}

impl World for Fixed {
    fn now(&self, _of: &str) -> Result<f64, String> {
        Ok(self.now)
    }

    fn stamp(&self, _varied: &[String]) -> u64 {
        1
    }

    fn compute(
        &mut self,
        _design: &[Setting],
        asks: &[Ask],
        _cancel: &CancelToken,
    ) -> Result<Answers, String> {
        self.computed += 1;
        let answer = |a: &Ask| (a.clone(), Ok(self.answer.clone()));
        Ok(asks.iter().map(answer).collect())
    }
}

fn run(d: &Drawn, world: &mut Fixed, history: &mut History) -> Result<End, GraphError> {
    let cancel = CancelToken::new();
    let (g, b) = (&d.graph, &d.blocks);
    Runner::new().run(g, b, world, history, How::All, &mut |_| {}, &cancel)
}

/// Goes through the numbers of the rounds, `most` of them.
fn counted(most: i64) -> Drawn {
    let mut d = Drawn::new("thickness");
    let round = d.node(ROUND);
    d.wire((round, "round"), (d.variable, "value"));
    let repeat = d.node(REPEAT);
    d.set(repeat, "most", Value::Integer(most));
    d
}

/// The thickness of the next round is the stress of this one.
fn fed_back() -> Drawn {
    let mut d = Drawn::new("thickness");
    d.feed_back((d.stress, "value"), 6.0);
    d
}

#[test]
fn an_answer_may_be_false() {
    let of = |all: &[bool]| all.iter().map(|b| Value::Bool(*b)).collect::<Vec<_>>();
    for answer in [of(&[false]), of(&[true, false, true]), of(&[false, false])] {
        let d = Drawn::new("thickness");
        let mut history = History::default();
        let end = run(&d, &mut Fixed::new(answer.clone()), &mut history);
        assert_eq!(end, Ok(End::Once));
        let round = &history.rounds[0];
        assert!(round.troubles.is_empty(), "{:?}", round.troubles);
        let port = PortRef::new(d.stress, "value");
        assert_eq!(round.value(&port), Some(answer.as_slice()));
    }
}

#[test]
fn an_answer_that_is_no_number_ends_the_rounds_and_can_be_saved() {
    for v in [f64::NAN, f64::INFINITY] {
        let d = fed_back();
        let mut history = History::default();
        let answer = vec![Value::Number(1.0), Value::Number(v)];
        let end = run(&d, &mut Fixed::new(answer), &mut history).unwrap();
        let End::Failed(trouble) = end else {
            panic!("{end:?}");
        };
        assert_eq!(trouble.node, Some(d.stress));
        assert!(trouble.why.contains("no finite number"), "{}", trouble.why);
        assert_eq!(history.rounds.len(), 1);
        // A file has no such numbers: written, the history could not be read.
        let text = serde_json::to_string(&history).unwrap();
        assert_eq!(serde_json::from_str::<History>(&text).unwrap(), history);
    }
}

#[test]
fn a_dimension_that_is_no_number_is_refused() {
    let mut d = Drawn::new("thickness");
    // Held to its range it would seem to be the smallest value allowed.
    d.set(d.variable, "low", Value::Number(3.0));
    d.set(d.variable, "high", Value::Number(9.0));
    let mut world = Fixed::new(vec![Value::Number(1.0)]);
    world.now = f64::NAN;
    let mut history = History::default();
    let why = run(&d, &mut world, &mut history).unwrap_err().0;
    assert!(why.contains("no finite number"), "{why}");
    assert_eq!((world.computed, history.rounds.len()), (0, 0));
    // So is one given by hand, and a step.
    world.now = 5.0;
    for (step, value) in [(0.0, f64::INFINITY), (f64::NAN, 4.0)] {
        d.set(d.variable, "step", Value::Number(step));
        d.give(d.variable, "value", value);
        run(&d, &mut world, &mut history).unwrap();
        let round = history.rounds.last().unwrap();
        assert_eq!(round.troubles[0].node, Some(d.variable));
        assert!(round.design.is_empty(), "{:?}", round.design);
    }
    let from = PortRef::new(d.stress, "value");
    let mut d = Drawn::new("thickness");
    let to = PortRef::new(d.variable, "value");
    let start = vec![Value::Number(f64::NAN)];
    assert!(d.graph.connect_back(&d.blocks, from, to, start).is_err());
}

#[test]
fn more_rounds_than_can_be_run_are_refused() {
    let mut world = Fixed::new(vec![Value::Number(1.0)]);
    let mut history = History::default();
    let why = run(&counted(i64::MAX), &mut world, &mut history);
    let why = why.unwrap_err().0;
    assert!(why.contains("Repeat") && why.contains("10000"), "{why}");

    let mut d = Drawn::new("thickness");
    d.set(d.variable, "low", Value::Number(3.0));
    d.set(d.variable, "high", Value::Number(9.0));
    let search = d.node(SEARCH);
    d.wire((d.stress, "value"), (search, "least"));
    d.set(search, "most", Value::Integer(1_000_000));
    let why = run(&d, &mut world, &mut history).unwrap_err().0;
    assert!(why.contains("Goal Search") && why.contains("1000"), "{why}");
    assert_eq!((world.computed, history), (0, History::default()));
}

#[test]
fn what_a_file_says_was_computed_does_not_count() {
    let mut d = Drawn::new("thickness");
    let given = [
        (d.stress, "=failed", Value::Text("made up".into())),
        (d.stress, "=count", Value::Integer(9)),
        (d.stress, "=found1", Value::Number(666.0)),
        (d.variable, "=now", Value::Number(99.0)),
    ];
    let clean = d.graph.clone();
    for (node, name, v) in given {
        let node = d.graph.blocks.graph.node_mut(node).unwrap();
        node.options.insert(name.into(), v);
    }
    let mut world = Fixed::new(vec![Value::Number(7.0)]);
    let mut history = History::default();
    assert_eq!(run(&d, &mut world, &mut history), Ok(End::Once));
    let round = &history.rounds[0];
    assert!(round.troubles.is_empty(), "{:?}", round.troubles);
    assert_eq!(round.design, [(d.variable, 5.0)]);
    let port = PortRef::new(d.stress, "value");
    assert_eq!(round.value(&port), Some(&[Value::Number(7.0)][..]));
    d.graph.drop_handed();
    assert_eq!(d.graph, clean);
}

#[test]
fn a_history_that_names_rounds_it_has_not_is_begun_anew() {
    let d = counted(3);
    let mut world = Fixed::new(vec![Value::Number(1.0)]);
    let mut history = History::default();
    assert_eq!(run(&d, &mut world, &mut history), Ok(End::Most));
    assert!(history.is_sound());
    // It begins after its last round: counted from there the rounds would
    // never come to an end.
    history.first = 99;
    assert!(!history.is_sound());
    assert_eq!(run(&d, &mut world, &mut history), Ok(End::Most));
    assert_eq!((history.first, history.rounds.len()), (0, 3));
    history.best = Some(Best {
        rounds: vec![3],
        allowed: true,
        finer: None,
    });
    assert!(!history.is_sound());
    history.best = None;
    history.end = Some(End::Circles { with: 3 });
    assert!(!history.is_sound());
}

/// Every design fails, and says whether every other one would.
struct Unfinished {
    always: bool,
    computed: usize,
}

const LACKS: &str = "Heat: nothing heats it";

impl World for Unfinished {
    fn now(&self, _of: &str) -> Result<f64, String> {
        Ok(5.0)
    }

    fn stamp(&self, _varied: &[String]) -> u64 {
        1
    }

    fn compute(
        &mut self,
        _design: &[Setting],
        asks: &[Ask],
        _cancel: &CancelToken,
    ) -> Result<Answers, String> {
        self.computed += 1;
        let answer = |a: &Ask| (a.clone(), Err(LACKS.to_owned()));
        Ok(asks.iter().map(answer).collect())
    }

    fn never(&self) -> Option<String> {
        self.always.then(|| LACKS.to_owned())
    }
}

#[test]
fn what_no_design_has_ends_a_search_at_once() {
    let mut d = Drawn::new("thickness");
    d.set(d.variable, "low", Value::Number(3.0));
    d.set(d.variable, "high", Value::Number(9.0));
    let search = d.node(SEARCH);
    d.set(search, "most", Value::Integer(6));
    d.wire((d.stress, "value"), (search, "least"));
    let mut history = History::default();
    let mut world = Unfinished {
        always: true,
        computed: 0,
    };
    for _ in 0..2 {
        world.computed = 0;
        let end = d.run(&mut world, &mut history, How::All);
        let End::Failed(trouble) = end else {
            panic!("{end:?}");
        };
        assert_eq!(
            (trouble.node, trouble.why.as_str()),
            (Some(d.stress), LACKS)
        );
        // Run again, it begins again: it may be mended by now.
        assert_eq!((world.computed, history.rounds.len()), (1, 1));
    }
    // A failure of this design alone lets the search try others.
    world.always = false;
    d.run(&mut world, &mut history, How::All);
    assert!(history.rounds.len() > 1, "{}", history.rounds.len());
}
