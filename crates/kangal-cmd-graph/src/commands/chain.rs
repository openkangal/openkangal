// SPDX-License-Identifier: AGPL-3.0-or-later
//! Insert Chain: the studies of an analysis as wired blocks, or one of the
//! templates, below the blocks that are there. One undo step.

use crate::builder;
use crate::chain::whole;
use crate::command::{Command, Cx, Field, FieldValue, Flow, ListRow, Request};
use crate::i18n::{tr, Lang};
use crate::table::text_row;
use crate::templates;

const LIST: &str = "f_graph_chains";
const ABOUT: &str = "f_graph_chain_about";

#[derive(Default)]
pub struct Chain {
    /// The analyses of the graph: id and name.
    analyses: Vec<(String, String)>,
    lang: Lang,
    row: usize,
}

impl Chain {
    fn template(&self) -> Option<&'static templates::Template> {
        let i = self.row.checked_sub(self.analyses.len())?;
        templates::ALL.get(i).copied()
    }
}

impl Command for Chain {
    fn id(&self) -> &'static str {
        "graph_chain"
    }

    fn prompt(&self) -> &'static str {
        "prompt_graph_chain"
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
        self.sync(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.lang = cx.options.language;
        let named = cx.graph.named.iter();
        let known: Vec<_> = named
            .map(|n| (n.id().to_owned(), n.name().to_owned()))
            .collect();
        if known.len() != self.analyses.len() {
            self.row = 0;
        }
        self.analyses = known;
    }

    fn fields(&self) -> Vec<Field> {
        let list = FieldValue::List {
            rows: self.analyses.len() + templates::ALL.len(),
            selected: Some(self.row),
        };
        vec![
            Field {
                key: LIST,
                value: list,
            },
            Field {
                key: ABOUT,
                value: FieldValue::Text,
            },
        ]
    }

    fn rows(&self, _key: &str) -> Vec<ListRow> {
        let of =
            |(_, name): &(String, String)| tr(self.lang, "graph_chain_of").replacen("{}", name, 1);
        let own = self.analyses.iter().map(of);
        let more = templates::ALL.iter();
        own.chain(more.map(|t| tr(self.lang, t.name).to_owned()))
            .map(text_row)
            .collect()
    }

    fn select_row(&mut self, _cx: &mut Cx, _key: &str, row: Option<usize>) {
        if let Some(row) = row {
            self.row = row;
        }
    }

    fn text(&self, _key: &str, lang: Lang) -> String {
        let about = self.template().map_or("graph_chain_of_about", |t| t.about);
        tr(lang, about).to_owned()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let own = self.analyses.get(self.row).cloned();
        let template = self.template();
        builder::build(cx, |b| match (own, template) {
            (Some((id, _)), _) => {
                let names = b.names;
                let named = names.named(&id).ok_or("the analysis is not open")?;
                whole::add(b, named)
            }
            (None, Some(t)) => t.insert(b),
            (None, None) => Err("nothing is chosen".into()),
        })?;
        Ok(Flow::Finish)
    }
}
