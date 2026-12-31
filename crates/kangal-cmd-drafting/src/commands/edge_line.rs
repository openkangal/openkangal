// SPDX-License-Identifier: AGPL-3.0-or-later
//! Line of an Edge (`drw_edge_line`, docs/design/drawing-parts.md, "Parts and
//! edges"): single edges of a view not drawn, or with another line.

use super::dim_rows::{choice, flag};
use super::drawing_annots::view_of;
use super::drawing_dims::edge_at_with;
use crate::command::{Command, Cx, Field, FieldValue, Flow, Request, SelItem};
use crate::drawing::{self, ItemId};
use crate::drawing_dim::{self as dd, GeomRef};
use crate::view_rules::{draw_edge, EdgePen};
use glam::DVec2;
use kangal_kernel::draw2d::Stroke;

const PEN: &str = "f_drw_edge_pen";
const BACK: &str = "f_drw_edges_back";

#[derive(Default)]
pub struct EdgeLine {
    /// The edges clicked, each with its view.
    edges: Vec<(ItemId, GeomRef)>,
    pen: usize,
    /// The edges of `view` are all to be drawn by themselves again first.
    back: bool,
    view: Option<ItemId>,
}

impl Command for EdgeLine {
    fn id(&self) -> &'static str {
        "drw_edge_line"
    }

    fn prompt(&self) -> &'static str {
        "prompt_drw_edge_line"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: true,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let d = cx.doc.drawing().ok_or("err_drw_no_drawing")?;
        self.view = cx.selection.iter().find_map(|s| match s {
            SelItem::Feature(f) => d.view(f.0).map(|(_, v)| v.id),
            _ => None,
        });
        // The only view needs no pointing at.
        if let (None, [v]) = (self.view, &d.active().views[..]) {
            self.view = Some(v.id);
        }
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        vec![
            Field {
                key: "f_drw_edge_count",
                value: FieldValue::Count(self.edges.len()),
            },
            choice(PEN, EdgePen::KEYS, self.pen),
            flag(BACK, self.back),
        ]
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (PEN, FieldValue::Choice { selected, .. }) => {
                self.pen = selected.min(EdgePen::ALL.len() - 1);
            }
            (BACK, FieldValue::Bool(b)) => self.back = b,
            _ => {}
        }
    }

    /// A click takes an edge, one more lets it go.
    fn point(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        let Some((view, edge, _)) = edge_at_with(cx, p, None, dd::pick_any_edge) else {
            return Flow::Continue;
        };
        self.view = Some(view);
        let same = |e: &(ItemId, GeomRef)| e.0 == view && e.1.edge == edge.edge;
        match self.edges.iter().position(same) {
            Some(i) => drop(self.edges.remove(i)),
            None => self.edges.push((view, edge)),
        }
        Flow::Continue
    }

    fn sheet_preview(&self, cx: &Cx) -> Vec<Stroke> {
        let mut out = Vec::new();
        for (view, edge) in &self.edges {
            let Some(v) = view_of(cx, *view) else {
                continue;
            };
            let prims = crate::drawing_shape::Drawn::of(v).place(&edge.last.prim());
            out.extend(prims.into_iter().map(|prim| Stroke {
                prim,
                pen: Default::default(),
            }));
        }
        super::drawing_dims::previewed(out)
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if self.edges.is_empty() && !self.back {
            return Err("err_drw_edge_none");
        }
        let back = match self.back {
            true => Some(self.view.ok_or("err_drw_edge_view")?),
            false => None,
        };
        let mut changed = cx.doc.drawing().ok_or("err_drw_no_drawing")?.clone();
        if let Some(v) = back.and_then(|id| changed.view_mut(id)) {
            for r in std::mem::take(&mut v.look.edges) {
                draw_edge(v, r.at, EdgePen::Own);
            }
            // The lines of whole parts come back with the projection.
            crate::drawing_session::reproject(&cx.drawing, v);
        }
        for (view, edge) in &self.edges {
            if let Some(v) = changed.view_mut(*view) {
                draw_edge(v, edge.clone(), EdgePen::ALL[self.pen]);
            }
        }
        cx.doc.checkpoint();
        if let Some(d) = cx.doc.drawing_mut() {
            *d = changed;
        }
        if let Some(id) = self.view {
            cx.selection = vec![SelItem::Feature(drawing::item(id))];
        }
        Ok(Flow::Finish)
    }
}
