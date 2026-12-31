// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rounds that were run.

use crate::designs::Designs;
use crate::slopes::RoundSlopes;
use crate::stamps::Stamps;
use crate::task::Tasks;
use crate::world::World;
use kangal_artisan::{NodeId, PortRef, Value};
use serde::{Deserialize, Serialize};

/// A block that gave nothing, and why; no block: the design itself.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Trouble {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node: Option<NodeId>,
    pub why: String,
    /// A limit of time or memory, or a stop: it says nothing of the design.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unfinished: bool,
}

impl Trouble {
    pub(crate) fn new(node: Option<NodeId>, why: impl Into<String>) -> Trouble {
        Trouble {
            node,
            why: why.into(),
            unfinished: false,
        }
    }
}

/// One round.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Round {
    /// The variables with their values.
    pub design: Vec<(NodeId, f64)>,
    /// What the feedback wires carried into it, in their order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fed: Vec<Vec<Value>>,
    /// The numbers, answers and texts the blocks gave; long lists are left
    /// out.
    pub values: Vec<(PortRef, Vec<Value>)>,
    /// Do the conditions hold? Absent: there are none, or one is unknown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub holds: Option<bool>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub troubles: Vec<Trouble>,
    /// It was run once more, for it gave nothing the first time.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub repeated: bool,
    /// How the goals and limits change with the variables, when the search
    /// asked for it.
    #[serde(default, skip_serializing_if = "RoundSlopes::is_empty")]
    pub slopes: RoundSlopes,
}

impl Round {
    /// Marks what only a limit or a stop of `world` ended.
    pub(crate) fn mark_unfinished(&mut self, world: &dyn World) {
        if let Some(why) = world.unfinished() {
            let own = self.troubles.iter_mut().filter(|t| t.why == why);
            own.for_each(|t| t.unfinished = true);
        }
    }

    /// Something went wrong in it, and another try may do: one is made
    /// for any trouble, more only after a limit of time or memory.
    pub(crate) fn may_do(&self) -> bool {
        let is_limit = self.troubles.iter().any(|t| t.unfinished);
        is_limit || !self.repeated
    }

    /// Will the next run of a search try it again?
    pub fn is_open(&self) -> bool {
        self.is_not_computed() && self.may_do()
    }

    /// Does it say nothing of its design?
    pub fn is_not_computed(&self) -> bool {
        self.holds.is_none() && !self.troubles.is_empty()
    }

    /// What `port` gave.
    pub fn value(&self, port: &PortRef) -> Option<&[Value]> {
        let own = self.values.iter().find(|(p, _)| p == port);
        own.map(|(_, v)| v.as_slice())
    }

    /// The single number `port` gave.
    pub fn number(&self, port: &PortRef) -> Option<f64> {
        match self.value(port)? {
            [one] => one.as_number(),
            _ => None,
        }
    }
}

/// Why no further round was run.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum End {
    /// One round was asked for, or there is nothing to repeat.
    Once,
    /// The conditions hold.
    Holds,
    /// The values fed back stay as they are; `holds` as in the last round.
    Settled {
        holds: Option<bool>,
    },
    /// The values are those of an earlier round, counted from 0: the rounds
    /// between them would come again and again.
    Circles {
        with: usize,
    },
    /// Goal Search has nothing better in sight.
    Searched,
    /// The most rounds were run.
    Most,
    /// A block gave nothing to hand back.
    Failed(Trouble),
    Stopped,
}

impl End {
    /// Would the next rounds bring nothing new?
    fn is_final(&self) -> bool {
        matches!(
            self,
            End::Holds | End::Settled { .. } | End::Circles { .. } | End::Searched
        )
    }
}

/// The best a search has found.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Best {
    /// The round, counted from 0 in [`History::series`]; of two goals all
    /// that no other round beats in both.
    pub rounds: Vec<usize>,
    /// False: no round keeps all limits, and this one comes nearest.
    pub allowed: bool,
    /// The best round computed once more on finer meshes; there is one only
    /// when a single goal was searched for, all limits are kept and the world
    /// has finer meshes. It is no design of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finer: Option<Round>,
}

/// How often the slopes of a goal or limit told a search the right way from one
/// design to the next.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Told {
    pub of: PortRef,
    pub right: usize,
    pub count: usize,
    /// Did the search use them in the end?
    pub used: bool,
}

/// The rounds of a graph, kept with it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct History {
    pub rounds: Vec<Round>,
    /// Where the rounds that follow from each other begin: those before were
    /// run by hand with other settings.
    pub first: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub end: Option<End>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub best: Option<Best>,
    /// Of a search that uses slopes, for each goal and limit.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub told: Vec<Told>,
    /// What the feedback wires carry into the next round.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<Vec<Vec<Value>>>,
    /// What the blocks were when the last round was run.
    pub stamps: Stamps,
    pub designs: Designs,
    /// What the blocks the world computes gave, by what it was computed
    /// from.
    #[serde(skip_serializing_if = "Tasks::is_empty")]
    pub tasks: Tasks,
}

impl History {
    /// The rounds that follow from each other.
    pub fn series(&self) -> &[Round] {
        self.rounds.get(self.first..).unwrap_or_default()
    }

    /// Do its parts fit each other? One read from a file may name rounds that
    /// are not there: it is to be dropped, for it can be computed again.
    pub fn is_sound(&self) -> bool {
        let Some(count) = self.rounds.len().checked_sub(self.first) else {
            return false;
        };
        let best = self.best.iter().flat_map(|b| &b.rounds);
        let with = match &self.end {
            Some(End::Circles { with }) => Some(with),
            _ => None,
        };
        best.chain(with).all(|n| *n < count) && (self.next.is_none() || count > 0)
    }

    pub(crate) fn is_final(&self) -> bool {
        self.end.as_ref().is_some_and(End::is_final)
    }
}
