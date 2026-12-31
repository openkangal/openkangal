// SPDX-License-Identifier: AGPL-3.0-or-later
//! Table of Bends (`drw_bend_table`, docs/design/drawing-parts.md, "Table of
//! bends"): the bends of an unfolded view beside it.

use crate::bend_rows;
use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::drawing::{self, ItemId};
use crate::drawing_annot::{SheetTable, TableContent};

/// Paper mm between the view and its table.
const BESIDE: f64 = 10.0;

#[derive(Default)]
pub struct BendTable {
    view: Option<ItemId>,
}

impl Command for BendTable {
    fn id(&self) -> &'static str {
        "drw_bend_table"
    }

    fn prompt(&self) -> &'static str {
        "prompt_drw_bend_table"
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

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let d = cx.doc.drawing().ok_or("err_drw_no_drawing")?;
        // The one view with bends needs no click.
        let mut bent = (d.active().views.iter()).filter(|v| !bend_rows::rows(v).is_empty());
        let first = bent.next().map(|v| v.id);
        self.view = first.filter(|_| bent.next().is_none());
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        vec![Field {
            key: "f_drw_view",
            value: FieldValue::Slot {
                filled: self.view.map(|id| Pick::Feature(drawing::item(id))),
                active: true,
            },
        }]
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let ("f_drw_view", FieldValue::Slot { filled: None, .. }) = (key, value) {
            self.view = None;
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let SelItem::Feature(f) = item {
            let is_view = cx.doc.drawing().is_some_and(|d| d.view(f.0).is_some());
            self.view = is_view.then_some(f.0).or(self.view);
        }
        Flow::Continue
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let view = self.view.ok_or("err_drw_no_view")?;
        let d = cx.doc.drawing().ok_or("err_drw_no_drawing")?;
        let (sheet, v) = d.view(view).ok_or("err_drw_no_view")?;
        let (sheet, rows) = (sheet.id, bend_rows::rows(v));
        if rows.is_empty() {
            return Err("err_drw_no_bends");
        }
        let (_, hi) = crate::drawing_display::view_rect(v, &cx.drawing);
        cx.doc.checkpoint();
        let d = cx.doc.drawing_mut().ok_or("err_drw_no_drawing")?;
        let id = d.take_id();
        let table = SheetTable {
            id,
            content: TableContent::Bends { view, rows },
            at: [hi.x + BESIDE, hi.y],
        };
        if let Some(s) = d.sheet_mut(sheet) {
            s.tables.push(table);
        }
        cx.selection = vec![SelItem::Feature(drawing::item(id))];
        Ok(Flow::Finish)
    }
}
