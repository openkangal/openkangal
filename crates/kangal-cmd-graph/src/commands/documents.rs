// SPDX-License-Identifier: AGPL-3.0-or-later
//! Analyses of the Graph: which open analyses, and through them which
//! designs, its blocks can name.

use crate::command::{Command, Cx, Field, FieldValue, Flow, ListRow, Request};
use crate::product::Link;
use crate::table::text_row;

const LIST: &str = "f_graph_documents";

#[derive(Default)]
pub struct Documents {
    /// The open ones, and those named that are not open.
    all: Vec<Link>,
    /// The ids of those the graph is to name.
    named: Vec<String>,
    last: Option<usize>,
}

impl Documents {
    fn read(&mut self, cx: &Cx) {
        let named = cx.doc.shown_links().iter();
        self.all.clone_from(&cx.graph.open);
        let closed = named.filter(|l| cx.graph.open.iter().all(|o| o.id != l.id));
        self.all.extend(closed.cloned());
    }
}

impl Command for Documents {
    fn id(&self) -> &'static str {
        "graph_documents"
    }

    fn prompt(&self) -> &'static str {
        "prompt_graph_documents"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.doc.design_loop().ok_or("err_graph_only")?;
        self.named = cx.doc.shown_links().iter().map(|l| l.id.clone()).collect();
        self.read(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.read(cx);
    }

    fn fields(&self) -> Vec<Field> {
        let (rows, selected) = (self.all.len(), self.last);
        let field = |key, value| Field { key, value };
        vec![match rows {
            0 => field("f_graph_note", FieldValue::Info("graph_no_analysis")),
            _ => field(LIST, FieldValue::List { rows, selected }),
        }]
    }

    fn rows(&self, _key: &str) -> Vec<ListRow> {
        let names = self.all.iter().map(|l| l.name.clone());
        names.map(text_row).collect()
    }

    fn list_sign(&self, _key: &str, row: usize) -> Option<crate::command::RowSign> {
        let link = self.all.get(row)?;
        (self.named.contains(&link.id)).then_some(crate::command::RowSign::Chosen)
    }

    fn select_row(&mut self, _cx: &mut Cx, _key: &str, row: Option<usize>) {
        let Some(link) = row.and_then(|i| self.all.get(i)) else {
            return;
        };
        self.last = row;
        match self.named.iter().position(|n| *n == link.id) {
            Some(i) => {
                self.named.remove(i);
            }
            None => self.named.push(link.id.clone()),
        }
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let named = self.all.iter().filter(|l| self.named.contains(&l.id));
        let named: Vec<Link> = named.cloned().collect();
        if cx.doc.shown_links() != named {
            cx.doc.checkpoint();
            let own = cx.doc.design_loop_mut().ok_or("err_graph_only")?;
            own.documents = named;
        }
        Ok(Flow::Finish)
    }
}
