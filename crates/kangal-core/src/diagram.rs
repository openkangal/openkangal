// SPDX-License-Identifier: AGPL-3.0-or-later
//! The session's side of a block diagram (docs/design/block-diagrams.md):
//! the drawing of a study, which stands in the canvas when it is open. Each
//! edit is one undo step and one journal step, as every front end reports
//! them. It is computed with its study.

use crate::analysis::{ItemId, Study};
use crate::artisan::{ArtisanEdit, Fragment};
use crate::artisan_host::Host;
use crate::artisan_report::{GraphReport, NodeReport};
use crate::journal::Step;
use crate::session::Session;
use crate::study_map::Page;
use kangal_artisan::{GraphDoc, Node, NodeId, NodeState, PortRef, Registry, Value};
use kangal_blocks::palette;
use std::sync::OnceLock;

pub use kangal_blocks::palette::{registry, LONG_TEXT, LOOK, MARK, PACKED};

const ONLY: &str = "no study here is drawn with blocks: add Blocks over Time first";

struct InStudy;

impl Host for InStudy {
    fn registry(&self) -> &Registry {
        registry()
    }

    fn set_option(
        &self,
        g: &mut GraphDoc,
        node: NodeId,
        name: &str,
        value: &Value,
    ) -> Result<Option<u32>, String> {
        let set = (g.graph).set_option(registry(), node, name, value.clone());
        set.map(|()| None).map_err(|e| e.0)
    }

    fn clusters(&self) -> Result<(), String> {
        Err("a block diagram has no clusters: use a group".into())
    }
}

/// Changes `drawn`; a refused edit leaves it as it was. Gives the id of a
/// block it made.
fn apply(edit: &ArtisanEdit, drawn: &mut GraphDoc) -> Result<Option<u32>, String> {
    let mut next = drawn.clone();
    let made = match edit {
        // Wires go round here, which a graph that is computed once refuses.
        ArtisanEdit::Connect { from, to } => {
            palette::connect(&mut next.graph, from.clone(), to.clone())?;
            None
        }
        ArtisanEdit::Paste { fragment, offset } => paste(&mut next, fragment, *offset)?,
        ArtisanEdit::Publish { .. } | ArtisanEdit::Unpublish { .. } => {
            return Err("a block diagram publishes nothing: put in a Look At block".into());
        }
        edit => edit.apply_in(&InStudy, &mut next)?,
    };
    *drawn = next;
    Ok(made)
}

fn paste(to: &mut GraphDoc, of: &Fragment, offset: [f32; 2]) -> Result<Option<u32>, String> {
    let blocks = Fragment {
        wires: Vec::new(),
        ..of.clone()
    };
    let before = to.graph.nodes.len();
    let edit = ArtisanEdit::Paste {
        fragment: blocks,
        offset,
    };
    let made = edit.apply_in(&InStudy, to)?;
    // They stand behind the others in the order of the copy.
    let new: Vec<NodeId> = to.graph.nodes[before..].iter().map(|n| n.id).collect();
    let copy = |p: &PortRef| {
        let at = of.nodes.iter().position(|n| n.id == p.node);
        let id = at.and_then(|i| new.get(i)).copied();
        id.map(|id| PortRef::new(id, &p.port))
            .ok_or("a copied wire runs to a node outside the copy")
    };
    for w in &of.wires {
        palette::connect(&mut to.graph, copy(&w.from)?, copy(&w.to)?)?;
    }
    Ok(made)
}

impl Session {
    fn drawn_study(&self, id: ItemId) -> Option<&Study> {
        let study = self.cx.doc.analysis()?.study(id)?;
        study.kind.is_drawn().then_some(study)
    }

    /// The study whose diagram stands in the canvas.
    pub fn open_diagram(&self) -> Option<ItemId> {
        let id = self.cx.analysis.drawing?;
        self.drawn_study(id).map(|s| s.id)
    }

    /// The study whose diagram edits go to: the open one, else the current
    /// one.
    pub fn diagram_study(&self) -> Option<ItemId> {
        let own = || self.drawn_study(self.current_study()?).map(|s| s.id);
        self.open_diagram().or_else(own)
    }

    /// Is there a diagram to edit?
    pub fn has_diagram(&self) -> bool {
        self.diagram_study().is_some()
    }

    /// The name of the study and its diagram; an empty one: nothing is drawn
    /// yet.
    pub fn diagram(&self) -> Result<(&str, &GraphDoc), String> {
        static EMPTY: OnceLock<GraphDoc> = OnceLock::new();
        let id = self.diagram_study().ok_or(ONLY)?;
        let study = self.drawn_study(id).ok_or(ONLY)?;
        let own = study.diagram.as_ref();
        let own = own.unwrap_or_else(|| EMPTY.get_or_init(GraphDoc::default));
        Ok((&study.name, own))
    }

    /// The diagram of the current study comes into the canvas. False: it has
    /// none.
    pub(crate) fn draw_blocks(&mut self) -> bool {
        let Some(id) = self.diagram_study() else {
            return false;
        };
        self.cancel();
        self.cx.analysis.drawing = Some(id);
        self.cx.analysis.page = Page::Study;
        true
    }

    pub(crate) fn leave_blocks(&mut self) {
        self.cx.analysis.drawing = None;
    }

    /// What each block still lacks.
    pub fn diagram_report(&self) -> GraphReport {
        let Ok((_, drawn)) = self.diagram() else {
            return GraphReport::default();
        };
        let graph = &drawn.graph;
        let report = |n: &Node| NodeReport {
            node: n.id,
            state: state(palette::lacks(graph, n), n),
            outputs: Vec::new(),
            cached: false,
            millis: None,
            took: None,
            listing: Vec::new(),
            label: None,
            caption: None,
            course: None,
            typed: Vec::new(),
            hints: Vec::new(),
        };
        GraphReport {
            nodes: graph.nodes.iter().map(report).collect(),
            ..GraphReport::default()
        }
    }

    /// Changes the diagram: one undo step. Gives the id of a block it made; a
    /// refused edit changes nothing and says why.
    pub fn diagram_edit(&mut self, edit: &ArtisanEdit) -> Result<Option<u32>, String> {
        let study = self.diagram_study().ok_or(ONLY)?;
        self.edit_diagram_of(study, edit)
    }

    pub(crate) fn edit_diagram_of(
        &mut self,
        study: ItemId,
        edit: &ArtisanEdit,
    ) -> Result<Option<u32>, String> {
        let step = || Step::Diagram {
            study,
            edit: edit.clone(),
        };
        let rec = self.rec(|_| Some(step()));
        let out = self.change_diagram(study, edit);
        if out.is_err() {
            rec.discard();
        }
        out
    }

    fn change_diagram(&mut self, id: ItemId, edit: &ArtisanEdit) -> Result<Option<u32>, String> {
        if let Some(why) = self.cx.read_only {
            return Err(crate::i18n::tr(self.lang, why).to_owned());
        }
        let old = &self.drawn_study(id).ok_or(ONLY)?.diagram;
        let mut next = old.clone().unwrap_or_default();
        let made = apply(edit, &mut next)?;
        let next = Some(next);
        if *old == next {
            return Ok(made);
        }
        self.cx.doc.checkpoint();
        let own = self.cx.doc.analysis_mut();
        if let Some(study) = own.and_then(|a| a.study_mut(id)) {
            study.diagram = next;
        }
        self.refresh();
        Ok(made)
    }
}

fn state(lacks: Vec<&str>, node: &Node) -> NodeState {
    if registry().get(&node.ty).is_none() {
        return NodeState::Error("this version has no such block".into());
    }
    match lacks.is_empty() {
        true => NodeState::Ok,
        false => {
            let all = lacks.join(", ");
            NodeState::Warning(vec![format!("no wire and no number at: {all}")])
        }
    }
}

#[cfg(test)]
#[path = "diagram_tests.rs"]
mod tests;
