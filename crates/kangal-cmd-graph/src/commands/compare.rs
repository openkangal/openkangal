// SPDX-License-Identifier: AGPL-3.0-or-later
//! Compare Designs: the rounds as a table and a chart; the design chosen
//! shows on the wires of the graph, and can be given to the model.

use crate::command::{Chart, Command, Cx, Field, FieldValue, Flow, ListRow, Request};
use crate::designs::Setting;
use crate::give::give;
use crate::i18n::{tr, Lang};
use crate::table::{text_row, Table};
use crate::words;

const ENDED: &str = "f_graph_ended";
const TABLE: &str = "f_graph_table";
const WHY: &str = "f_graph_why";
const SLOPES: &str = "f_graph_slopes";
const APPLY: &str = "f_graph_give";
const SAVE: &str = "f_ana_probes_save";
const SHOW: &str = "f_graph_show";
const ALONG: &str = "f_graph_along";
const CHART: &str = "f_graph_chart";

#[derive(Default)]
pub struct Compare {
    table: Table,
    /// The rows of the best designs a search found.
    best: Vec<usize>,
    chart: Chart,
    /// The columns a chart can show.
    names: Vec<String>,
    row: Option<usize>,
    show: usize,
    /// None: the rounds.
    along: Option<usize>,
    why: String,
    /// How the goals and limits change there, when the search follows it.
    slopes: String,
    ended: String,
    rounds: String,
    name: String,
}

impl Compare {
    fn read(&mut self, cx: &Cx) {
        let Some(graph) = cx.doc.design_loop() else {
            return;
        };
        let format = cx.options.reading_format();
        let setting = Setting {
            graph,
            sources: &cx.graph,
            lang: cx.options.language,
            format: &format,
        };
        self.table = setting.table();
        self.best = setting.best();
        self.names = setting.charted().into_iter().map(|c| c.name).collect();
        self.show = self.show.min(self.names.len().saturating_sub(1));
        self.along = self.along.filter(|i| *i < self.names.len());
        self.chart = setting.chart(self.along, self.show);
        self.row = self.row.filter(|i| *i < self.table.rows.len());
        self.why = self.row.map_or_else(String::new, |i| setting.troubles(i));
        self.slopes = setting.slopes(self.row);
        self.ended = words::ended(graph, &cx.graph, cx.options.language);
        self.rounds = tr(cx.options.language, "graph_col_design").to_owned();
        self.name.clone_from(&cx.doc.state.name);
    }
}

impl Command for Compare {
    fn id(&self) -> &'static str {
        "graph_compare"
    }

    fn prompt(&self) -> &'static str {
        "prompt_graph_compare"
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
        self.row = cx.graph.shown.or_else(|| setting.usual());
        // The first result, else the first variable.
        let variables = graph.graph.graph().nodes.iter();
        self.show = variables.filter(|n| n.ty == kangal_loop::VARIABLE).count();
        self.read(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.read(cx);
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = Vec::new();
        let mut push = |key, value| out.push(Field { key, value });
        push(ENDED, FieldValue::Text);
        let (rows, selected) = (self.table.rows.len(), self.row);
        push(TABLE, FieldValue::List { rows, selected });
        if !self.why.is_empty() {
            push(WHY, FieldValue::Text);
        }
        if !self.slopes.is_empty() {
            push(SLOPES, FieldValue::Text);
        }
        let enabled = self.row.is_some();
        push(APPLY, FieldValue::Button { enabled });
        push(SAVE, FieldValue::Button { enabled: rows > 0 });
        let of = |rows, selected| FieldValue::List { rows, selected };
        push(SHOW, of(self.names.len(), Some(self.show)));
        let along = self.along.map_or(0, |i| i + 1);
        push(ALONG, of(self.names.len() + 1, Some(along)));
        if !self.chart.series.is_empty() {
            push(CHART, FieldValue::Chart);
        }
        out
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        let names = || self.names.iter().cloned().map(text_row);
        match key {
            TABLE => self.table.list(),
            SHOW => names().collect(),
            ALONG => std::iter::once(text_row(self.rounds.clone()))
                .chain(names())
                .collect(),
            _ => Vec::new(),
        }
    }

    fn list_columns(&self, key: &str, _lang: Lang) -> Vec<String> {
        match key {
            TABLE => self.table.heads.clone(),
            _ => Vec::new(),
        }
    }

    fn chart(&self, _key: &str) -> Chart {
        self.chart.clone()
    }

    fn list_sign(&self, key: &str, row: usize) -> Option<crate::command::RowSign> {
        (key == TABLE && self.best.contains(&row)).then_some(crate::command::RowSign::Best)
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        match key {
            TABLE => {
                self.row = row;
                cx.graph.shown = row;
            }
            SHOW => self.show = row.unwrap_or(self.show),
            ALONG => self.along = row.and_then(|i| i.checked_sub(1)),
            _ => return,
        }
        self.read(cx);
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        match key {
            ENDED => self.ended.clone(),
            WHY => self.why.clone(),
            SLOPES => self.slopes.clone(),
            _ => String::new(),
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            APPLY => give(cx, self.row.ok_or("err_graph_no_design")?)?,
            SAVE => cx.file_request = Some(self.table.save(&self.name)),
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn ok(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Ok(Flow::Finish)
    }
}
