// SPDX-License-Identifier: AGPL-3.0-or-later
//! Point Table (`drw_point_table`, docs/design/drafting.md, "Point table"):
//! the coordinates of the vertices clicked in one view, as a table beside
//! it. A vertex clicked again is taken out.

use super::drawing_annots::view_of;
use super::drawing_dims::{slanted, vertex_at};
use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelItem};
use crate::drawing::{self, ItemId};
use crate::drawing_annot::{SheetTable, TableContent};
use crate::drawing_dim::GeomRef;
use crate::drawing_points::{self, PointRow};
use crate::drawing_true::REFUSED;
use glam::DVec2;
use kangal_kernel::draw2d::Stroke;

const ORIGIN: &str = "f_drw_hole_origin";
/// Paper mm between the view and its table.
const BESIDE: f64 = 10.0;

#[derive(Default)]
pub struct PointTableTool {
    view: Option<ItemId>,
    points: Vec<GeomRef>,
    /// Where they are measured from; `None`: the model's origin.
    origin: Option<DVec2>,
    /// The next click is the origin.
    picking_origin: bool,
    /// Why the last click could not make it (`Command::take_refusal`).
    refused: Option<&'static str>,
}

impl PointTableTool {
    fn rows(&self) -> Vec<PointRow> {
        let row = |(i, point): (usize, &GeomRef)| PointRow {
            label: format!("P{}", i + 1),
            point: point.clone(),
            lost: false,
        };
        self.points.iter().enumerate().map(row).collect()
    }
}

impl Command for PointTableTool {
    fn id(&self) -> &'static str {
        "drw_point_table"
    }

    fn prompt(&self) -> &'static str {
        if self.picking_origin {
            "prompt_drw_hole_origin"
        } else {
            "prompt_drw_point_table"
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: true,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.doc.drawing().ok_or("err_drw_no_drawing")?;
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let origin = self.origin.and(self.view);
        vec![
            Field {
                key: "f_drw_point_count",
                value: FieldValue::Count(self.points.len()),
            },
            Field {
                key: ORIGIN,
                value: FieldValue::Slot {
                    filled: origin.map(|id| Pick::Feature(drawing::item(id))),
                    active: self.picking_origin,
                },
            },
        ]
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let (ORIGIN, FieldValue::Slot { filled, active }) = (key, value) {
            self.picking_origin = active;
            if filled.is_none() {
                self.origin = None;
            }
        }
    }

    fn point(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        let Some((view, vertex, _)) = vertex_at(cx, p, self.view) else {
            return Flow::Continue;
        };
        if slanted(cx, view) {
            self.refused = Some(REFUSED);
            return Flow::Continue;
        }
        self.view = Some(view);
        if self.picking_origin {
            self.origin = Some(vertex.point());
            self.picking_origin = false;
            return Flow::Continue;
        }
        let same = |r: &GeomRef| r.point().distance(vertex.point()) < 1e-6;
        match self.points.iter().position(same) {
            Some(i) => drop(self.points.remove(i)),
            None => self.points.push(vertex),
        }
        Flow::Continue
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    /// The labels of the points so far.
    fn sheet_preview(&self, cx: &Cx) -> Vec<Stroke> {
        let view = self.view.and_then(|id| view_of(cx, id));
        view.map_or_else(Vec::new, |v| {
            super::drawing_dims::previewed(drawing_points::tags(v, &self.rows()))
        })
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if self.points.is_empty() {
            return Err("err_drw_no_points");
        }
        let view = self.view.ok_or("err_drw_no_points")?;
        let v = view_of(cx, view).ok_or("err_drw_no_view")?;
        let (_, hi) = crate::drawing_display::view_rect(v, &cx.drawing);
        let origin = self.origin.unwrap_or_else(|| v.model_origin()).to_array();
        let content = TableContent::Points {
            view,
            origin,
            rows: self.rows(),
        };
        cx.doc.checkpoint();
        let d = cx.doc.drawing_mut().ok_or("err_drw_no_drawing")?;
        let id = d.take_id();
        d.active_mut().tables.push(SheetTable {
            id,
            content,
            at: [hi.x + BESIDE, hi.y],
        });
        cx.selection = vec![SelItem::Feature(drawing::item(id))];
        Ok(Flow::Finish)
    }
}
