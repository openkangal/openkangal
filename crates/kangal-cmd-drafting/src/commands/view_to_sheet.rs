// SPDX-License-Identifier: AGPL-3.0-or-later
//! View to Sheet (`drw_view_to_sheet`, docs/design/drawing-parts.md, "Another
//! sheet"): puts a view, or a copy of it, on another sheet with all that
//! belongs to it.

use super::dim_rows::flag;
use crate::command::{
    Command, Cx, Field, FieldValue, Flow, ListRow, Pick, Request, SelFilter, SelItem,
};
use crate::drawing::{self, ItemId};

const SHEETS: &str = "f_drw_to_sheet";
const COPY: &str = "f_drw_to_copy";
const FAMILY: &str = "f_drw_to_family";

#[derive(Default)]
pub struct ViewToSheet {
    view: Option<ItemId>,
    /// The other sheets.
    sheets: Vec<(ItemId, String)>,
    /// One of them; `None`: a new one.
    to: Option<ItemId>,
    copy: bool,
    alone: bool,
}

impl ViewToSheet {
    fn take(&mut self, cx: &Cx, id: ItemId) {
        let Some((d, (sheet, _))) = cx.doc.drawing().and_then(|d| Some((d, d.view(id)?))) else {
            return;
        };
        self.view = Some(id);
        let others = d.sheets.iter().filter(|s| s.id != sheet.id);
        self.sheets = others.map(|s| (s.id, s.name.clone())).collect();
        if !self.sheets.iter().any(|s| Some(s.0) == self.to) {
            self.to = self.sheets.first().map(|s| s.0);
        }
    }

    fn chosen(&self) -> usize {
        let at = self.sheets.iter().position(|s| Some(s.0) == self.to);
        at.unwrap_or(self.sheets.len())
    }
}

impl Command for ViewToSheet {
    fn id(&self) -> &'static str {
        "drw_view_to_sheet"
    }

    fn prompt(&self) -> &'static str {
        match self.view {
            None => "prompt_drw_pick_view",
            Some(_) => "prompt_drw_to_sheet",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::DrawingView),
            point: false,
            dialog: true,
        }
    }

    fn held(&self) -> Vec<SelItem> {
        let held = self.view.map(|id| SelItem::Feature(drawing::item(id)));
        held.into_iter().collect()
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = vec![Field {
            key: "f_drw_view",
            value: FieldValue::Slot {
                filled: self.view.map(|id| Pick::Feature(drawing::item(id))),
                active: true,
            },
        }];
        if self.view.is_some() {
            out.push(Field {
                key: SHEETS,
                value: FieldValue::List {
                    rows: self.sheets.len() + 1,
                    selected: Some(self.chosen()),
                },
            });
            out.push(flag(COPY, self.copy));
            out.push(flag(FAMILY, !self.alone));
        }
        out
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_drw_view", FieldValue::Slot { filled: None, .. }) => self.view = None,
            (SHEETS, FieldValue::List { selected, .. }) => {
                self.to = selected.and_then(|i| self.sheets.get(i)).map(|s| s.0);
            }
            (COPY, FieldValue::Bool(b)) => self.copy = b,
            (FAMILY, FieldValue::Bool(b)) => self.alone = !b,
            _ => {}
        }
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        if key != SHEETS {
            return Vec::new();
        }
        let new = ListRow {
            key: "drw_to_new_sheet",
            items: Vec::new(),
            text: None,
        };
        let there = self.sheets.iter().map(|s| ListRow::plain(s.1.clone()));
        there.chain([new]).collect()
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        if key == SHEETS {
            self.to = row.and_then(|i| self.sheets.get(i)).map(|s| s.0);
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let SelItem::Feature(f) = item {
            self.take(cx, f.0);
        }
        Flow::Continue
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let id = self.view.ok_or("err_drw_no_view")?;
        let d = cx.doc.drawing().ok_or("err_drw_no_drawing")?;
        let views = match self.alone {
            true => vec![id],
            false => d.family(id),
        };
        let mut changed = d.clone();
        let from = d.view(id).ok_or("err_drw_no_view")?.0.id;
        let to = self.to.unwrap_or_else(|| {
            // A new sheet is like the one the view is on.
            changed.active_sheet = from;
            changed.add_sheet()
        });
        let there = changed.send_views(&views, to, self.copy);
        let there = there.ok_or("err_drw_no_sheet")?;
        cx.doc.checkpoint();
        if let Some(d) = cx.doc.drawing_mut() {
            *d = changed;
        }
        cx.selection = vec![SelItem::Feature(drawing::item(there[0]))];
        Ok(Flow::Finish)
    }
}
