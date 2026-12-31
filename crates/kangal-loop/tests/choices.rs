// SPDX-License-Identifier: AGPL-3.0-or-later
//! Goal Search among things one can buy (docs/design/design-loop.md,
//! "Choices"): flat bars by their name, sheets by their thickness.

mod common;

use common::Drawn;
use kangal_artisan::{CancelToken, NodeId, PortRef, Value};
use kangal_loop::*;

/// Bars as width x thickness, in no order.
const BARS: &str = "20x10; 40x12; 30x10; 25x15; 20x12; 50x8";
const LIMIT: f64 = 100.0;

/// A cantilever of 500 N at 120 mm.
fn stress(width: f64, thickness: f64) -> f64 {
    6.0 * 500.0 * 120.0 / (width * thickness * thickness)
}

/// The dimensions of the model, and every design that was computed.
#[derive(Default)]
struct Bar {
    computed: Vec<[f64; 2]>,
}

impl World for Bar {
    fn now(&self, of: &str) -> Result<f64, String> {
        match of {
            "width" => Ok(20.0),
            "thickness" => Ok(10.0),
            _ => Err(format!("there is no {of}")),
        }
    }

    fn stamp(&self, _varied: &[String]) -> u64 {
        1
    }

    fn compute(
        &mut self,
        settings: &[Setting],
        asks: &[Ask],
        _cancel: &CancelToken,
    ) -> Result<Answers, String> {
        let of = |name: &str| {
            let own = settings.iter().find(|s| s.of == name);
            own.map_or_else(|| self.now(name), |s| Ok(s.value))
        };
        let (width, thickness) = (of("width")?, of("thickness")?);
        self.computed.push([width, thickness]);
        let answer = |ask: &Ask| match ask.options["number"].to_string().as_str() {
            "stress" => Ok(vec![Value::Number(stress(width, thickness))]),
            "mass" => Ok(vec![Value::Number(width * thickness)]),
            other => Err(format!("there is no {other}")),
        };
        Ok(asks.iter().map(|a| (a.clone(), answer(a))).collect())
    }
}

/// The lightest bar whose stress is allowed is searched.
fn searched(d: &mut Drawn) -> NodeId {
    let mass = d.result("mass");
    let limit = d.at_most(d.stress, LIMIT);
    let search = d.node(SEARCH);
    d.wire((mass, "value"), (search, "least"));
    d.wire((limit, "use"), (search, "limits"));
    search
}

/// A choice of a bar whose two numbers go into width and thickness.
fn bars() -> (Drawn, NodeId) {
    let mut d = Drawn::new("thickness");
    let width = d.varied("width");
    let choice = d.node(CHOICE);
    d.set(choice, "choices", Value::Text(BARS.into()));
    for (index, variable) in [(0.0, width), (1.0, d.variable)] {
        let one = d.node("list.item@1");
        d.wire((choice, "numbers"), (one, "list"));
        d.give(one, "index", index);
        d.wire((one, "item"), (variable, "value"));
    }
    searched(&mut d);
    (d, choice)
}

fn best(history: &History) -> &Round {
    &history.series()[history.best.as_ref().unwrap().rounds[0]]
}

#[test]
fn the_search_ends_with_a_bar_of_the_list() {
    let (d, choice) = bars();
    let (mut world, mut history) = (Bar::default(), History::default());
    d.run(&mut world, &mut history, How::All);
    // By hand: 20x12 has 125 MPa, 30x10 has 120, 40x12, 25x15 and 50x8 hold
    // or not: the least area of those that do.
    let sizes = [
        [20.0, 10.0],
        [40.0, 12.0],
        [30.0, 10.0],
        [25.0, 15.0],
        [20.0, 12.0],
        [50.0, 8.0],
    ];
    let hold = sizes.iter().filter(|[w, t]| stress(*w, *t) <= LIMIT);
    let by_hand = hold.min_by(|a, b| (a[0] * a[1]).total_cmp(&(b[0] * b[1])));
    let item = best(&history).value(&PortRef::new(choice, ITEM));
    assert_eq!(item, Some(&[Value::Text("25x15".into())][..]));
    assert_eq!(by_hand, Some(&[25.0, 15.0]));
    assert!(world.computed.iter().all(|c| sizes.contains(c)));
    assert!(world.computed.len() <= sizes.len(), "{:?}", world.computed);
}

#[test]
fn an_item_that_is_given_is_not_searched() {
    let (mut d, choice) = bars();
    let graph = &mut d.graph.blocks.graph;
    let item = vec![Value::Text("50x8".into())];
    let set = graph.set_constant(d.blocks.registry(), choice, ITEM, item);
    set.unwrap();
    let mut history = History::default();
    let mut runner = Runner::new();
    let (mut world, cancel) = (Bar::default(), CancelToken::new());
    let ended = runner.run(
        &d.graph,
        &d.blocks,
        &mut world,
        &mut history,
        How::All,
        &mut |_| {},
        &cancel,
    );
    assert!(ended.unwrap_err().0.contains("nothing to change"));
}

#[test]
fn a_variable_takes_only_what_its_list_has() {
    let mut d = Drawn::new("thickness");
    d.set(
        d.variable,
        "values",
        Value::Text("8; 10; 12; 15; 20; 25".into()),
    );
    searched(&mut d);
    let (mut world, mut history) = (Bar::default(), History::default());
    d.run(&mut world, &mut history, How::All);
    // 20 mm wide: 13.4 mm is needed.
    assert_eq!(best(&history).design[0].1, 15.0);
    let listed = [8.0, 10.0, 12.0, 15.0, 20.0, 25.0];
    assert!(world.computed.iter().all(|c| listed.contains(&c[1])));
    // A value from elsewhere goes to the one next to it.
    let mut by_hand = Drawn::new("thickness");
    let list = Value::Text("8; 10; 12".into());
    by_hand.set(by_hand.variable, "values", list);
    by_hand.give(by_hand.variable, "value", 11.4);
    let mut history = History::default();
    by_hand.run(&mut world, &mut history, How::All);
    assert_eq!(history.series()[0].design[0].1, 12.0);
}
