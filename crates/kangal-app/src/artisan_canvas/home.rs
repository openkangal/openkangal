// SPDX-License-Identifier: AGPL-3.0-or-later
//! Whose graph the canvas shows: that of an Artisan feature of a part, a
//! design graph, which is a document of its own
//! (docs/design/design-loop.md), or the block diagram of a study
//! (docs/design/block-diagrams.md). Everything that differs between them is
//! asked here.

use super::*;
use kangal_core::analysis::ItemId;
use kangal_core::artisan::engine::hash::Fnv;
use kangal_core::artisan::engine::node::NodeDef;
use kangal_core::artisan::engine::{Node, Registry};
use kangal_core::design_loop::{engine::Feedback, LoopEdit};
use kangal_core::diagram;
use kangal_core::registry::registry;
use std::borrow::Cow;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Home {
    Part(FeatureId),
    /// The document in front, by a number made of its id.
    Design(u64),
    /// The study of the analysis in front whose blocks are drawn.
    Diagram(ItemId),
}

/// The type of `node` with the ports this block has, in whichever kind of
/// graph it is.
pub(super) fn block(node: &Node) -> Option<Cow<'static, NodeDef>> {
    let own = registry().graph_blocks().registry();
    kangal_core::artisan::registry()
        .of(node)
        .or_else(|| own.of(node))
        .or_else(|| diagram::registry().of(node))
}

/// A graph as it is drawn, and what its values are of.
pub(super) struct Shown<'a> {
    pub graph: &'a GraphDoc,
    pub feedback: Vec<Feedback>,
    pub results: Seen,
}

/// What a report was made of, beside the blocks and wires.
#[derive(Clone, Debug)]
pub(super) enum Seen {
    Part(Arc<Results>),
    /// The rounds, the one shown, and the state of the documents named.
    Design(kangal_core::design_loop::DesignLoop, Option<usize>, u64),
    /// Nothing but its blocks and wires.
    Diagram,
}

impl PartialEq for Seen {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Seen::Part(a), Seen::Part(b)) => Arc::ptr_eq(a, b),
            (Seen::Design(a, i, r), Seen::Design(b, k, s)) => (i, r) == (k, s) && a == b,
            (Seen::Diagram, Seen::Diagram) => true,
            _ => false,
        }
    }
}

impl Home {
    /// The design graph in front, or the diagram that is open there.
    pub(super) fn in_front(session: &Session) -> Option<Home> {
        if let Some(study) = session.open_diagram() {
            return Some(Home::Diagram(study));
        }
        session.is_design_graph().then(|| {
            let mut h = Fnv::new();
            h.str(&session.cx.doc.meta.id);
            Home::Design(h.finish())
        })
    }

    /// Is it computed only when it is asked for, and no feature of a part?
    pub(super) fn is_design(self) -> bool {
        matches!(self, Home::Design(_) | Home::Diagram(_))
    }

    pub(super) fn feature(self) -> Option<FeatureId> {
        match self {
            Home::Part(id) => Some(id),
            Home::Design(_) | Home::Diagram(_) => None,
        }
    }

    /// Is it still there and in front?
    pub(super) fn is_there(self, session: &Session) -> bool {
        match self {
            Home::Part(id) => session.artisan(id).is_ok(),
            _ => Home::in_front(session) == Some(self),
        }
    }

    /// The blocks it may have.
    pub(super) fn registry(self) -> &'static Registry {
        match self {
            Home::Part(_) => kangal_core::artisan::registry(),
            Home::Design(_) => registry().graph_blocks().registry(),
            Home::Diagram(_) => diagram::registry(),
        }
    }

    pub(super) fn name(self, session: &Session) -> &str {
        let doc = &session.cx.doc;
        match self {
            Home::Part(id) => doc.feature(id).map_or("", |f| f.name.as_str()),
            Home::Design(_) => &doc.state.name,
            Home::Diagram(_) => session.diagram().map_or("", |d| d.0),
        }
    }

    pub(super) fn shown(self, session: &Session) -> Option<Shown<'_>> {
        match self {
            Home::Part(id) => {
                let a = session.artisan(id).ok()?;
                Some(Shown {
                    graph: &a.graph,
                    feedback: Vec::new(),
                    results: Seen::Part(a.results.clone()),
                })
            }
            Home::Design(_) => {
                let own = session.design_graph().ok()?;
                let sources = &session.cx.graph;
                Some(Shown {
                    graph: &own.graph.blocks,
                    feedback: own.graph.feedback.clone(),
                    results: Seen::Design(own.clone(), sources.shown, sources.revision),
                })
            }
            Home::Diagram(_) => Some(Shown {
                graph: session.diagram().ok()?.1,
                feedback: Vec::new(),
                results: Seen::Diagram,
            }),
        }
    }

    /// How the blocks inside the clusters `path` went.
    pub(super) fn report(self, session: &Session, path: &[NodeId]) -> GraphReport {
        match self {
            Home::Part(id) => {
                let report = session.artisan_report_in(id, path, false);
                report.unwrap_or_default()
            }
            Home::Design(_) => session.design_graph_report(),
            Home::Diagram(_) => session.diagram_report(),
        }
    }

    /// Reports an edit. A design graph is computed only when it is run.
    pub(super) fn edit(
        self,
        session: &mut Session,
        e: &ArtisanEdit,
    ) -> Result<Option<u32>, String> {
        match self {
            Home::Part(id) => session.artisan_edit_deferred(id, e),
            Home::Design(_) => {
                let edit = design_edit(session, e);
                session.graph_edit(&edit)
            }
            Home::Diagram(_) => session.diagram_edit(e),
        }
    }
}

/// `e` for a design graph: a wire taken out may be a feedback wire.
fn design_edit(session: &Session, e: &ArtisanEdit) -> LoopEdit {
    if let (ArtisanEdit::Disconnect { from, to }, Ok(own)) = (e, session.design_graph()) {
        if own.graph.feedback_into(to).is_some_and(|f| f.from == *from) {
            return LoopEdit::DisconnectBack { to: to.clone() };
        }
    }
    LoopEdit::Blocks { change: e.clone() }
}
