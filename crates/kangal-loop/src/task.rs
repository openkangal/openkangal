// SPDX-License-Identifier: AGPL-3.0-or-later
//! Blocks the world computes from what is wired into them
//! (docs/design/design-loop.md, "Chains"): a study that takes the result of
//! another one. What they gave is kept by what it was computed from, so
//! that only what is out of date is computed again.

use crate::blocks::{output_name, FAILED};
use crate::world::{Ask, Setting, World};
use kangal_artisan::exec::is_finite;
use kangal_artisan::hash::Fnv;
use kangal_artisan::{Call, Handle, Node, Path, Tree, Value};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// What a block of the world is to compute.
#[derive(Clone, Debug, PartialEq)]
pub struct Task {
    pub ask: Ask,
    /// What is wired or typed into its inputs, by their names; an input
    /// without anything is left out.
    pub inputs: BTreeMap<String, Vec<Value>>,
    /// The same only for the same question about the same documents. The
    /// results the world keeps of it have it as [`Handle::stamp`].
    pub key: u64,
}

/// What came out, by the names of the outputs: lists of values, one for each
/// branch.
pub type Outputs = BTreeMap<String, Vec<Vec<Value>>>;

/// Why a task has no outputs, in words.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Refusal {
    /// There is no such design: every block of it fails.
    Design(String),
    /// The design is there; this block alone fails, and what it leads to.
    Task(String),
}

impl Task {
    /// For `node` with `inputs`, in the design of `settings`.
    pub(crate) fn of(
        node: &Node,
        inputs: BTreeMap<String, Vec<Value>>,
        settings: &[Setting],
        world: &dyn World,
    ) -> Task {
        let ask = Ask {
            block: node.ty.clone(),
            options: node.options.clone(),
        };
        let mut h = Fnv::new();
        h.u64(world.stamp_of(settings, &ask));
        h.str(&ask.block);
        for (name, v) in &ask.options {
            h.str(name);
            v.hash(&mut h);
        }
        for (port, values) in &inputs {
            h.str(port);
            h.u64(values.len() as u64);
            values.iter().for_each(|v| v.hash(&mut h));
        }
        Task {
            ask,
            inputs,
            key: h.finish(),
        }
    }

    /// The results of other tasks that go into it.
    pub fn handles(&self) -> impl Iterator<Item = &Handle> {
        self.inputs.values().flatten().filter_map(|v| match v {
            Value::Handle(h) => Some(h),
            _ => None,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Kept {
    key: u64,
    made: Result<Outputs, Refusal>,
}

/// So many tasks are kept; the oldest go first.
const MOST: usize = 400;

/// The tasks computed so far.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Tasks(Vec<Kept>);

impl Tasks {
    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub(crate) fn get(&self, key: u64) -> Option<&Result<Outputs, Refusal>> {
        self.0.iter().find(|k| k.key == key).map(|k| &k.made)
    }

    /// What a task gave, or why it gave nothing.
    pub(crate) fn add(&mut self, key: u64, made: Result<Outputs, Refusal>) {
        let made = made.and_then(finite);
        self.0.retain(|k| k.key != key);
        self.0.push(Kept { key, made });
        let over = self.0.len().saturating_sub(MOST);
        self.0.drain(..over);
    }

    /// Forgets what failed, to try it again.
    pub(crate) fn forget_failures(&mut self) {
        self.0.retain(|k| k.made.is_ok());
    }
}

/// A block with an output that is no finite number has failed: nothing can be
/// computed from it, and a file cannot hold it.
fn finite(outputs: Outputs) -> Result<Outputs, Refusal> {
    let wrong = outputs.iter().find_map(|(name, branches)| {
        let v = branches.iter().flatten().find(|v| !is_finite(v))?;
        Some(format!("the result '{name}', {v}, is no finite number"))
    });
    match wrong {
        Some(why) => Err(Refusal::Task(why)),
        None => Ok(outputs),
    }
}

/// The options that hand `outputs` to a block with the outputs `ports`: how
/// many branches each has, how many values each branch, then the values.
pub(crate) fn handed_over(node: &mut Node, ports: &[&str], outputs: &Outputs) {
    let mut give = |place: &[usize], v: Value| {
        node.options.insert(output_name(place), v);
    };
    let count = |n: usize| Value::Integer(i64::try_from(n).unwrap_or(i64::MAX));
    for (p, port) in ports.iter().enumerate() {
        let Some(branches) = outputs.get(*port) else {
            continue;
        };
        give(&[p], count(branches.len()));
        for (b, values) in branches.iter().enumerate() {
            give(&[p, b], count(values.len()));
            for (i, v) in values.iter().enumerate() {
                give(&[p, b, i], v.clone());
            }
        }
    }
}

/// Runs a block the world computes: puts what the world gave on its
/// outputs.
pub fn give_outputs(c: &mut Call) -> Result<(), String> {
    if let Some(why) = c.handed(FAILED) {
        return Err(why.to_string());
    }
    let count = |c: &Call, place: &[usize]| match c.handed(&output_name(place)) {
        Some(Value::Integer(n)) => usize::try_from(n).ok(),
        _ => None,
    };
    let mut any = false;
    for p in 0..c.output_count() {
        let Some(branches) = count(c, &[p]) else {
            continue;
        };
        any = true;
        let mut tree = Tree::new();
        for b in 0..branches {
            let of = |i| c.handed(&output_name(&[p, b, i]));
            let values: Vec<Value> = (0..count(c, &[p, b]).unwrap_or(0)).filter_map(of).collect();
            let branch = u32::try_from(b).map_err(|_| "too many branches")?;
            tree.append(Path::new(&[branch]), values);
        }
        c.set_tree(p, tree);
    }
    match any {
        true => Ok(()),
        false => Err("not computed yet".into()),
    }
}
