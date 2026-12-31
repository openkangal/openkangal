// SPDX-License-Identifier: AGPL-3.0-or-later
//! Puts blocks and wires into a graph the way a user does: every edit is
//! checked, and none is kept when one is refused.

use crate::artisan::ArtisanEdit;
use crate::artisan_layout_edits::LayoutEdit;
use crate::command::Cx;
use crate::design_loop::LoopEdit;
use crate::graph_source::Sources;
use crate::registry::registry;
use kangal_artisan::{NodeId, PortRef, Value};
use kangal_loop::DesignGraph;

/// A study block with its many ports is about so wide and high.
pub(crate) const COLUMN: f32 = 320.0;
pub(crate) const ROW: f32 = 420.0;

pub(crate) struct Builder<'a> {
    pub graph: DesignGraph,
    pub names: &'a Sources,
}

impl Builder<'_> {
    pub fn edit(&mut self, edit: LoopEdit) -> Result<Option<u32>, String> {
        edit.apply(self.names, registry().graph_blocks(), &mut self.graph)
    }

    pub fn change(&mut self, change: ArtisanEdit) -> Result<Option<u32>, String> {
        self.edit(LoopEdit::Blocks { change })
    }

    pub fn add(&mut self, ty: &str, at: [f32; 2]) -> Result<NodeId, String> {
        let ty = ty.to_owned();
        let made = self.change(ArtisanEdit::AddNode { ty, at: Some(at) })?;
        made.map(NodeId).ok_or_else(|| "no block was made".into())
    }

    pub fn name(&mut self, node: NodeId, name: &str) -> Result<(), String> {
        let name = name.to_owned();
        let change = LayoutEdit::Name { node, name };
        self.change(ArtisanEdit::Layout { change })?;
        Ok(())
    }

    pub fn option(&mut self, node: NodeId, name: &str, value: Value) -> Result<(), String> {
        let name = name.to_owned();
        self.change(ArtisanEdit::SetOption { node, name, value })?;
        Ok(())
    }

    pub fn number(&mut self, node: NodeId, port: &str, v: f64) -> Result<(), String> {
        self.change(ArtisanEdit::SetConstant {
            node,
            port: port.to_owned(),
            values: vec![Value::Number(v)],
        })?;
        Ok(())
    }

    pub fn wire(&mut self, from: (NodeId, &str), to: (NodeId, &str)) -> Result<(), String> {
        let [from, to] = [from, to].map(|(n, p)| PortRef::new(n, p));
        self.change(ArtisanEdit::Connect { from, to })?;
        Ok(())
    }

    /// Where a new row of blocks can begin: below all that are there.
    pub fn below(&self) -> f32 {
        let at = self.graph.blocks.layout.positions.values();
        let lowest = at.map(|p| p[1]).max_by(f32::total_cmp);
        lowest.map_or(0.0, |y| y + ROW)
    }
}

/// Changes the graph of `cx` with `build` as one undo step, or not at all.
pub(crate) fn build(
    cx: &mut Cx,
    build: impl FnOnce(&mut Builder) -> Result<(), String>,
) -> Result<(), &'static str> {
    let own = cx.doc.design_loop().ok_or("err_graph_only")?;
    let mut builder = Builder {
        graph: own.graph.clone(),
        names: &cx.graph,
    };
    if let Err(why) = build(&mut builder) {
        cx.note = Some(("note_graph_refused", why));
        return Err("err_graph_refused");
    }
    let graph = builder.graph;
    cx.doc.checkpoint();
    let own = cx.doc.design_loop_mut().ok_or("err_graph_only")?;
    own.graph = graph;
    Ok(())
}
