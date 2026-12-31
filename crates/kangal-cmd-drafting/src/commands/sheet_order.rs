// SPDX-License-Identifier: AGPL-3.0-or-later
//! Copy Sheet (`drw_copy_sheet`) and Move Sheet (`drw_move_sheet`,
//! docs/design/drawing-sheets.md, "Copies and order").

use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::drawing::{self, ItemId};

/// The sheet selected in the tree, else the active one.
fn meant(cx: &Cx) -> Result<ItemId, &'static str> {
    let d = cx.doc.drawing().ok_or("err_drw_no_drawing")?;
    let picked = cx.selection.iter().find_map(|s| match s {
        SelItem::Feature(f) => d.sheet(f.0).map(|s| s.id),
        _ => None,
    });
    Ok(picked.unwrap_or(d.active().id))
}

/// A copy of a sheet with all on it, put after it and made active.
#[derive(Default)]
pub struct CopySheet;

impl Command for CopySheet {
    fn id(&self) -> &'static str {
        "drw_copy_sheet"
    }

    fn prompt(&self) -> &'static str {
        "prompt_drw_copy_sheet"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: false,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let id = meant(cx)?;
        cx.doc.checkpoint();
        let copy = cx.doc.drawing_mut().and_then(|d| d.copy_sheet(id));
        let copy = copy.ok_or("err_drw_no_sheet")?;
        cx.selection = vec![SelItem::Feature(drawing::item(copy))];
        Ok(Flow::Finish)
    }
}

/// Gives a sheet another place among the sheets: their numbers follow.
#[derive(Default)]
pub struct MoveSheet {
    sheet: Option<ItemId>,
    place: i64,
    count: i64,
}

impl MoveSheet {
    fn take(&mut self, cx: &Cx, id: ItemId) {
        let Some(d) = cx.doc.drawing() else {
            return;
        };
        if let Some(at) = d.sheets.iter().position(|s| s.id == id) {
            self.sheet = Some(id);
            self.place = at as i64 + 1;
        }
    }
}

impl Command for MoveSheet {
    fn id(&self) -> &'static str {
        "drw_move_sheet"
    }

    fn prompt(&self) -> &'static str {
        "prompt_drw_sheet"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::DrawingSheet),
            point: false,
            dialog: true,
        }
    }

    fn held(&self) -> Vec<SelItem> {
        let held = self.sheet.map(|id| SelItem::Feature(drawing::item(id)));
        held.into_iter().collect()
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let id = meant(cx)?;
        self.count = cx.doc.drawing().map_or(1, |d| d.sheets.len() as i64);
        if self.count < 2 {
            return Err("err_drw_one_sheet");
        }
        self.take(cx, id);
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = vec![Field {
            key: "f_drw_sheet",
            value: FieldValue::Slot {
                filled: self.sheet.map(|id| Pick::Feature(drawing::item(id))),
                active: true,
            },
        }];
        if self.sheet.is_some() {
            out.push(Field {
                key: "f_drw_sheet_place",
                value: FieldValue::Integer {
                    value: self.place,
                    min: 1,
                    max: self.count,
                },
            });
        }
        out
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_drw_sheet", FieldValue::Slot { filled: None, .. }) => self.sheet = None,
            ("f_drw_sheet_place", FieldValue::Integer { value, .. }) => {
                self.place = value.clamp(1, self.count.max(1));
            }
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let SelItem::Feature(f) = item {
            self.take(cx, f.0);
        }
        Flow::Continue
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let id = self.sheet.ok_or("err_drw_no_sheet")?;
        let d = cx.doc.drawing().ok_or("err_drw_no_drawing")?;
        let place = self.place.max(1) as usize;
        if d.sheets.get(place - 1).is_some_and(|s| s.id == id) {
            return Ok(Flow::Finish);
        }
        cx.doc.checkpoint();
        if let Some(d) = cx.doc.drawing_mut() {
            d.move_sheet(id, place);
        }
        Ok(Flow::Finish)
    }
}
