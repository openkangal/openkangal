// SPDX-License-Identifier: AGPL-3.0-or-later
//! Apply to Model: shows which dimensions a design changes, and changes them
//! with OK.

use crate::command::{Command, Cx, Field, FieldValue, Flow, Request};
use crate::designs::Setting;
use crate::give::{changes, described, give};
use crate::i18n::Lang;

const DESIGN: &str = "f_graph_design";
const CHANGES: &str = "f_graph_changes";

#[derive(Default)]
pub struct Apply {
    /// Counted from 1, as it is shown.
    design: usize,
    most: usize,
    changes: String,
    refused: Option<&'static str>,
}

impl Apply {
    fn read(&mut self, cx: &Cx) {
        let Some(graph) = cx.doc.design_loop() else {
            return;
        };
        self.most = graph.history.rounds.len();
        self.design = self.design.clamp(1, self.most.max(1));
        let format = cx.options.reading_format();
        match changes(graph, &cx.graph, self.design - 1) {
            Ok(all) => {
                let setting = Setting {
                    graph,
                    sources: &cx.graph,
                    lang: cx.options.language,
                    format: &format,
                };
                let items = setting.items(self.design - 1);
                let changes = described(&all, &cx.graph, &format);
                let parts = [items, changes].into_iter().filter(|t| !t.is_empty());
                self.changes = parts.collect::<Vec<_>>().join("\n");
                self.refused = None;
            }
            Err(why) => {
                self.changes.clear();
                self.refused = Some(why);
            }
        }
    }
}

impl Command for Apply {
    fn id(&self) -> &'static str {
        "graph_apply"
    }

    fn prompt(&self) -> &'static str {
        "prompt_graph_apply"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let graph = cx.doc.design_loop().ok_or("err_graph_only")?;
        let format = cx.options.reading_format();
        let setting = Setting {
            graph,
            sources: &cx.graph,
            lang: cx.options.language,
            format: &format,
        };
        let usual = cx.graph.shown.or_else(|| setting.usual());
        self.design = usual.ok_or("err_graph_no_design")? + 1;
        self.read(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.read(cx);
    }

    fn fields(&self) -> Vec<Field> {
        let field = |key, value| Field { key, value };
        let mut out = vec![field(DESIGN, FieldValue::Count(self.design))];
        out.push(match self.refused {
            Some(why) => field("f_graph_note", FieldValue::Info(why)),
            None => field(CHANGES, FieldValue::Text),
        });
        out
    }

    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        if let (DESIGN, FieldValue::Count(n)) = (key, value) {
            self.design = n;
            self.read(cx);
        }
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        match key {
            CHANGES => self.changes.clone(),
            _ => String::new(),
        }
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(self.refused.map_or(Ok(()), Err))
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        give(cx, self.design - 1)?;
        Ok(Flow::Finish)
    }
}
