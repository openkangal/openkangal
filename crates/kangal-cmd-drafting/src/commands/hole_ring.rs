// SPDX-License-Identifier: AGPL-3.0-or-later
//! Ring of Holes (`drw_hole_ring`, docs/design/drawing-sheets.md, "Centre
//! lines"): the circle a flange's holes stand on. A click on one hole finds
//! those of its size evenly spread with it; further clicks take holes in or
//! out.

use super::drawing_annots::{add, need_drawing, point_request, view_of, Owner};
use super::drawing_dims::{edge_at, previewed};
use crate::command::{Command, Cx, Field, FieldValue, Flow};
use crate::drawing::{CachedPrim, ItemId, View};
use crate::drawing_annot::{view_strokes, AnnotKind, Annotation};
use crate::drawing_dim::{reference_to, GeomRef};
use crate::hole_ring::{around, fit};
use glam::DVec2;

#[derive(Default)]
pub struct HoleRingTool {
    view: Option<ItemId>,
    holes: Vec<GeomRef>,
}

/// The centre and radius of a whole circle.
fn circle_of(prim: &CachedPrim) -> Option<(DVec2, f64)> {
    match prim {
        CachedPrim::Circle { center, radius } => Some((DVec2::from_array(*center), *radius)),
        _ => None,
    }
}

/// The circles of view `v` a person sees, each once.
fn circles(v: &View) -> Vec<((DVec2, f64), GeomRef)> {
    let mut out: Vec<((DVec2, f64), GeomRef)> = Vec::new();
    for e in v.cache.edges.iter().filter(|e| e.visible) {
        let Some((c, r)) = circle_of(&e.prim) else {
            continue;
        };
        let same = |o: &((DVec2, f64), GeomRef)| {
            o.0 .0.distance(c) <= 1e-6 * (1.0 + c.length()) && (o.0 .1 - r).abs() <= 1e-6
        };
        if out.iter().any(same) {
            continue;
        }
        if let Some(edge) = reference_to(v, e) {
            out.push(((c, r), edge));
        }
    }
    out
}

impl HoleRingTool {
    fn centres(&self) -> Vec<DVec2> {
        let all = self.holes.iter().filter_map(|h| circle_of(&h.last));
        all.map(|c| c.0).collect()
    }

    fn kind(&self) -> AnnotKind {
        AnnotKind::HoleRing {
            holes: self.holes.clone(),
        }
    }
}

impl Command for HoleRingTool {
    fn id(&self) -> &'static str {
        "drw_hole_ring"
    }

    fn prompt(&self) -> &'static str {
        match self.holes.len() {
            0 => "prompt_drw_ring_pick",
            _ if fit(&self.centres()).is_some() => "prompt_drw_ring_ok",
            _ => "prompt_drw_ring_more",
        }
    }

    fn request(&self) -> crate::command::Request {
        point_request()
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        need_drawing(cx)
    }

    fn fields(&self) -> Vec<Field> {
        vec![Field {
            key: "f_drw_ring_holes",
            value: FieldValue::Count(self.holes.len()),
        }]
    }

    fn point(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        let Some((view, edge, _)) = edge_at(cx, p, self.view) else {
            return Flow::Continue;
        };
        let (Some((c, r)), Some(v)) = (circle_of(&edge.last), view_of(cx, view)) else {
            return Flow::Continue;
        };
        let near = |h: &GeomRef| {
            circle_of(&h.last).is_some_and(|(o, _)| o.distance(c) <= 1e-6 * (1.0 + c.length()))
        };
        if let Some(i) = self.holes.iter().position(near) {
            self.holes.remove(i);
            if self.holes.is_empty() {
                self.view = None;
            }
            return Flow::Continue;
        }
        self.view = Some(view);
        if self.holes.is_empty() {
            let all = circles(v);
            let shapes: Vec<(DVec2, f64)> = all.iter().map(|a| a.0).collect();
            let of = shapes.iter().position(|(o, s)| {
                o.distance(c) <= 1e-6 * (1.0 + c.length()) && (s - r).abs() <= 1e-6
            });
            let found = of.map(|i| around(&shapes, i)).unwrap_or_default();
            if !found.is_empty() {
                self.holes = found.into_iter().map(|i| all[i].1.clone()).collect();
                return Flow::Continue;
            }
        }
        self.holes.push(edge);
        Flow::Continue
    }

    fn sheet_preview(&self, cx: &Cx) -> Vec<kangal_kernel::draw2d::Stroke> {
        let Some(v) = self.view.and_then(|id| view_of(cx, id)) else {
            return Vec::new();
        };
        let ring = Annotation {
            id: 0,
            kind: self.kind(),
            at: [0.0; 2],
            lost: false,
            pen: None,
        };
        previewed(view_strokes(v, &ring))
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let view = self.view.ok_or("err_drw_ring")?;
        let ring = fit(&self.centres()).ok_or("err_drw_ring")?;
        add(cx, Owner::View(view), self.kind(), ring.center)
    }
}
