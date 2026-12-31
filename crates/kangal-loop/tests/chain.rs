// SPDX-License-Identifier: AGPL-3.0-or-later
//! Studies in a chain: heat makes a part warm, the warmth bends it, the
//! stress wears it out. Each is a block with inputs which a small stand-in
//! for the analyses computes; the temperatures stay with it.

mod common;

use kangal_artisan::hash::Fnv;
use kangal_artisan::{
    Access, CancelToken, Group, Handle, NodeDef, NodeId, PortRef, PortSpec, Value, ValueType,
};
use kangal_loop::*;
use std::collections::{BTreeMap, BTreeSet};

const HEAT: &str = "test.heat@1";
const STRESS: &str = "test.stress@1";
const LIFE: &str = "test.life@1";

fn block(id: &'static str, inputs: Vec<PortSpec>, outputs: Vec<PortSpec>) -> NodeDef {
    NodeDef {
        id,
        title: id,
        summary: "A study",
        group: Group::Analysis,
        inputs,
        outputs,
        options: Vec::new(),
        run: give_outputs,
    }
}

fn port(name: &'static str, ty: ValueType) -> PortSpec {
    PortSpec::new(name, ty, Access::Tree, "").optional()
}

fn blocks() -> Blocks {
    let (number, handle) = (ValueType::Number, ValueType::Handle);
    let mut out = Blocks::standard();
    let heat = block(
        HEAT,
        vec![port("power", number)],
        vec![port("warmth", handle), port("hottest", number)],
    );
    let stress = block(
        STRESS,
        vec![port("warmth", handle), port("pressure", handle)],
        vec![port("stress", number)],
    );
    let life = block(
        LIFE,
        vec![port("stress", number)],
        vec![port("years", number)],
    );
    for def in [heat, stress, life] {
        out.add(def, Role::Task);
    }
    out.gives(HEAT, "warmth", "temperatures");
    out.takes(STRESS, "warmth", "temperatures");
    out.takes(STRESS, "pressure", "a pressure on faces");
    out
}

/// The studies: what was computed, in which order, and what is kept.
#[derive(Default)]
struct Studies {
    /// Something each of them depends on.
    room: f64,
    load: f64,
    wear: f64,
    computed: Vec<String>,
    kept: BTreeSet<u64>,
}

impl Studies {
    fn input(task: &Task, name: &str) -> Option<f64> {
        task.inputs.get(name)?.first()?.as_number()
    }

    fn solve(&mut self, height: f64, task: &Task) -> Result<Outputs, Refusal> {
        let one = |v: f64| vec![vec![Value::Number(v)]];
        let refused = |why: &str| Err(Refusal::Task(why.to_owned()));
        match task.ask.block.as_str() {
            HEAT => {
                let power = Self::input(task, "power").unwrap_or(10.0);
                self.kept.insert(task.key);
                let warmth = Handle {
                    state: 0,
                    of: "Heat".into(),
                    what: "temperatures".into(),
                    stamp: task.key,
                };
                Ok(BTreeMap::from([
                    ("warmth".to_owned(), vec![vec![Value::Handle(warmth)]]),
                    ("hottest".to_owned(), one(self.room + power / height)),
                ]))
            }
            STRESS => match task.handles().next() {
                Some(h) if self.kept.contains(&h.stamp) => {
                    Ok(BTreeMap::from([("stress".to_owned(), one(100.0 / height))]))
                }
                Some(_) => refused("the temperatures are gone"),
                None => refused("it needs temperatures"),
            },
            _ => match Self::input(task, "stress") {
                Some(s) => Ok(BTreeMap::from([("years".to_owned(), one(self.wear / s))])),
                None => refused("it needs a stress"),
            },
        }
    }
}

impl World for Studies {
    fn now(&self, _of: &str) -> Result<f64, String> {
        Ok(5.0)
    }

    fn stamp(&self, _varied: &[String]) -> u64 {
        1
    }

    fn compute(&mut self, _: &[Setting], _: &[Ask], _: &CancelToken) -> Result<Answers, String> {
        Ok(Answers::new())
    }

    fn stamp_of(&self, settings: &[Setting], ask: &Ask) -> u64 {
        let mut h = Fnv::new();
        settings.iter().for_each(|s| h.f64(s.value));
        match ask.block.as_str() {
            HEAT => h.f64(self.room),
            LIFE => h.f64(self.wear),
            _ => h.f64(self.load),
        }
        h.finish()
    }

    fn perform(
        &mut self,
        settings: &[Setting],
        task: &Task,
        _cancel: &CancelToken,
    ) -> Result<Outputs, Refusal> {
        self.computed.push(task.ask.block.clone());
        let height = settings.first().map_or(5.0, |s| s.value);
        if height <= 0.0 {
            return Err(Refusal::Design("the part has no height".into()));
        }
        self.solve(height, task)
    }

    fn keeps(&self, handle: &Handle) -> bool {
        self.kept.contains(&handle.stamp)
    }
}

struct Chain {
    blocks: Blocks,
    graph: DesignGraph,
    heat: NodeId,
    stress: NodeId,
    life: NodeId,
}

fn wire(
    graph: &mut DesignGraph,
    blocks: &Blocks,
    from: (NodeId, &str),
    to: (NodeId, &str),
) -> Result<(), ConnectError> {
    let [from, to] = [from, to].map(|(n, p)| PortRef::new(n, p));
    graph.connect(blocks, from, to)
}

fn chain() -> Chain {
    let blocks = blocks();
    let mut graph = DesignGraph::default();
    // The last one first: the order of the wires counts, not that of the ids.
    let [life, stress, heat] = [LIFE, STRESS, HEAT].map(|ty| {
        let own = &mut graph.blocks.graph;
        own.add_node(blocks.registry(), ty).unwrap()
    });
    wire(&mut graph, &blocks, (heat, "warmth"), (stress, "warmth")).unwrap();
    wire(&mut graph, &blocks, (stress, "stress"), (life, "stress")).unwrap();
    Chain {
        blocks,
        graph,
        heat,
        stress,
        life,
    }
}

impl Chain {
    fn run(&self, world: &mut Studies, history: &mut History) -> Vec<NodeId> {
        world.computed.clear();
        let mut worked = Vec::new();
        let mut watch = |s: Step| {
            if let Step::Works { block, .. } = s {
                worked.push(block);
            }
        };
        let cancel = CancelToken::new();
        let mut runner = Runner::new();
        let (graph, blocks) = (&self.graph, &self.blocks);
        let end = runner.run(graph, blocks, world, history, How::All, &mut watch, &cancel);
        end.unwrap();
        worked
    }

    fn years(&self, history: &History) -> Option<f64> {
        let last = history.rounds.last()?;
        last.number(&PortRef::new(self.life, "years"))
    }
}

#[test]
fn a_chain_runs_in_order_and_hands_its_results_on() {
    let c = chain();
    let (mut world, mut history) = (Studies::default(), History::default());
    world.wear = 200.0;
    assert_eq!(c.run(&mut world, &mut history), [c.heat, c.stress, c.life]);
    assert_eq!(world.computed, [HEAT, STRESS, LIFE]);
    assert_eq!(history.rounds.last().unwrap().troubles, []);
    assert_eq!(c.years(&history), Some(10.0));
}

#[test]
fn only_what_is_out_of_date_is_computed_again() {
    let c = chain();
    let (mut world, mut history) = (Studies::default(), History::default());
    world.wear = 200.0;
    c.run(&mut world, &mut history);
    assert!(c.run(&mut world, &mut history).is_empty());
    // What only the last one reads.
    world.wear = 400.0;
    assert_eq!(c.run(&mut world, &mut history), [c.life]);
    assert_eq!(c.years(&history), Some(20.0));
    // The room is warmer: the stress takes the temperatures, and the life
    // finds the same stress as before.
    world.room = 20.0;
    assert_eq!(c.run(&mut world, &mut history), [c.heat, c.stress]);
}

#[test]
fn a_result_no_longer_kept_is_computed_again_for_the_one_that_needs_it() {
    let c = chain();
    let (mut world, mut history) = (Studies::default(), History::default());
    c.run(&mut world, &mut history);
    // As after the program was closed: the history is read from the file.
    let text = serde_json::to_string(&history).unwrap();
    let mut history: History = serde_json::from_str(&text).unwrap();
    world.kept.clear();
    assert!(c.run(&mut world, &mut history).is_empty());
    // Another load: the temperatures are needed, and have to come back.
    world.load = 2.0;
    assert_eq!(c.run(&mut world, &mut history), [c.stress]);
    assert_eq!(world.computed, [HEAT, STRESS]);
    assert_eq!(history.rounds.last().unwrap().troubles, []);
}

#[test]
fn a_study_that_fails_stops_only_what_it_leads_to() {
    let mut c = chain();
    let own = &mut c.graph.blocks.graph;
    let alone = own.add_node(c.blocks.registry(), STRESS).unwrap();
    let after = own.add_node(c.blocks.registry(), LIFE).unwrap();
    wire(
        &mut c.graph,
        &c.blocks,
        (alone, "stress"),
        (after, "stress"),
    )
    .unwrap();
    let (mut world, mut history) = (Studies::default(), History::default());
    world.wear = 200.0;
    c.run(&mut world, &mut history);
    let last = history.rounds.last().unwrap();
    // Told once, at its root.
    let told: Vec<_> = last
        .troubles
        .iter()
        .map(|t| (t.node, t.why.as_str()))
        .collect();
    assert_eq!(told, [(Some(alone), "it needs temperatures")]);
    assert_eq!(c.years(&history), Some(10.0));
}

#[test]
fn a_wire_that_does_not_fit_says_why() {
    let mut c = chain();
    let wrong = wire(
        &mut c.graph,
        &c.blocks,
        (c.heat, "warmth"),
        (c.stress, "pressure"),
    );
    let why = wrong.unwrap_err().to_string();
    assert!(why.contains("gives temperatures"), "{why}");
    assert!(why.contains("takes a pressure on faces"), "{why}");
    let wrong = wire(
        &mut c.graph,
        &c.blocks,
        (c.heat, "hottest"),
        (c.stress, "warmth"),
    );
    assert!(wrong.unwrap_err().to_string().contains("number"));
}

#[test]
fn a_design_that_cannot_be_made_is_told_once() {
    let mut c = chain();
    let own = &mut c.graph.blocks.graph;
    let height = own.add_node(c.blocks.registry(), VARIABLE).unwrap();
    let set = |own: &mut kangal_artisan::Graph, v: f64| {
        let values = vec![Value::Number(v)];
        own.set_constant(c.blocks.registry(), height, "value", values)
            .unwrap();
    };
    own.set_option(
        c.blocks.registry(),
        height,
        "of",
        Value::Text("height".into()),
    )
    .unwrap();
    set(own, -1.0);
    let (mut world, mut history) = (Studies::default(), History::default());
    c.run(&mut world, &mut history);
    let last = history.rounds.last().unwrap();
    assert_eq!(last.troubles.len(), 1, "{:?}", last.troubles);
    assert_eq!(last.troubles[0].node, None);
    set(&mut c.graph.blocks.graph, 4.0);
    c.run(&mut world, &mut history);
    assert_eq!(history.rounds.last().unwrap().troubles, []);
    // A value that depends on a study of the design is a circle.
    let circle = wire(
        &mut c.graph,
        &c.blocks,
        (c.life, "years"),
        (height, "value"),
    );
    assert!(matches!(circle, Err(ConnectError::Circle(_))));
}

#[test]
fn a_chain_can_be_stopped() {
    let c = chain();
    let (mut world, mut history) = (Studies::default(), History::default());
    let cancel = CancelToken::new();
    let stop = cancel.clone();
    let mut watch = |s: Step| {
        if matches!(s, Step::Works { at: 1, .. }) {
            stop.cancel();
        }
    };
    let mut runner = Runner::new();
    let end = runner.run(
        &c.graph,
        &c.blocks,
        &mut world,
        &mut history,
        How::All,
        &mut watch,
        &cancel,
    );
    assert_eq!(end.unwrap(), End::Stopped);
    // What was finished is kept.
    assert_eq!(c.run(&mut world, &mut history), [c.stress, c.life]);
}

/// The wear has no bound: the life is no number, and the rounds can still be
/// written and read.
#[test]
fn an_output_that_is_no_number_is_a_failure_of_its_block() {
    let c = chain();
    for wear in [f64::INFINITY, f64::NAN] {
        let (mut world, mut history) = (Studies::default(), History::default());
        world.wear = wear;
        c.run(&mut world, &mut history);
        let last = history.rounds.last().unwrap();
        assert_eq!(last.troubles.len(), 1, "{:?}", last.troubles);
        assert_eq!(last.troubles[0].node, Some(c.life));
        let why = &last.troubles[0].why;
        assert!(
            why.contains("'years'") && why.contains("no finite number"),
            "{why}"
        );
        assert_eq!(c.years(&history), None);
        let text = serde_json::to_string(&history).unwrap();
        assert_eq!(serde_json::from_str::<History>(&text).unwrap(), history);
    }
}
