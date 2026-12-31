// SPDX-License-Identifier: AGPL-3.0-or-later
//! Clear Rounds: the graph forgets its rounds and the designs it computed;
//! blocks, wires and the model stay.

use crate::command::{Command, Cx, Flow, Request};
use crate::design_loop::Same;
use kangal_loop::{History, Runner};

pub struct Clear;

impl Command for Clear {
    fn id(&self) -> &'static str {
        "graph_clear"
    }

    fn prompt(&self) -> &'static str {
        "prompt_graph_clear"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: false,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let own = cx.doc.design_loop().ok_or("err_graph_only")?;
        let count = own.history.rounds.len();
        cx.doc.checkpoint();
        let own = cx.doc.design_loop_mut().ok_or("err_graph_only")?;
        own.history = History::default();
        own.same = Same::default();
        cx.graph.runner = Runner::new();
        cx.graph.shown = None;
        cx.note = Some(("note_graph_cleared", count.to_string()));
        Ok(Flow::Finish)
    }
}
