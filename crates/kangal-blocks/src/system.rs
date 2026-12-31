// SPDX-License-Identifier: AGPL-3.0-or-later
//! One set of equations made of a diagram. The unknowns are the states of the
//! blocks, one speed for each set of joints that are one (its **node**), an
//! output that goes back into the blocks it hangs on, and what holding blocks
//! hold with. States and the speeds of nodes with a store have a slope, the
//! others an equation that has to be 0.
//!
//! Joints with a fixed ratio between them are one node, each with its factor:
//! no unknown force is needed for a gear.

use crate::diagram::{Diagram, Feed};
use crate::part::{Now, Part, Turned};
use crate::BlockError;

/// More would not be drawn by hand; the matrix is a full one.
const MOST_PARTS: usize = 1000;

struct Own {
    name: String,
    part: Box<dyn Part>,
    feeds: Vec<Feed>,
    /// Where its things begin in the lists of all.
    input: usize,
    inputs: usize,
    output: usize,
    outputs: usize,
    joint: usize,
    joints: usize,
    state: usize,
    states: usize,
    memory: usize,
    memories: usize,
    reaction: Option<usize>,
}

/// What decides the speed of a node.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Decided {
    /// Its store: 1 over its size.
    Store(f64),
    /// Nothing is stored: what goes in goes out.
    Sum,
    /// A block gives it, by its place.
    Driven(usize),
    Still,
}

struct Node {
    unknown: usize,
    decided: Decided,
}

pub struct System {
    parts: Vec<Own>,
    /// The order in which outputs can be worked out.
    order: Vec<usize>,
    /// Of each joint: its node and how many times as fast as it.
    at: Vec<(usize, f64)>,
    nodes: Vec<Node>,
    /// Inputs that are read before their output is known: input, output,
    /// unknown.
    back: Vec<(usize, usize, usize)>,
    pub size: usize,
    /// Which unknowns have a slope.
    pub has_slope: Vec<bool>,
    outputs: usize,
    inputs: usize,
    pub start: Vec<f64>,
    pub memory: Vec<f64>,
    /// Blocks whose output is this instead of their own (`gain.rs`).
    pub probes: Vec<(usize, f64)>,
}

/// Room for one evaluation, used again.
#[derive(Default)]
pub struct Room {
    pub outputs: Vec<f64>,
    pub inputs: Vec<f64>,
    speeds: Vec<f64>,
    through: Vec<f64>,
    sums: Vec<f64>,
    gains: Vec<f64>,
}

/// A system at a moment, after a run.
pub struct Standing {
    pub(crate) system: System,
    pub(crate) t: f64,
    pub(crate) y: Vec<f64>,
    pub(crate) memory: Vec<f64>,
}

impl System {
    pub fn of(diagram: Diagram) -> Result<System, BlockError> {
        if diagram.parts.is_empty() {
            return BlockError::drawn("there is no block yet");
        }
        if diagram.parts.len() > MOST_PARTS {
            return BlockError::drawn(format!("more than {MOST_PARTS} blocks"));
        }
        let (mut start, mut memory) = (Vec::new(), Vec::new());
        let (mut input, mut output, mut joint) = (0, 0, 0);
        let mut parts: Vec<Own> = Vec::new();
        for p in diagram.parts {
            let (states, kept) = (p.part.states(), p.part.memory());
            let own = Own {
                input,
                inputs: p.part.inputs(),
                output,
                outputs: p.part.outputs(),
                joint,
                joints: p.part.joints().len(),
                state: start.len(),
                states: states.len(),
                memory: memory.len(),
                memories: kept.len(),
                reaction: None,
                name: p.name,
                part: p.part,
                feeds: p.inputs,
            };
            if own.feeds.len() != own.inputs {
                return BlockError::drawn(format!("{} lacks an input", own.name));
            }
            input += own.inputs;
            output += own.outputs;
            joint += own.joints;
            start.extend(states);
            memory.extend(kept);
            parts.push(own);
        }
        for p in &parts {
            for f in &p.feeds {
                match f {
                    Feed::Value(v) if !v.is_finite() => {
                        return BlockError::drawn(format!("an input of {} is no number", p.name));
                    }
                    Feed::From(from, o) if parts.get(*from).is_none_or(|q| *o >= q.outputs) => {
                        return BlockError::drawn(format!(
                            "an input of {} comes from nowhere",
                            p.name
                        ));
                    }
                    _ => {}
                }
            }
        }
        let mut has_slope = vec![true; start.len()];
        let (at, stores) = nodes_of(&parts, &diagram.joined, joint)?;
        let mut nodes = Vec::new();
        for s in stores {
            nodes.push(Node {
                unknown: start.len(),
                decided: s.decided,
            });
            start.push(s.start);
            has_slope.push(matches!(s.decided, Decided::Store(_)));
        }
        let order = order_of(&parts);
        let mut place = vec![0; parts.len()];
        for (k, p) in order.iter().enumerate() {
            place[*p] = k;
        }
        let mut back = Vec::new();
        for (i, p) in parts.iter().enumerate().filter(|(_, p)| p.part.is_direct()) {
            for (k, f) in p.feeds.iter().enumerate() {
                match *f {
                    Feed::From(from, o) if place[from] >= place[i] => {
                        back.push((p.input + k, parts[from].output + o, start.len()));
                        start.push(0.0);
                        has_slope.push(false);
                    }
                    _ => {}
                }
            }
        }
        for p in parts.iter_mut().filter(|p| p.part.reacts()) {
            for j in p.joint..p.joint + p.joints {
                if matches!(nodes[at[j].0].decided, Decided::Sum | Decided::Driven(_)) {
                    let why = "needs an inertia or a fixed point at each of its joints";
                    return BlockError::drawn(format!("{} {why}", p.name));
                }
            }
            p.reaction = Some(start.len());
            start.push(0.0);
            has_slope.push(false);
        }
        Ok(System {
            parts,
            order,
            at,
            nodes,
            back,
            size: start.len(),
            has_slope,
            outputs: output,
            inputs: input,
            start,
            memory,
            probes: Vec::new(),
        })
    }

    /// What unknown `i` is, for a reason.
    pub fn name_of(&self, i: usize) -> String {
        for p in &self.parts {
            if (p.state..p.state + p.states).contains(&i) || p.reaction == Some(i) {
                return p.name.clone();
            }
        }
        if let Some(n) = self.nodes.iter().position(|n| n.unknown == i) {
            let is_there = |p: &&Own| (p.joint..p.joint + p.joints).any(|j| self.at[j].0 == n);
            let names: Vec<&str> = (self.parts.iter().filter(is_there))
                .map(|p| p.name.as_str())
                .collect();
            return format!("the joint of {}", names.join(", "));
        }
        let input = self.back.iter().find(|b| b.2 == i).map(|b| b.0);
        let own = input.and_then(|k| {
            let mut all = self.parts.iter();
            all.find(|p| (p.input..p.input + p.inputs).contains(&k))
        });
        own.map_or_else(String::new, |p| format!("the loop through {}", p.name))
    }

    /// Works out outputs, speeds and sums at `y`, and into `out` slopes and
    /// what has to be 0.
    pub fn rates(&self, t: f64, y: &[f64], memory: &[f64], room: &mut Room, out: &mut [f64]) {
        self.signals(t, y, memory, room);
        room.sums.clear();
        room.sums.resize(self.nodes.len(), 0.0);
        room.through.clear();
        room.through.resize(self.at.len(), 0.0);
        for p in &self.parts {
            let now = p.now(t, y, memory, room_of(&room.inputs, &room.speeds));
            p.part.slopes(&now, &mut out[p.state..p.state + p.states]);
            let own = p.joint..p.joint + p.joints;
            p.part.through(&now, &mut room.through[own.clone()]);
            for j in own {
                let (node, times) = self.at[j];
                room.sums[node] += times * room.through[j];
            }
        }
        for (n, sum) in self.nodes.iter().zip(&room.sums) {
            out[n.unknown] = match n.decided {
                Decided::Store(by) => by * sum,
                Decided::Sum => *sum,
                Decided::Still => y[n.unknown],
                Decided::Driven(p) => {
                    let p = &self.parts[p];
                    let now = p.now(t, y, memory, room_of(&room.inputs, &room.speeds));
                    let wanted = p.part.drives(&now).unwrap_or(0.0);
                    room.speeds[p.joint] - wanted
                }
            };
        }
        for (_, output, unknown) in &self.back {
            out[*unknown] = room.outputs[*output] - y[*unknown];
        }
        room.gains.clear();
        room.gains.extend(
            self.at
                .iter()
                .map(|(n, times)| match self.nodes[*n].decided {
                    Decided::Store(by) => times * by * room.sums[*n],
                    _ => 0.0,
                }),
        );
        for p in &self.parts {
            if let Some(r) = p.reaction {
                let now = p.now(t, y, memory, room_of(&room.inputs, &room.speeds));
                let gains = &room.gains[p.joint..p.joint + p.joints];
                out[r] = p.part.balance(&now, gains);
            }
        }
    }

    /// The outputs of all blocks at `y`, what goes into them, and the speeds
    /// at their joints.
    pub fn signals(&self, t: f64, y: &[f64], memory: &[f64], room: &mut Room) {
        room.speeds.clear();
        let speed = |(n, times): &(usize, f64)| times * y[self.nodes[*n].unknown];
        room.speeds.extend(self.at.iter().map(speed));
        room.outputs.resize(self.outputs, 0.0);
        room.inputs.resize(self.inputs, 0.0);
        for i in &self.order {
            let p = &self.parts[*i];
            self.fill(p, room);
            for (input, _, unknown) in &self.back {
                if (p.input..p.input + p.inputs).contains(input) {
                    room.inputs[*input] = y[*unknown];
                }
            }
            let now = p.now(t, y, memory, room_of(&room.inputs, &room.speeds));
            let out = &mut room.outputs[p.output..p.output + p.outputs];
            p.part.give(&now, out);
            if let Some((_, v)) = self.probes.iter().find(|(at, _)| at == i) {
                out[0] = *v;
            }
        }
        // Now that all are known.
        for p in &self.parts {
            self.fill(p, room);
        }
    }

    fn fill(&self, p: &Own, room: &mut Room) {
        for (k, f) in p.feeds.iter().enumerate() {
            room.inputs[p.input + k] = match f {
                Feed::Value(v) => *v,
                Feed::From(from, o) => room.outputs[self.parts[*from].output + o],
            };
        }
    }

    /// What switches when it falls below 0; `room` is that of `y`.
    pub fn holds(&self, t: f64, y: &[f64], memory: &[f64], room: &Room, out: &mut Vec<f64>) {
        out.clear();
        for p in &self.parts {
            let now = p.now(t, y, memory, room_of(&room.inputs, &room.speeds));
            p.part.holds(&now, out);
        }
    }

    /// Lets every block change at an event; says which did and what.
    pub fn turn(
        &mut self,
        t: f64,
        y: &mut [f64],
        memory: &mut [f64],
        room: &Room,
    ) -> Vec<(usize, &'static str)> {
        let mut out = Vec::new();
        for (i, p) in self.parts.iter_mut().enumerate() {
            let inputs = &room.inputs[p.input..p.input + p.inputs];
            let joints = p.joint..p.joint + p.joints;
            let states = y[p.state..p.state + p.states].to_vec();
            let kept = memory[p.memory..p.memory + p.memories].to_vec();
            let now = Now {
                t,
                inputs,
                speeds: &room.speeds[joints.clone()],
                states: &states,
                memory: &kept,
                reaction: p.reaction.map_or(0.0, |r| y[r]),
            };
            let mut speeds = now.speeds.to_vec();
            let (mut next, mut next_kept) = (states.clone(), kept.clone());
            let what = p.part.turn(
                &now,
                &mut Turned {
                    states: &mut next,
                    memory: &mut next_kept,
                    speeds: &mut speeds,
                },
            );
            let Some(what) = what else {
                continue;
            };
            for (j, (new, old)) in joints.zip(speeds.iter().zip(now.speeds)) {
                let (node, times) = self.at[j];
                let node = &self.nodes[node];
                if new != old && matches!(node.decided, Decided::Store(_)) {
                    y[node.unknown] = new / times;
                }
            }
            y[p.state..p.state + p.states].copy_from_slice(&next);
            memory[p.memory..p.memory + p.memories].copy_from_slice(&next_kept);
            out.push((i, what));
        }
        out
    }

    /// Lets every block put its states back after a step; true: one did.
    /// `room` is that of `y`.
    pub fn put_back(
        &self,
        t: f64,
        y: &mut [f64],
        memory: &[f64],
        room: &Room,
    ) -> Result<bool, BlockError> {
        let mut any = false;
        for p in self.parts.iter().filter(|p| p.states > 0) {
            let now = p.now(t, y, memory, room_of(&room.inputs, &room.speeds));
            let own = p.part.put_back(&now);
            let own = own.map_err(|why| BlockError::Unsolved(format!("{}: {why}", p.name)))?;
            if let Some(own) = own.filter(|o| o.len() == p.states) {
                y[p.state..p.state + p.states].copy_from_slice(&own);
                any = true;
            }
        }
        Ok(any)
    }

    /// Tells every block of a moment that is kept.
    pub fn pass(
        &mut self,
        t: f64,
        y: &[f64],
        memory: &[f64],
        room: &Room,
        settled: bool,
    ) -> Result<(), BlockError> {
        for p in &mut self.parts {
            let now = Now {
                t,
                inputs: &room.inputs[p.input..p.input + p.inputs],
                speeds: &room.speeds[p.joint..p.joint + p.joints],
                states: &y[p.state..p.state + p.states],
                memory: &memory[p.memory..p.memory + p.memories],
                reaction: p.reaction.map_or(0.0, |r| y[r]),
            };
            let done = p.part.pass(&now, settled);
            done.map_err(|why| BlockError::Unsolved(format!("{}: {why}", p.name)))?;
        }
        Ok(())
    }

    /// The next moment something breaks off after `t`.
    pub fn next(&self, t: f64, memory: &[f64]) -> Option<f64> {
        let own = |p: &Own| p.part.next(t, &memory[p.memory..p.memory + p.memories]);
        let all = self.parts.iter().filter_map(own);
        all.filter(|v| *v > t).min_by(f64::total_cmp)
    }

    pub fn longest(&self) -> Option<f64> {
        let all = self.parts.iter().filter_map(|p| p.part.longest());
        all.min_by(f64::total_cmp)
    }

    pub fn is_over(&self, memory: &[f64]) -> bool {
        let own = |p: &Own| p.part.is_over(&memory[p.memory..p.memory + p.memories]);
        self.parts.iter().any(own)
    }

    /// The place of output `o` of block `p` among all.
    pub fn output(&self, p: usize, o: usize) -> Option<usize> {
        let own = self.parts.get(p).filter(|own| o < own.outputs)?;
        Some(own.output + o)
    }

    pub fn marks(&self) -> impl Iterator<Item = usize> + '_ {
        let all = self.parts.iter().enumerate();
        all.filter(|(_, p)| p.part.is_mark()).map(|(i, _)| i)
    }

    /// Blocks that give their input so much later.
    pub fn late(&self) -> Vec<(usize, f64)> {
        let all = self.parts.iter().enumerate();
        all.filter_map(|(i, p)| Some((i, p.part.late()?))).collect()
    }

    /// Blocks that only change from moment to moment.
    pub fn jumping(&self) -> Vec<String> {
        let all = self.parts.iter().filter(|p| p.part.jumps());
        all.map(|p| p.name.clone()).collect()
    }

    pub fn name(&self, part: usize) -> &str {
        self.parts.get(part).map_or("", |p| p.name.as_str())
    }

    /// Where its first input stands among all.
    pub fn first_input(&self, part: usize) -> usize {
        self.parts[part].input
    }
}

fn room_of<'a>(inputs: &'a [f64], speeds: &'a [f64]) -> [&'a [f64]; 2] {
    [inputs, speeds]
}

impl Own {
    fn now<'a>(
        &self,
        t: f64,
        y: &'a [f64],
        memory: &'a [f64],
        [inputs, speeds]: [&'a [f64]; 2],
    ) -> Now<'a> {
        Now {
            t,
            inputs: &inputs[self.input..self.input + self.inputs],
            speeds: &speeds[self.joint..self.joint + self.joints],
            states: &y[self.state..self.state + self.states],
            memory: &memory[self.memory..self.memory + self.memories],
            reaction: self.reaction.map_or(0.0, |r| y[r]),
        }
    }
}

/// Every block behind those its outputs hang on; in a loop one of them comes
/// too early.
fn order_of(parts: &[Own]) -> Vec<usize> {
    fn visit(i: usize, parts: &[Own], seen: &mut [bool], out: &mut Vec<usize>) {
        if std::mem::replace(&mut seen[i], true) {
            return;
        }
        if parts[i].part.is_direct() {
            for f in &parts[i].feeds {
                if let Feed::From(from, _) = f {
                    visit(*from, parts, seen, out);
                }
            }
        }
        out.push(i);
    }
    let mut seen = vec![false; parts.len()];
    let mut out = Vec::with_capacity(parts.len());
    for i in 0..parts.len() {
        visit(i, parts, &mut seen, &mut out);
    }
    out
}

struct Decision {
    decided: Decided,
    start: f64,
}

/// Joints that are one, each with its ratio to the first of them.
struct Sets {
    above: Vec<usize>,
    times: Vec<f64>,
}

impl Sets {
    /// The first of its set and how many times as fast `j` is.
    fn root(&self, mut j: usize) -> (usize, f64) {
        let mut times = 1.0;
        while self.above[j] != j {
            times *= self.times[j];
            j = self.above[j];
        }
        (j, times)
    }

    /// Joint `a` is `ratio` times as fast as `b`; false: it is not so
    /// already, by another way.
    fn tie(&mut self, a: usize, b: usize, ratio: f64) -> bool {
        let ((ra, ta), (rb, tb)) = (self.root(a), self.root(b));
        // ta * va = ratio * tb * vb for the first ones va and vb.
        let own = ratio * tb / ta;
        if ra == rb {
            return (own - 1.0).abs() < 1e-9;
        }
        self.above[ra] = rb;
        self.times[ra] = own;
        true
    }
}

type Nodes = (Vec<(usize, f64)>, Vec<Decision>);

fn nodes_of(
    parts: &[Own],
    joined: &[[(usize, usize); 2]],
    joints: usize,
) -> Result<Nodes, BlockError> {
    let mut sets = Sets {
        above: (0..joints).collect(),
        times: vec![1.0; joints],
    };
    let place = |(p, j): (usize, usize)| {
        let own = parts.get(p)?;
        let domain = own.part.joints().get(j)?;
        Some((own.joint + j, *domain, own.name.as_str()))
    };
    for [a, b] in joined {
        let (Some((a, of_a, name_a)), Some((b, of_b, name_b))) = (place(*a), place(*b)) else {
            return BlockError::drawn("a joint leads nowhere");
        };
        if of_a != of_b {
            return BlockError::drawn(format!(
                "{name_a} and {name_b} cannot be joined: one turns, slides or gives heat, the other does not"
            ));
        }
        if !sets.tie(a, b, 1.0) {
            return BlockError::drawn(format!("gears block each other at {name_a} and {name_b}"));
        }
    }
    for p in parts {
        if let Some(ratio) = p.part.ratio() {
            if ratio == 0.0 || !ratio.is_finite() {
                return BlockError::drawn(format!("{} needs a ratio that is not 0", p.name));
            }
            if !sets.tie(p.joint, p.joint + 1, ratio) {
                return BlockError::drawn(format!("{} blocks itself", p.name));
            }
        }
    }
    let mut number = vec![None; joints];
    let mut at = Vec::with_capacity(joints);
    // Size of the store, its speed at the start, and who drives it.
    let mut found: Vec<(f64, Option<f64>, Option<Decided>)> = Vec::new();
    for j in 0..joints {
        let (root, times) = sets.root(j);
        let node = *number[root].get_or_insert_with(|| {
            found.push((0.0, None, None));
            found.len() - 1
        });
        at.push((node, times));
    }
    for (i, p) in parts.iter().enumerate() {
        for j in 0..p.joints {
            let (node, times) = at[p.joint + j];
            let own = &mut found[node];
            if let Some(s) = p.part.store(j) {
                if !(s.size > 0.0 && s.size.is_finite() && s.start.is_finite()) {
                    return BlockError::drawn(format!("{} needs a size above 0", p.name));
                }
                let start = s.start / times;
                let other = own
                    .1
                    .is_some_and(|o| (o - start).abs() > 1e-9 * o.abs().max(1.0));
                if other {
                    let why =
                        "is joined to another one that begins at another speed or temperature";
                    return BlockError::drawn(format!("{} {why}", p.name));
                }
                own.0 += times * times * s.size;
                own.1 = Some(start);
            }
        }
        if p.joints == 0 {
            continue;
        }
        // Only whether it drives is asked, not how fast.
        let (inputs, speeds) = (vec![0.0; p.inputs], vec![0.0; p.joints]);
        let (states, memory) = (p.part.states(), p.part.memory());
        let probe = Now {
            t: 0.0,
            inputs: &inputs,
            speeds: &speeds,
            states: &states,
            memory: &memory,
            reaction: 0.0,
        };
        let decides = match (p.part.is_ground(), p.part.drives(&probe)) {
            (true, _) => Some(Decided::Still),
            (_, Some(_)) => Some(Decided::Driven(i)),
            _ => None,
        };
        if let Some(decides) = decides {
            if found[at[p.joint].0].2.replace(decides).is_some() {
                let why = "is joined to another one that says the speed or temperature too";
                return BlockError::drawn(format!("{} {why}", p.name));
            }
        }
    }
    let nodes = found.into_iter().map(|(size, start, decides)| Decision {
        decided: match decides {
            Some(d) => d,
            None if size > 0.0 => Decided::Store(1.0 / size),
            None => Decided::Sum,
        },
        start: match decides {
            Some(Decided::Still) => 0.0,
            _ => start.unwrap_or(0.0),
        },
    });
    Ok((at, nodes.collect()))
}
