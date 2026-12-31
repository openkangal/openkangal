// SPDX-License-Identifier: AGPL-3.0-or-later
//! Run and Run Once: no questions, a long operation; the status bar says
//! how it ended.

use crate::command::{Command, Cx, Flow, Request};
use crate::words;
use kangal_loop::How;

pub struct Run(pub How);

impl Command for Run {
    fn id(&self) -> &'static str {
        match self.0 {
            How::All => "graph_run",
            How::Once => "graph_run_once",
        }
    }

    fn prompt(&self) -> &'static str {
        "prompt_graph_run"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: false,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.doc.design_loop().ok_or("err_graph_only")?;
        match crate::run::run(cx, self.0) {
            Ok(_) => {
                let own = cx.doc.design_loop().ok_or("err_graph_only")?;
                let ended = words::ended(own, &cx.graph, cx.options.language);
                cx.note = Some(("note_graph_ended", ended));
                Ok(Flow::Finish)
            }
            Err(why) => {
                cx.note = Some(("note_graph_refused", why));
                Err("err_graph_refused")
            }
        }
    }
}
