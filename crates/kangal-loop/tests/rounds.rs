// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rounds of a cantilever whose thickness is looked for
//! (docs/design/design-loop.md, "Checks"). The world computes it by the
//! formula of a beam: stress = 6 F L / (b t^2), mass = rho b t L.

mod common;

use common::Drawn;
use kangal_artisan::{CancelToken, NodeId, PortRef, Value};
use kangal_loop::*;

const FORCE: f64 = 500.0;
const LENGTH: f64 = 120.0;
const WIDTH: f64 = 20.0;
const DENSITY: f64 = 7.85e-6;
const LIMIT: f64 = 150.0;

/// The thickness at which the stress is the limit.
fn by_hand() -> f64 {
    (6.0 * FORCE * LENGTH / (WIDTH * LIMIT)).sqrt()
}

struct Beam {
    model: f64,
    /// Thinner ones cannot be made.
    least: f64,
    /// Changes with the documents.
    version: u64,
    computed: Vec<f64>,
    /// Cancels when so many are computed.
    stop_at: usize,
}

impl Default for Beam {
    fn default() -> Beam {
        Beam {
            model: 20.0,
            least: 1.0,
            version: 1,
            computed: Vec::new(),
            stop_at: usize::MAX,
        }
    }
}

impl World for Beam {
    fn now(&self, of: &str) -> Result<f64, String> {
        match of {
            "thickness" => Ok(self.model),
            _ => Err(format!("there is no {of}")),
        }
    }

    fn stamp(&self, _varied: &[String]) -> u64 {
        self.version
    }

    fn compute(
        &mut self,
        design: &[Setting],
        asks: &[Ask],
        cancel: &CancelToken,
    ) -> Result<Answers, String> {
        let own = design.iter().find(|s| s.of == "thickness");
        let t = own.map_or(self.model, |s| s.value);
        self.computed.push(t);
        if self.computed.len() >= self.stop_at {
            cancel.cancel();
        }
        if t < self.least {
            return Err(format!("Pad.1: {t} is too thin"));
        }
        let answer = |ask: &Ask| match ask.options.get("number") {
            Some(Value::Text(n)) if n == "stress" => {
                Ok(vec![Value::Number(6.0 * FORCE * LENGTH / (WIDTH * t * t))])
            }
            Some(Value::Text(n)) if n == "mass" => {
                Ok(vec![Value::Number(DENSITY * WIDTH * t * LENGTH)])
            }
            other => Err(format!("{other:?} is no result")),
        };
        Ok(asks.iter().map(|a| (a.clone(), answer(a))).collect())
    }
}

fn beam() -> Drawn {
    Drawn::new("thickness")
}

/// The stress must be at most the limit, else the rounds go on.
fn require_stress(d: &mut Drawn, most: i64) -> [NodeId; 2] {
    let kept = d.at_most(d.stress, LIMIT);
    let repeat = d.node(REPEAT);
    d.wire((kept, "kept"), (repeat, "until"));
    d.set(repeat, "most", Value::Integer(most));
    [kept, repeat]
}

/// The rule of a user who knows beams: t' = t sqrt(stress / limit).
fn sized() -> Drawn {
    let mut d = beam();
    let part = d.maths("math.divide@1", (d.stress, "value"), LIMIT);
    let root = d.node("math.sqrt@1");
    d.wire((part, "result"), (root, "value"));
    let next = d.node("math.multiply@1");
    d.wire((d.variable, "value"), (next, "a"));
    d.wire((root, "result"), (next, "b"));
    d.feed_back((next, "result"), 6.0);
    d
}

fn thicknesses(h: &History) -> Vec<f64> {
    h.series().iter().map(|r| r.design[0].1).collect()
}

#[test]
fn a_feedback_wire_settles_on_the_thickness_of_the_formula() {
    let d = sized();
    let (mut world, mut history) = (Beam::default(), History::default());
    let end = d.run(&mut world, &mut history, How::All);
    assert_eq!(end, End::Settled { holds: None });
    let found = *thicknesses(&history).last().unwrap();
    assert!((found - by_hand()).abs() < 1e-3 * by_hand(), "{found}");
    let port = PortRef::new(d.stress, "value");
    let stress = history.rounds.last().unwrap().number(&port).unwrap();
    assert!((stress - LIMIT).abs() < 1e-2 * LIMIT);
    assert!(history.rounds.len() <= 3);
    assert_eq!(world.model, 20.0);

    // Nothing changed: nothing is computed again.
    let before = world.computed.len();
    assert_eq!(d.run(&mut world, &mut history, How::All), end);
    assert_eq!(world.computed.len(), before);
}

#[test]
fn an_ordinary_wire_through_the_design_is_offered_as_a_feedback_wire() {
    let mut d = beam();
    let from = PortRef::new(d.stress, "value");
    let to = PortRef::new(d.variable, "value");
    let refused = d.graph.connect(&d.blocks, from.clone(), to.clone());
    let circle = Circle::Design {
        variable: d.variable,
        result: d.stress,
    };
    assert_eq!(refused, Err(ConnectError::Circle(circle)));
    assert!(refused.unwrap_err().to_string().contains("feedback wire"));
    // One of wires alone, also of a block with itself.
    let sum = d.node("math.add@1");
    let back = d.graph.connect(
        &d.blocks,
        PortRef::new(sum, "result"),
        PortRef::new(sum, "a"),
    );
    assert_eq!(back, Err(ConnectError::Circle(Circle::Wires)));

    let start = vec![Value::Number(5.0)];
    let mut back = |start| {
        d.graph
            .connect_back(&d.blocks, from.clone(), to.clone(), start)
    };
    assert!(back(Vec::new()).is_err(), "no value for the first round");
    back(start.clone()).unwrap();
    assert!(back(start).is_err(), "one feedback wire for an input");
    let again = d
        .graph
        .connect(&d.blocks, PortRef::new(sum, "result"), to.clone());
    assert!(matches!(again, Err(ConnectError::Refused(_))));
    d.graph.remove_node(d.stress).unwrap();
    assert!(d.graph.feedback.is_empty());
}

#[test]
fn a_rule_that_swings_between_two_designs_is_told() {
    // t' = t stress / limit is c / t: 6, c / 6, 6 and so on.
    let mut d = beam();
    let part = d.maths("math.divide@1", (d.stress, "value"), LIMIT);
    let next = d.node("math.multiply@1");
    d.wire((d.variable, "value"), (next, "a"));
    d.wire((part, "result"), (next, "b"));
    d.feed_back((next, "result"), 6.0);
    let (mut world, mut history) = (Beam::default(), History::default());
    let end = d.run(&mut world, &mut history, How::All);
    assert_eq!(end, End::Circles { with: 0 });
    assert_eq!(history.rounds.len(), 2);
}

/// Half a millimetre more in every round.
fn growing(most: i64) -> (Drawn, [NodeId; 2]) {
    let mut d = beam();
    let next = d.maths("math.add@1", (d.variable, "value"), 0.5);
    d.feed_back((next, "result"), 6.0);
    let requirement = require_stress(&mut d, most);
    (d, requirement)
}

#[test]
fn rounds_end_when_the_requirement_holds() {
    let (d, [kept, _]) = growing(50);
    let (mut world, mut history) = (Beam::default(), History::default());
    assert_eq!(d.run(&mut world, &mut history, How::All), End::Holds);
    let all = thicknesses(&history);
    let last = all[all.len() - 1];
    assert!(last >= by_hand() && last - 0.5 < by_hand(), "{all:?}");
    let last = history.rounds.last().unwrap();
    let used = last.number(&PortRef::new(kept, "use")).unwrap();
    assert!(used <= 1.0 && used > 0.8, "{used}");
    let earlier = &history.rounds[0];
    assert_eq!(earlier.holds, Some(false));
    assert!(earlier.number(&PortRef::new(kept, "reserve")).unwrap() < 0.0);
}

/// Just missed is never told as held: the reserve is below 0, and only the
/// tolerance keeps it.
#[test]
fn a_limit_missed_within_its_tolerance_is_told_from_one_that_is_kept() {
    let last = |tolerance: f64| {
        let (mut d, [kept, _]) = growing(50);
        d.set(kept, "tolerance", Value::Number(tolerance));
        let (mut world, mut history) = (Beam::default(), History::default());
        assert_eq!(d.run(&mut world, &mut history, How::All), End::Holds);
        let last = history.rounds.last().unwrap();
        assert_eq!(last.holds, Some(true));
        let reserve = last.number(&PortRef::new(kept, "reserve")).unwrap();
        let node = d.graph.graph().node(kept).unwrap();
        // A round that breaks it, without a tolerance, is neither.
        let mut broken = history.rounds.iter().filter(|r| r.holds == Some(false));
        assert!(broken.all(|r| !is_only_within(node, r)));
        (reserve, is_only_within(node, last))
    };
    let (reserve, within) = last(0.0);
    assert!(reserve >= 0.0 && !within, "{reserve}");
    // So much is allowed that the first one, too thin, will do.
    let (reserve, within) = last(1000.0);
    assert!(reserve < 0.0 && within, "{reserve}");
}

#[test]
fn the_most_rounds_end_it_and_more_go_on_from_there() {
    let (mut d, [_, repeat]) = growing(4);
    let (mut world, mut history) = (Beam::default(), History::default());
    assert_eq!(d.run(&mut world, &mut history, How::All), End::Most);
    assert_eq!(thicknesses(&history), [6.0, 6.5, 7.0, 7.5]);
    d.set(repeat, "most", Value::Integer(50));
    assert_eq!(d.run(&mut world, &mut history, How::All), End::Holds);
    let all = thicknesses(&history);
    assert_eq!(all[4], 8.0);
    assert_eq!(world.computed, all, "each design once");
}

#[test]
fn a_stop_keeps_the_finished_rounds_and_the_run_goes_on_after_it() {
    let (d, _) = growing(50);
    let mut world = Beam {
        stop_at: 3,
        ..Beam::default()
    };
    let mut history = History::default();
    assert_eq!(d.run(&mut world, &mut history, How::All), End::Stopped);
    assert_eq!(thicknesses(&history), [6.0, 6.5]);
    // Saved, opened and gone on with.
    let text = serde_json::to_string(&(&d.graph, &history)).unwrap();
    let (graph, mut opened): (DesignGraph, History) = serde_json::from_str(&text).unwrap();
    assert_eq!((&graph, &opened), (&d.graph, &history));
    world.stop_at = usize::MAX;
    assert_eq!(d.run(&mut world, &mut opened, How::All), End::Holds);
    assert_eq!(world.computed[..4], [6.0, 6.5, 7.0, 7.0]);
    let all = thicknesses(&opened);
    assert!(all.windows(2).all(|w| w[1] - w[0] == 0.5), "{all:?}");
}

#[test]
fn a_design_that_cannot_be_made_is_named_and_ends_a_feedback() {
    let mut d = beam();
    // Thinner and thinner, from what came out: no result, nothing to go on.
    let part = d.maths("math.multiply@1", (d.stress, "value"), 0.0);
    let less = d.maths("math.add@1", (part, "result"), 0.4);
    d.feed_back((less, "result"), 6.0);
    let (mut world, mut history) = (Beam::default(), History::default());
    let end = d.run(&mut world, &mut history, How::All);
    let End::Failed(trouble) = end else {
        panic!("{end:?}");
    };
    assert_eq!(trouble.node, None);
    assert!(trouble.why.contains("Pad.1"), "{}", trouble.why);
    assert_eq!(history.rounds.len(), 2);
    assert_eq!(history.rounds[1].troubles, [trouble]);
}

#[test]
fn a_round_block_goes_through_a_list_and_leaves_out_what_cannot_be_made() {
    let mut d = beam();
    let round = d.node(ROUND);
    let height = d.maths("math.multiply@1", (round, "round"), 3.0);
    d.wire((height, "result"), (d.variable, "value"));
    let repeat = d.node(REPEAT);
    d.set(repeat, "most", Value::Integer(5));
    let mut world = Beam {
        least: 4.0,
        ..Beam::default()
    };
    let mut history = History::default();
    assert_eq!(d.run(&mut world, &mut history, How::All), End::Most);
    assert_eq!(thicknesses(&history), [3.0, 6.0, 9.0, 12.0, 15.0]);
    let failed: Vec<bool> = (history.rounds.iter())
        .map(|r| !r.troubles.is_empty())
        .collect();
    assert_eq!(failed, [true, false, false, false, false]);
    assert_eq!(history.rounds[0].troubles.len(), 1, "said once");
}

#[test]
fn by_hand_each_round_stays_beside_the_others() {
    let mut d = beam();
    let (mut world, mut history) = (Beam::default(), History::default());
    // Without a value the variable has that of the model.
    assert_eq!(d.run(&mut world, &mut history, How::Once), End::Once);
    d.give(d.variable, "value", 8.0);
    assert_eq!(d.run(&mut world, &mut history, How::Once), End::Once);
    let all: Vec<f64> = history.rounds.iter().map(|r| r.design[0].1).collect();
    assert_eq!(all, [20.0, 8.0]);
    assert_eq!(history.series().len(), 1);

    // Another result of the same design asks for nothing but that.
    let mass = d.result("mass");
    d.run(&mut world, &mut history, How::Once);
    let port = PortRef::new(mass, "value");
    let found = history.rounds[2].number(&port).unwrap();
    assert!((found - DENSITY * WIDTH * 8.0 * LENGTH).abs() < 1e-12);
    assert_eq!(history.designs.len(), 2);
}

#[test]
fn what_a_change_reaches_is_out_of_date() {
    let (mut d, [kept, repeat]) = growing(50);
    let mut world = Beam::default();
    let mut history = History::default();
    d.run(&mut world, &mut history, How::All);
    let changed = |d: &Drawn, world: &Beam| {
        let now = Stamps::of(&d.graph, &d.blocks, world);
        history
            .stamps
            .out_of_date(&now)
            .into_iter()
            .collect::<Vec<_>>()
    };
    assert_eq!(changed(&d, &world), []);
    // The model takes a design: the results still hold.
    world.model = 9.0;
    assert_eq!(changed(&d, &world), []);
    // Another limit: the requirement and what follows from it.
    d.give(kept, "limit", 100.0);
    assert_eq!(changed(&d, &world), [kept, repeat]);
    // Other documents: the results too, but the variable goes its own way.
    world.version = 2;
    assert_eq!(changed(&d, &world), [d.stress, kept, repeat]);
    let before = world.computed.len();
    let mut history = history;
    d.run(&mut world, &mut history, How::All);
    assert_eq!(thicknesses(&history)[0], 6.0);
    assert_eq!(world.computed.len() - before, history.rounds.len());
}

#[test]
fn a_variable_keeps_to_its_range_and_steps() {
    let mut d = sized();
    d.set(d.variable, "low", Value::Number(5.0));
    d.set(d.variable, "high", Value::Number(9.0));
    d.set(d.variable, "step", Value::Number(1.0));
    let (mut world, mut history) = (Beam::default(), History::default());
    // 10.95 is wanted, 9 the most there is: it stays there.
    let end = d.run(&mut world, &mut history, How::All);
    assert_eq!(end, End::Settled { holds: None });
    let all = thicknesses(&history);
    assert!(all.iter().all(|t| t.fract() == 0.0 && *t <= 9.0), "{all:?}");
    assert_eq!(all.last(), Some(&9.0));
}

#[test]
fn a_graph_that_cannot_run_says_why() {
    let mut d = beam();
    d.set(d.variable, "of", Value::Text("depth".into()));
    let mut runner = Runner::new();
    let mut run = |d: &Drawn| {
        let mut history = History::default();
        let cancel = CancelToken::new();
        let mut world = Beam::default();
        let (g, b) = (&d.graph, &d.blocks);
        let end = runner.run(
            g,
            b,
            &mut world,
            &mut history,
            How::All,
            &mut |_| {},
            &cancel,
        );
        (end, history)
    };
    assert!(run(&d).0.unwrap_err().0.contains("there is no depth"));
    // Two blocks for one dimension: the round names the second.
    d.set(d.variable, "of", Value::Text("thickness".into()));
    let twin = d.node(VARIABLE);
    d.set(twin, "of", Value::Text("thickness".into()));
    let (end, history) = run(&d);
    assert_eq!(end.unwrap(), End::Once);
    assert_eq!(history.rounds[0].troubles[0].node, Some(twin));
}
