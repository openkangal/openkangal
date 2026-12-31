// SPDX-License-Identifier: AGPL-3.0-or-later
//! Re-route Dimension (`drw_dim_reroute`, docs/design/drafting.md,
//! "Interrupted and moved dimensions"): a placed dimension measures other
//! edges or points; its place, text and tolerance stay.

use super::drawing_dims::{dimension_at, previewed, slanted, DimMode, DimensionTool};
use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::drawing::{self, ItemId};
use crate::drawing_dim::{self as dd, DimKind, Dimension, Spacing};
use crate::drawing_true::{is_false, REFUSED};
use glam::DVec2;
use kangal_kernel::draw2d::Stroke;

/// The dimension being moved, and the tool that picks as one of its kind
/// does when it is made.
struct Moved {
    old: Dimension,
    /// The view's scale and where a dimension goes by itself in it.
    scale: f64,
    spacing: Spacing,
    tool: DimensionTool,
}

#[derive(Default)]
pub struct Reroute {
    moved: Option<Moved>,
    refused: Option<&'static str>,
}

fn mode_of(kind: DimKind) -> DimMode {
    match kind {
        DimKind::Linear { .. } => DimMode::Auto,
        DimKind::Angle => DimMode::Angle,
        DimKind::Radius => DimMode::Radius,
        DimKind::Diameter => DimMode::Diameter,
        DimKind::Chamfer => DimMode::Chamfer,
        DimKind::Slope => DimMode::Slope,
        DimKind::Taper => DimMode::Taper,
        DimKind::Curve => DimMode::Curve,
        DimKind::Chained { .. } => DimMode::Chained,
        DimKind::Cumulated { .. } => DimMode::Cumulated,
        DimKind::Stacked { .. } => DimMode::Stacked,
    }
}

impl Moved {
    fn of(cx: &Cx, id: ItemId) -> Option<Moved> {
        let v = cx.doc.drawing()?.annotation_view(id)?;
        let old = v.dimensions.iter().find(|d| d.id == id)?.clone();
        let tool = DimensionTool::in_view(mode_of(old.kind), v.id);
        Some(Moved {
            old,
            scale: v.scale,
            spacing: crate::settings::spacing(cx),
            tool,
        })
    }

    /// The dimension over what is picked by now.
    fn made(&self) -> Result<Dimension, &'static str> {
        let kind = self.tool.kind().ok_or("err_drw_dim_refs")?;
        if std::mem::discriminant(&kind) != std::mem::discriminant(&self.old.kind) {
            return Err("err_drw_reroute_kind");
        }
        let mut new = self.old.clone();
        new.refs = self.tool.refs().to_vec();
        new.lost = false;
        // It is the dimension of another thing now.
        new.generated = None;
        new.gaps.clear();
        if new.measured().is_some_and(|v| v.abs() < 1e-9) {
            // From where it stood it would read across the new edge.
            let at = Dimension::default_at(kind, &new.refs, self.scale, &self.spacing);
            new.at = at.to_array();
        }
        Ok(new)
    }
}

impl Reroute {
    fn finish(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let new = self.moved.as_ref().ok_or("err_drw_no_dim")?.made()?;
        let id = new.id;
        let view = cx.doc.drawing().and_then(|d| d.annotation_view(id));
        if view.is_some_and(|v| is_false(&new) && slanted(cx, v.id)) {
            return Err(REFUSED);
        }
        cx.doc.checkpoint();
        let view = cx.doc.drawing_mut().and_then(|d| d.annotation_view_mut(id));
        let old = view.and_then(|v| v.dimensions.iter_mut().find(|d| d.id == id));
        *old.ok_or("err_drw_no_dim")? = new;
        cx.selection = vec![SelItem::Feature(drawing::item(id))];
        Ok(Flow::Finish)
    }
}

impl Command for Reroute {
    fn id(&self) -> &'static str {
        "drw_dim_reroute"
    }

    fn prompt(&self) -> &'static str {
        match &self.moved {
            None => "prompt_drw_reroute",
            Some(m) if m.made().is_ok() => "prompt_drw_reroute_ok",
            Some(_) => "prompt_drw_reroute_to",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: self.moved.is_none().then_some(SelFilter::DrawingDimension),
            point: true,
            dialog: true,
        }
    }

    fn held(&self) -> Vec<SelItem> {
        let item = |m: &Moved| SelItem::Feature(drawing::item(m.old.id));
        self.moved.iter().map(item).collect()
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.doc.drawing().ok_or("err_drw_no_drawing")?;
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let picked = self.moved.as_ref().map_or(0, |m| m.tool.refs().len());
        vec![
            Field {
                key: "f_drw_rerouted",
                value: FieldValue::Slot {
                    filled: self
                        .moved
                        .as_ref()
                        .map(|m| Pick::Feature(drawing::item(m.old.id))),
                    active: self.moved.is_none(),
                },
            },
            Field {
                key: "f_drw_dim_refs",
                value: FieldValue::Count(picked),
            },
        ]
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let ("f_drw_rerouted", FieldValue::Slot { filled: None, .. }) = (key, value) {
            self.moved = None;
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let SelItem::Feature(f) = item {
            self.moved = Moved::of(cx, f.0).or(self.moved.take());
        }
        Flow::Continue
    }

    fn point(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        self.refused = None;
        let Some(m) = &mut self.moved else {
            self.moved = dimension_at(cx, p).and_then(|(_, id)| Moved::of(cx, id));
            return Flow::Continue;
        };
        let taken = m.tool.pick_at(cx, p);
        if taken {
            self.refused = m.tool.refuse_false(cx, m.old.value.is_some());
            if self.refused.is_some() {
                return Flow::Continue;
            }
        }
        let done = if taken { m.tool.is_full() } else { true };
        if !done || m.tool.kind().is_none() {
            return Flow::Continue;
        }
        match self.finish(cx) {
            Ok(flow) => flow,
            Err(why) => {
                self.refused = Some(why);
                if let Some(m) = &mut self.moved {
                    m.tool.clear();
                }
                Flow::Continue
            }
        }
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn sheet_preview(&self, cx: &Cx) -> Vec<Stroke> {
        let made = self.moved.as_ref().and_then(|m| m.made().ok());
        let drawn = made.and_then(|d| {
            let v = cx.doc.drawing()?.annotation_view(d.id)?;
            if is_false(&d) && slanted(cx, v.id) {
                return None;
            }
            Some(previewed(dd::dimension_strokes(v, &d)))
        });
        drawn.unwrap_or_default()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.finish(cx)
    }
}
