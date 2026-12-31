// SPDX-License-Identifier: AGPL-3.0-or-later
//! A graph with feedback wires.

use crate::blocks::{Blocks, Role, HANDED};
use crate::order::{circle, Circle};
use kangal_artisan::exec::is_finite;
use kangal_artisan::{Graph, GraphDoc, GraphError, Node, NodeId, PortRef, Value};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::fmt;

/// A wire that carries the value of the round before.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Feedback {
    pub from: PortRef,
    pub to: PortRef,
    /// The values of the first round.
    pub start: Vec<Value>,
}

/// The graph as it is stored.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DesignGraph {
    #[serde(flatten)]
    pub blocks: GraphDoc,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub feedback: Vec<Feedback>,
}

/// Why two ports were not wired.
#[derive(Clone, Debug, PartialEq)]
pub enum ConnectError {
    /// The wire closes a circle: it can be a feedback wire.
    Circle(Circle),
    Refused(GraphError),
}

impl fmt::Display for ConnectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConnectError::Circle(c) => write!(
                f,
                "{c}; make it a feedback wire, which carries the value of the round before"
            ),
            ConnectError::Refused(e) => e.fmt(f),
        }
    }
}

impl From<GraphError> for ConnectError {
    fn from(e: GraphError) -> ConnectError {
        ConnectError::Refused(e)
    }
}

impl DesignGraph {
    pub fn graph(&self) -> &Graph {
        &self.blocks.graph
    }

    /// The blocks with `role`, in the order of their ids.
    pub(crate) fn with_role<'a>(
        &'a self,
        blocks: &'a Blocks,
        role: Role,
    ) -> impl Iterator<Item = &'a Node> {
        let nodes = self.graph().nodes.iter();
        nodes.filter(move |n| blocks.role(&n.ty) == Some(role))
    }

    /// A circle its wires make within a round, through the design too: such
    /// a graph does not run.
    pub fn circle(&self, blocks: &Blocks) -> Option<Circle> {
        circle(self.graph(), blocks)
    }

    /// Takes out what only the rounds hand to a block: a graph that came from
    /// elsewhere must not say what was computed.
    pub fn drop_handed(&mut self) {
        for n in &mut self.blocks.graph.nodes {
            n.options.retain(|name, _| !name.starts_with(HANDED));
        }
    }

    /// The graph without what [`DesignGraph::drop_handed`] takes out.
    pub(crate) fn as_drawn(&self) -> Cow<'_, DesignGraph> {
        let mut names = self.graph().nodes.iter().flat_map(|n| n.options.keys());
        if !names.any(|name| name.starts_with(HANDED)) {
            return Cow::Borrowed(self);
        }
        let mut out = self.clone();
        out.drop_handed();
        Cow::Owned(out)
    }

    pub fn feedback_into(&self, to: &PortRef) -> Option<&Feedback> {
        self.feedback.iter().find(|f| f.to == *to)
    }

    /// Wires `from` to `to` within the round.
    pub fn connect(
        &mut self,
        blocks: &Blocks,
        from: PortRef,
        to: PortRef,
    ) -> Result<(), ConnectError> {
        if self.feedback_into(&to).is_some() {
            return Err(GraphError(format!("{to} has a feedback wire: take it out first")).into());
        }
        let mut next = self.graph().clone();
        // The ports and types first: a wire that cannot be is no circle.
        self.check_ports(blocks, &from, &to)?;
        let wire = kangal_artisan::Wire {
            from: from.clone(),
            to: to.clone(),
        };
        next.wires.push(wire);
        if let Some(c) = circle(&next, blocks) {
            return Err(ConnectError::Circle(c));
        }
        self.blocks.graph.connect(blocks.registry(), from, to)?;
        Ok(())
    }

    /// Wires `from` to `to` over the rounds: `to` has `start` in the first
    /// one, then what `from` gave in the round before.
    pub fn connect_back(
        &mut self,
        blocks: &Blocks,
        from: PortRef,
        to: PortRef,
        start: Vec<Value>,
    ) -> Result<(), GraphError> {
        self.check_ports(blocks, &from, &to)?;
        if self.feedback_into(&to).is_some() || self.graph().wires.iter().any(|w| w.to == to) {
            return Err(GraphError(format!(
                "{to} is wired already: an input has one feedback wire or ordinary ones"
            )));
        }
        if start.is_empty() {
            return Err(GraphError(format!(
                "{to} needs a value for the first round"
            )));
        }
        if !start.iter().all(is_finite) {
            return Err(GraphError(format!(
                "{to} needs a finite number for the first round"
            )));
        }
        // The same rules as for values typed into the input.
        let mut probe = self.graph().clone();
        probe.set_constant(blocks.registry(), to.node, &to.port, start.clone())?;
        self.feedback.push(Feedback { from, to, start });
        Ok(())
    }

    /// Takes out the feedback wire into `to`.
    pub fn disconnect_back(&mut self, to: &PortRef) -> Result<Feedback, GraphError> {
        let at = self.feedback.iter().position(|f| f.to == *to);
        let at = at.ok_or_else(|| GraphError(format!("{to} has no feedback wire")))?;
        Ok(self.feedback.remove(at))
    }

    /// Removes a block with all its wires.
    pub fn remove_node(&mut self, id: NodeId) -> Result<(), GraphError> {
        self.blocks.graph.remove_node(id)?;
        self.feedback
            .retain(|f| f.from.node != id && f.to.node != id);
        self.blocks.tidy_layout();
        Ok(())
    }

    /// Can `from` be wired to `to`, whatever circle that makes?
    fn check_ports(&self, blocks: &Blocks, from: &PortRef, to: &PortRef) -> Result<(), GraphError> {
        self.check_types(blocks, from, to)?;
        let block = |p: &PortRef| self.graph().node(p.node).map_or("", |n| n.ty.as_str());
        let given = blocks.given(block(from), &from.port);
        let taken = blocks.taken(block(to), &to.port);
        match (given, taken) {
            (Some(given), Some(taken)) if given != taken => Err(GraphError(format!(
                "{from} gives {given}, {to} takes {taken}"
            ))),
            _ => Ok(()),
        }
    }

    fn check_types(&self, blocks: &Blocks, from: &PortRef, to: &PortRef) -> Result<(), GraphError> {
        let mut alone = Graph {
            nodes: self.graph().nodes.clone(),
            ..Graph::default()
        };
        if from.node != to.node {
            return alone.connect(blocks.registry(), from.clone(), to.clone());
        }
        // A block wired to itself is a circle to the engine: a copy of it
        // stands in for its input side.
        let twin = alone.nodes.iter().map(|n| n.id.0).max().unwrap_or(0);
        let twin = NodeId(
            twin.checked_add(1)
                .ok_or(GraphError("no id is left".into()))?,
        );
        let own = alone.node(to.node).cloned();
        let own = own.ok_or_else(|| GraphError(format!("there is no node {}", to.node)))?;
        alone.nodes.push(Node { id: twin, ..own });
        let into = PortRef::new(twin, &to.port);
        alone.connect(blocks.registry(), from.clone(), into)
    }
}
