// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bill of Material and Generate Balloons (docs/design/drafting.md section
//! 11, docs/design/component-state.md "Lists"): the list of the product a
//! view shows, and a balloon with its number on each of its parts.

use super::bill_look::LookRows;
use super::click_refusal::after_click;
use super::drawing_annots::{ends, length, middle, point_request, view_of};
use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::drawing::{self, ItemId, View};
use crate::drawing_annot::{
    AnnotKind, Annotation, SheetTable, TableContent, Target, BALLOON_OFFSET,
};
use crate::drawing_dim as dd;
use glam::DVec2;

/// The views of the active sheet that show a product: those whose source
/// has a bill of material.
pub(super) fn product_views(cx: &Cx) -> Vec<ItemId> {
    let Some(d) = cx.doc.drawing() else {
        return Vec::new();
    };
    d.active()
        .views
        .iter()
        .filter(|v| is_product_view(cx, v))
        .map(|v| v.id)
        .collect()
}

pub(super) fn is_product_view(cx: &Cx, v: &View) -> bool {
    v.source
        .as_deref()
        .and_then(|s| cx.drawing.get(s))
        .is_some_and(|r| !r.bom.is_empty())
}

/// A view picked for the bill of material or Generate Balloons, when it
/// shows a product.
pub(super) fn picked_product_view(cx: &Cx, item: &SelItem) -> Option<ItemId> {
    let SelItem::Feature(f) = item else {
        return None;
    };
    let v = view_of(cx, f.0)?;
    is_product_view(cx, v).then_some(v.id)
}

/// `drw_bom`: the bill of material of a product view (the only one of the
/// sheet, or the one picked), its lower left corner where the sheet is
/// clicked; OK puts it on the title block.
#[derive(Default)]
pub struct BomTool {
    view: Option<ItemId>,
    /// Adds the recapitulation of every level.
    recap: bool,
    look: LookRows,
    /// Why the last click could not make it (`Command::take_refusal`).
    refused: Option<&'static str>,
}

impl BomTool {
    pub fn new() -> Self {
        Self::default()
    }

    fn place(&mut self, cx: &mut Cx, at: Option<DVec2>) -> Result<Flow, &'static str> {
        let view = self.view.ok_or("err_drw_product_view")?;
        let v = view_of(cx, view).ok_or("err_drw_no_view")?;
        let src = v
            .source
            .as_deref()
            .and_then(|s| cx.drawing.get(s))
            .ok_or("err_drw_product_view")?;
        let rows = src.rows(self.look.look.levels).as_ref().clone();
        let recap = self.recap.then(|| src.recap.as_ref().clone());
        let mut table = SheetTable {
            id: 0,
            content: TableContent::Bom {
                view,
                rows,
                recap,
                columns: Vec::new(),
                cells: Default::default(),
                look: self.look.look.clone(),
            },
            at: [0.0; 2],
        };
        let at = match at {
            Some(at) => at,
            None => {
                let d = cx.doc.drawing().ok_or("err_drw_no_drawing")?;
                let sheet = d.active();
                let size = sheet.size();
                // The table is at the origin yet: its box says how far it
                // reaches from there, whichever way it grows.
                let (lo, hi) = table.rect(&sheet.style());
                DVec2::new(
                    size.x - crate::drawing_display::MARGIN - (hi.x - lo.x),
                    crate::drawing_display::MARGIN + crate::drawing_view::title_block_size(sheet).y
                        - lo.y,
                )
            }
        };
        table.at = at.to_array();
        cx.doc.checkpoint();
        let d = cx.doc.drawing_mut().ok_or("err_drw_no_drawing")?;
        table.id = d.take_id();
        let id = table.id;
        d.active_mut().tables.push(table);
        cx.selection = vec![SelItem::Feature(drawing::item(id))];
        Ok(Flow::Finish)
    }
}

impl Command for BomTool {
    fn id(&self) -> &'static str {
        "drw_bom"
    }

    fn prompt(&self) -> &'static str {
        if self.view.is_some() {
            "prompt_drw_bom_place"
        } else {
            "prompt_drw_product_view"
        }
    }

    fn request(&self) -> Request {
        if self.view.is_some() {
            point_request()
        } else {
            Request {
                pick: Some(SelFilter::DrawingView),
                point: false,
                dialog: true,
            }
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let views = product_views(cx);
        if views.is_empty() {
            return Err("err_drw_product_view");
        }
        if views.len() == 1 {
            self.view = Some(views[0]);
        }
        Ok(Flow::Continue)
    }

    fn held(&self) -> Vec<SelItem> {
        self.view
            .map(|id| SelItem::Feature(drawing::item(id)))
            .into_iter()
            .collect()
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = vec![
            Field {
                key: "f_drw_product_view",
                value: FieldValue::Slot {
                    filled: self.view.map(|id| Pick::Feature(drawing::item(id))),
                    active: self.view.is_none(),
                },
            },
            Field {
                key: "f_drw_bom_recap",
                value: FieldValue::Bool(self.recap),
            },
        ];
        out.extend(self.look.fields());
        out
    }

    fn text(&self, key: &str, _lang: crate::i18n::Lang) -> String {
        self.look.text(key)
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        self.look.set_text(key, text)
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_drw_product_view", FieldValue::Slot { filled: None, .. }) => self.view = None,
            ("f_drw_bom_recap", FieldValue::Bool(b)) => self.recap = b,
            (key, value) => self.look.set_field(key, value),
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let Some(v) = picked_product_view(cx, item) {
            self.view = Some(v);
        }
        Flow::Continue
    }

    fn point(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        let made = self.place(cx, Some(p));
        after_click(&mut self.refused, made)
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.place(cx, None)
    }
}

/// `drw_generate_balloons`: a balloon on each component of a product view,
/// numbered as the rows of its bill of material. Rows that already have a
/// balloon in the view are left.
#[derive(Default)]
pub struct GenerateBalloons {
    /// Why the last click could not make it (`Command::take_refusal`).
    refused: Option<&'static str>,
}

impl GenerateBalloons {
    pub fn new() -> Self {
        Self::default()
    }

    fn generate(cx: &mut Cx, view: ItemId) -> Result<Flow, &'static str> {
        let v = view_of(cx, view).ok_or("err_drw_no_view")?;
        let src = v
            .source
            .as_deref()
            .and_then(|s| cx.drawing.get(s))
            .ok_or("err_drw_product_view")?;
        let have = |label: &str, key: &str| {
            v.annotations.iter().any(|a| match &a.kind {
                AnnotKind::Balloon {
                    text, part, more, ..
                } => {
                    let one = |text: &str, part: &Option<String>| match part {
                        Some(part) => part == key,
                        None => text.trim() == label,
                    };
                    one(text, part) || more.iter().any(|m| one(&m.text, &m.part))
                }
                _ => false,
            })
        };
        let labels = crate::drawing_bom::labels(&src.bom);
        // The middle of the view's edges: balloons go outwards from it.
        let pts: Vec<DVec2> = v.cache.edges.iter().flat_map(|e| ends(&e.prim)).collect();
        let lo = pts.iter().copied().reduce(DVec2::min).unwrap_or_default();
        let hi = pts.iter().copied().reduce(DVec2::max).unwrap_or_default();
        let mid = (lo + hi) / 2.0;
        let mut made = Vec::new();
        for (row, text) in labels.into_iter().enumerate() {
            let key = &src.bom[row].key;
            if have(&text, key) {
                continue;
            }
            // The longest visible edge of a solid of the row.
            let best = v
                .cache
                .edges
                .iter()
                .filter(|e| e.visible)
                .filter_map(|e| {
                    let s = e.source?;
                    (src.solid_rows.get(s[0]).copied().flatten() == Some(row)).then_some(e)
                })
                .max_by(|a, b| length(&a.prim).total_cmp(&length(&b.prim)));
            let Some(e) = best else {
                continue;
            };
            let Some(edge) = dd::reference_to(v, e) else {
                continue;
            };
            let near = middle(&e.prim);
            let dir = (near - mid)
                .try_normalize()
                .unwrap_or(DVec2::new(1.0, 1.0).normalize());
            let at = near + dir * (BALLOON_OFFSET / v.scale);
            made.push((
                AnnotKind::Balloon {
                    text,
                    target: Target::Edge {
                        edge,
                        near: near.to_array(),
                    },
                    part: Some(key.clone()),
                    more: Vec::new(),
                },
                at,
            ));
        }
        if made.is_empty() {
            return Err("err_drw_no_balloons");
        }
        cx.doc.checkpoint();
        let d = cx.doc.drawing_mut().ok_or("err_drw_no_drawing")?;
        let mut ids = Vec::new();
        for (kind, at) in made {
            let id = d.take_id();
            ids.push(id);
            d.view_mut(view)
                .ok_or("err_drw_no_view")?
                .annotations
                .push(Annotation {
                    id,
                    kind,
                    at: at.to_array(),
                    lost: false,
                    pen: None,
                });
        }
        cx.selection = ids
            .into_iter()
            .map(|id| SelItem::Feature(drawing::item(id)))
            .collect();
        Ok(Flow::Finish)
    }
}

impl Command for GenerateBalloons {
    fn id(&self) -> &'static str {
        "drw_generate_balloons"
    }

    fn prompt(&self) -> &'static str {
        "prompt_drw_product_view"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::DrawingView),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if product_views(cx).is_empty() {
            return Err("err_drw_product_view");
        }
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        vec![Field {
            key: "f_drw_product_view",
            value: FieldValue::Slot {
                filled: None,
                active: true,
            },
        }]
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let Some(v) = picked_product_view(cx, item) else {
            return Flow::Continue;
        };
        after_click(&mut self.refused, Self::generate(cx, v))
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        match product_views(cx).as_slice() {
            [one] => Self::generate(cx, *one),
            _ => Err("err_drw_product_view"),
        }
    }
}
