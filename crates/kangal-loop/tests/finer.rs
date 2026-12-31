// SPDX-License-Identifier: AGPL-3.0-or-later
//! The best design of a search computed once more on finer meshes
//! (docs/design/design-loop.md, "Goal Search"), and the fewest designs a
//! search can be allowed. The world is a rod: its stress is the load over its
//! section, and a finer mesh finds `sharper` times as much.

mod common;

use common::{Drawn, RESULT};
use kangal_artisan::{CancelToken, NodeId, PortRef, Value};
use kangal_loop::*;
use std::cell::Cell;

struct Rod<'a> {
    sharper: Option<f64>,
    factor: f64,
    /// So many designs were computed on finer meshes.
    looked: &'a Cell<usize>,
}

impl<'a> Rod<'a> {
    fn new(sharper: Option<f64>, looked: &'a Cell<usize>) -> Rod<'a> {
        Rod {
            sharper,
            factor: 1.0,
            looked,
        }
    }
}

impl World for Rod<'_> {
    fn now(&self, _of: &str) -> Result<f64, String> {
        Ok(8.0)
    }

    fn stamp(&self, _varied: &[String]) -> u64 {
        7
    }

    fn compute(
        &mut self,
        settings: &[Setting],
        asks: &[Ask],
        _cancel: &CancelToken,
    ) -> Result<Answers, String> {
        if self.factor != 1.0 {
            self.looked.set(self.looked.get() + 1);
        }
        let section = settings[0].value;
        let answer = |ask: &Ask| match ask.options["number"].to_string().as_str() {
            "stress" => 1000.0 * self.factor / section,
            _ => section,
        };
        let own = asks.iter();
        Ok(own
            .map(|a| (a.clone(), Ok(vec![Value::Number(answer(a))])))
            .collect())
    }

    fn finer(&self) -> Option<Box<dyn World + '_>> {
        Some(Box::new(Rod {
            sharper: None,
            factor: self.sharper?,
            looked: self.looked,
        }))
    }
}

/// The least section whose stress is at most 100: 10.
fn searched() -> (Drawn, NodeId) {
    let mut d = Drawn::new("section");
    let (variable, stress) = (d.variable, d.stress);
    d.set(variable, "low", Value::Number(2.0));
    d.set(variable, "high", Value::Number(40.0));
    let limit = d.at_most(stress, 100.0);
    let section = d.result("section");
    let search = d.node(SEARCH);
    d.wire((section, "value"), (search, "least"));
    d.wire((limit, "use"), (search, "limits"));
    d.set(search, "most", Value::Integer(20));
    (d, search)
}

#[test]
fn a_limit_kept_by_a_hair_is_broken_on_a_finer_mesh() {
    let looked = Cell::new(0);
    let (mut d, search) = searched();
    let mut history = History::default();
    d.run(&mut Rod::new(Some(1.5), &looked), &mut history, How::All);
    let best = history.best.clone().unwrap();
    assert!(best.allowed, "on the usual mesh");
    let round = &history.series()[best.rounds[0]];
    let finer = best.finer.as_ref().expect("it was looked at once more");
    assert_eq!(finer.design, round.design, "the same design");
    assert_eq!((round.holds, finer.holds), (Some(true), Some(false)));
    let stress = PortRef::new(d.stress, "value");
    let [a, b] = [round, finer].map(|r| r.number(&stress).unwrap());
    assert!((b / a - 1.5).abs() < 1e-12, "{a} {b}");
    assert_eq!(looked.get(), 1, "no other design");
    // Kept with the file, and not done twice.
    let text = serde_json::to_string(&history).unwrap();
    let mut opened: History = serde_json::from_str(&text).unwrap();
    assert_eq!(opened, history);
    d.run(&mut Rod::new(Some(1.5), &looked), &mut opened, How::All);
    assert_eq!(opened.best, history.best);
    assert_eq!(looked.get(), 1);
    // Without the setting there is no other look.
    d.set(search, "finer", Value::Bool(false));
    let mut history = History::default();
    d.run(&mut Rod::new(Some(1.5), &looked), &mut history, How::All);
    assert!(history.best.unwrap().finer.is_none());
    assert_eq!(looked.get(), 1);
}

#[test]
fn a_mesh_that_is_fine_enough_says_so() {
    let looked = Cell::new(0);
    let (d, _) = searched();
    let mut history = History::default();
    d.run(&mut Rod::new(Some(0.99), &looked), &mut history, How::All);
    let finer = history.best.unwrap().finer.unwrap();
    assert_eq!(finer.holds, Some(true));
    // A world without finer meshes is asked nothing.
    let mut history = History::default();
    d.run(&mut Rod::new(None, &looked), &mut history, How::All);
    assert!(history.best.unwrap().finer.is_none());
}

#[test]
fn the_fewest_designs_follow_from_what_is_to_change() {
    let (mut d, search) = searched();
    let least = |d: &Drawn| least_designs(&d.graph, &d.blocks);
    assert_eq!(searched_of(&d), [d.variable]);
    assert_eq!(least(&d), Some(3));
    // One without a range is not changed, one with a list is.
    let other = d.varied("width");
    assert_eq!(least(&d), Some(3));
    d.set(other, "values", Value::Text("1; 2; 4".into()));
    assert_eq!(least(&d), Some(4));
    // A value of its own keeps it as it is.
    d.give(other, "value", 2.0);
    assert_eq!(least(&d), Some(3));
    // As many are enough, one fewer is refused.
    let looked = Cell::new(0);
    let run = |d: &Drawn, most: i64| {
        let mut own = d.graph.clone();
        let graph = &mut own.blocks.graph;
        let most = Value::Integer(most);
        graph
            .set_option(d.blocks.registry(), search, "most", most)
            .unwrap();
        let (mut world, mut history) = (Rod::new(None, &looked), History::default());
        let cancel = CancelToken::new();
        let done = Runner::new().run(
            &own,
            &d.blocks,
            &mut world,
            &mut history,
            How::All,
            &mut |_| {},
            &cancel,
        );
        done.is_ok()
    };
    assert!(run(&d, 3));
    assert!(!run(&d, 2));
    // Nothing to change, or no search: nothing to say.
    d.give(d.variable, "value", 5.0);
    assert_eq!(least(&d), None);
    let mut alone = Drawn::new("section");
    alone.node(RESULT);
    assert_eq!(least(&alone), None);
}

fn searched_of(d: &Drawn) -> Vec<NodeId> {
    kangal_loop::searched(&d.graph, &d.blocks)
}
