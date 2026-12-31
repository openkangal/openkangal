// SPDX-License-Identifier: AGPL-3.0-or-later
//! Values at Points (docs/design/analysis-results-kept.md, "Values at
//! points"): points clicked on the part or typed, with the value at each,
//! kept in the tree and read again after every Compute.

use super::chosen::{Chosen, NAME};
use crate::analysis::{KeptResult, PointValues};
use crate::command::{
    Command, Cx, Field, FieldValue, Flow, ListRow, Overlay, Request, SelFilter, SelItem,
};
use crate::i18n::Lang;
use crate::reading::points;
use crate::table::Table;
use glam::DVec3;

const TABLE: &str = "f_ana_points";
const TYPED: [&str; 3] = ["f_ana_read_x", "f_ana_read_y", "f_ana_read_z"];

#[derive(Default)]
pub struct Points {
    chosen: Chosen,
    at: Vec<[f64; 3]>,
    /// The row the buttons and the coordinates act on.
    row: Option<usize>,
    /// The coordinates of a point to add while no row is chosen.
    typed: [f64; 3],
    table: Table,
}

impl Points {
    fn kept(&self) -> PointValues {
        PointValues {
            shown: self.chosen.shown,
            step: self.chosen.step,
            at: self.at.clone(),
            system: self.chosen.system,
        }
    }

    fn update(&mut self) {
        let solved = self.chosen.solved.as_ref();
        let read = solved.and_then(|s| points(s, &self.kept(), &self.chosen.words()));
        self.table = read.unwrap_or_default();
        self.row = self.row.filter(|r| *r < self.at.len());
    }

    /// The point the coordinates are of.
    fn place(&self) -> [f64; 3] {
        self.row.map_or(self.typed, |r| self.at[r])
    }
}

impl Command for Points {
    fn id(&self) -> &'static str {
        "ana_points"
    }

    fn prompt(&self) -> &'static str {
        "prompt_ana_points"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Geometry),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if let Some(KeptResult::Points(kept)) = self.chosen.begin(cx)? {
            (self.chosen.shown, self.chosen.step) = (kept.shown, kept.step);
            self.chosen.system = kept.system;
            self.at = kept.at;
        }
        self.update();
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.chosen.read(cx);
        self.update();
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = Vec::new();
        self.chosen.push_rows(&mut out);
        let mut push = |key, value| out.push(Field { key, value });
        if self.chosen.solved.is_none() {
            push("f_ana_status", FieldValue::Info("err_ana_no_result"));
            return out;
        }
        if !self.table.rows.is_empty() {
            push(
                TABLE,
                FieldValue::List {
                    rows: self.table.rows.len(),
                    selected: self.row,
                },
            );
        } else if !self.at.is_empty() {
            push("f_ana_note", FieldValue::Info("ana_note_no_picture"));
        }
        for (key, v) in TYPED.into_iter().zip(self.place()) {
            push(key, FieldValue::Length(v));
        }
        let on = |enabled| FieldValue::Button { enabled };
        push("f_ana_point_add", on(self.row.is_none()));
        push("f_ana_point_remove", on(self.row.is_some()));
        push("f_ana_probes_save", on(!self.table.rows.is_empty()));
        out
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        if key == TABLE {
            self.table.list()
        } else {
            self.chosen.rows(key)
        }
    }

    fn list_columns(&self, key: &str, _lang: Lang) -> Vec<String> {
        if key == TABLE {
            self.table.heads.clone()
        } else {
            Vec::new()
        }
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        if key == TABLE {
            // A second click lets the row go.
            self.row = row.filter(|r| self.row != Some(*r) && *r < self.at.len());
        } else if self.chosen.select(cx, key, row) {
            self.update();
        }
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        let typed = TYPED.iter().position(|k| *k == key);
        if let (Some(i), FieldValue::Length(v)) = (typed, value) {
            if v.is_finite() {
                match self.row {
                    Some(r) => self.at[r][i] = v,
                    None => self.typed[i] = v,
                }
            }
        } else if !self.chosen.set(key, value) {
            return;
        }
        self.update();
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match (key, self.row) {
            ("f_ana_point_add", _) => self.at.push(self.typed),
            ("f_ana_point_remove", Some(r)) => {
                self.at.remove(r);
                self.row = None;
            }
            ("f_ana_probes_save", _) => {
                cx.file_request = Some(self.table.save("values at points"));
            }
            _ => {}
        }
        self.update();
        Ok(Flow::Continue)
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let (SelItem::Sub { .. }, Some(at)) = (item, cx.pick_at) {
            self.at.push(at.to_array());
            self.row = None;
            self.update();
        }
        Flow::Continue
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        if key == NAME {
            self.chosen.name()
        } else {
            String::new()
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if key == NAME {
            self.chosen.set_name(text)?;
        }
        Ok(())
    }

    fn overlay(&self) -> Overlay {
        let places: Vec<DVec3> = self.at.iter().map(|p| DVec3::from(*p)).collect();
        let values = self.table.rows.iter().map(|r| r[1].shown());
        let labels = values.enumerate().map(|(i, v)| format!("{}: {v}", i + 1));
        Overlay {
            labels: places.iter().copied().zip(labels).collect(),
            points: places,
            ..Overlay::default()
        }
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(if self.at.is_empty() {
            Err("prompt_ana_points")
        } else {
            Ok(())
        })
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.ok_ready().unwrap_or(Ok(()))?;
        self.chosen.keep(cx, KeptResult::Points(self.kept()))?;
        Ok(Flow::Finish)
    }
}
