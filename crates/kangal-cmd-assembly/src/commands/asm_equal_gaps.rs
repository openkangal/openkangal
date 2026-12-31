// SPDX-License-Identifier: AGPL-3.0-or-later
//! Equal Gaps (`asm_equal_gaps`, docs/design/assembly.md, "Equal Gaps"): the
//! components between the first and the last one of a row are moved along a
//! direction until all gaps are alike. The rule is `equal_gaps::equal_gaps`.
//!
//! The dialog tells the gap and draws the new places; the document changes
//! with OK alone, in one undo step.

use super::asm_multi::MI_AXES;
use super::asm_pick::{choose, slot, Chosen};
use super::asm_tools::top_component;
use crate::asm_constraint::{refresh, ConstraintKind};
use crate::command::{
    Command, Cx, Field, FieldValue, Flow, ListRow, Overlay, Pick, Request, SelFilter, SelItem, Unit,
};
use crate::equal_gaps::{equal_gaps, EqualGaps};
use crate::product::{component_of, is_context_item, view_id, ComponentId, Product};
use glam::DVec3;
use kangal_kernel::transform::Transform;

const COMPONENTS: &str = "f_asm_gap_components";
const AXIS: &str = "f_asm_gap_axis";
const ELEMENT: &str = "f_asm_gap_element";
const GAP: &str = "f_asm_gap_gap";
const TOLD: &str = "f_asm_gap_told";

/// Half of the last digit a length is told with: less is no move.
const STILL: f64 = 1e-9;

#[derive(Default)]
pub struct Gaps {
    components: Vec<ComponentId>,
    /// The axis of the product, or the element picked instead.
    axis: usize,
    line: Option<Chosen>,
    /// The next pick is for the direction.
    on_line: bool,
    /// What was worked out last; the error says why there is nothing.
    found: Option<Result<EqualGaps, &'static str>>,
    /// The components between the ends that may not be moved.
    held: Vec<ComponentId>,
    /// The edges of what moves, where it goes.
    edges: Vec<[DVec3; 2]>,
    changed: bool,
    refused: Option<&'static str>,
}

/// What keeps component `c` of product `owner` from being moved alone, a copy
/// or an image that follows another one apart.
///
/// Decision: any constraint to something outside of `c` holds it, though it
/// may leave this direction free. The next Update would work it out anew and
/// undo equal gaps without a word.
fn is_held(p: &Product, owner: Option<ComponentId>, c: ComponentId) -> bool {
    let own = |x: ComponentId| p.child_in(owner, x) == Some(c);
    let constrained = p.constraints.iter().any(|k| {
        // Those inside of it go along.
        if !k.active || k.owner.is_some_and(own) || p.rests(k) {
            return false;
        }
        let all = k.components();
        let fix = matches!(k.kind, ConstraintKind::Fix { .. });
        all.iter().any(|x| own(*x)) && (fix || !all.iter().all(|x| own(*x)))
    });
    let mut jointed = p.mechanisms.iter().flat_map(|m| m.parts());
    constrained || jointed.any(own)
}

impl Gaps {
    pub fn new() -> Self {
        Self::default()
    }

    fn direction(&self) -> DVec3 {
        let picked = self.line.as_ref().and_then(|l| l.element?.direction());
        let picked = picked.and_then(DVec3::try_normalize);
        picked.unwrap_or(DVec3::AXES[self.axis.min(2)])
    }

    /// From where to where each component reaches along `d`, by its exact
    /// faces; a mesh, which has none, by its triangles.
    fn spans(&self, cx: &Cx, p: &Product, d: DVec3) -> Option<Vec<[f64; 2]>> {
        let mut spans: Vec<Option<[f64; 2]>> = vec![None; self.components.len()];
        for shape in &cx.build.shapes {
            if is_context_item(shape.feature) {
                continue;
            }
            let top = p.child_in(cx.constraints.active, component_of(shape.feature));
            let Some(at) = self.components.iter().position(|c| top == Some(*c)) else {
                continue;
            };
            let own = if shape.is_mesh() {
                let all = shape.mesh.tris.iter().flat_map(|t| t.p).map(|q| q.dot(d));
                all.map(|v| [v, v]).reduce(joined)
            } else {
                let along = kangal_kernel::extents::along(&shape.solid, &[d]);
                along.and_then(|(spans, _)| spans.first().copied())
            };
            spans[at] = match (spans[at], own) {
                (Some(a), Some(b)) => Some(joined(a, b)),
                (a, b) => a.or(b),
            };
        }
        spans.into_iter().collect()
    }

    /// Works out the gap and who may not move.
    fn work_out(&mut self, cx: &Cx) -> Result<EqualGaps, &'static str> {
        self.held.clear();
        let p = cx.doc.product().ok_or("err_asm_not_product")?;
        if self.components.len() < 3 {
            return Err("err_asm_gap_three");
        }
        let spans = self.spans(cx, p, self.direction());
        let found = equal_gaps(&spans.ok_or("err_asm_gap_shape")?).ok_or("err_asm_gap_shape")?;
        let between = &found.order[1..found.order.len() - 1];
        let between: Vec<ComponentId> = between.iter().map(|i| self.components[*i]).collect();
        if between
            .iter()
            .any(|c| p.copied_in(*c).is_some() || p.is_image(*c))
        {
            return Err("err_row_of_copy");
        }
        let held = |c: &ComponentId| is_held(p, cx.constraints.active, *c);
        self.held = between.into_iter().filter(held).collect();
        Ok(found)
    }

    /// The components that move, with their way.
    fn moves(&self) -> Vec<(ComponentId, DVec3)> {
        let Some(Ok(found)) = self.found.as_ref().filter(|_| self.held.is_empty()) else {
            return Vec::new();
        };
        let d = self.direction();
        let all = self.components.iter().zip(&found.moves);
        all.filter(|(_, by)| by.abs() > STILL)
            .map(|(c, by)| (*c, *by * d))
            .collect()
    }

    fn toggle(&mut self, c: ComponentId) {
        match self.components.iter().position(|x| *x == c) {
            Some(i) => {
                self.components.remove(i);
            }
            None => self.components.push(c),
        }
        self.changed = true;
    }
}

fn joined(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0].min(b[0]), a[1].max(b[1])]
}

impl Command for Gaps {
    fn id(&self) -> &'static str {
        "asm_equal_gaps"
    }

    fn prompt(&self) -> &'static str {
        match self.on_line {
            true => "prompt_asm_gap_element",
            false => "prompt_asm_gap",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(match self.on_line {
                true => SelFilter::AsmElement,
                false => SelFilter::Component,
            }),
            point: false,
            dialog: true,
        }
    }

    fn held(&self) -> Vec<SelItem> {
        let parts = self.components.iter();
        let parts = parts.map(|c| SelItem::Feature(view_id(*c, 0)));
        parts
            .chain(self.line.iter().map(|l| l.item.clone()))
            .collect()
    }

    fn reads_selection(&self) -> bool {
        true
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.doc.product().ok_or("err_asm_not_product")?;
        for item in &cx.selection {
            if let Some(c) = top_component(cx, item).filter(|c| !self.components.contains(c)) {
                self.components.push(c);
            }
        }
        self.changed = true;
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        if !std::mem::take(&mut self.changed) {
            return;
        }
        let found = self.work_out(cx);
        self.found = Some(found);
        self.edges.clear();
        let moves = self.moves();
        let Some(p) = cx.doc.product().filter(|_| !moves.is_empty()) else {
            return;
        };
        for shape in &cx.build.shapes {
            let top = p.child_in(cx.constraints.active, component_of(shape.feature));
            if let Some((_, by)) = moves.iter().find(|(c, _)| top == Some(*c)) {
                let edges = shape.mesh.edges.iter();
                self.edges.extend(edges.map(|e| e.map(|q| q + *by)));
            }
        }
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let mut out = vec![
            row(
                COMPONENTS,
                FieldValue::List {
                    rows: self.components.len(),
                    selected: None,
                },
            ),
            row(
                AXIS,
                FieldValue::Choice {
                    options: MI_AXES,
                    selected: self.axis,
                },
            ),
            row(ELEMENT, slot(self.line.as_ref(), self.on_line)),
        ];
        if let Some(Ok(found)) = &self.found {
            out.push(row(
                GAP,
                FieldValue::Reading {
                    value: found.gap,
                    unit: Unit::Length,
                    approx: false,
                },
            ));
            if !self.held.is_empty() {
                out.push(row(TOLD, FieldValue::Info("asm_gap_held")));
            } else if found.gap < -STILL {
                out.push(row(TOLD, FieldValue::Info("asm_gap_overlap")));
            }
        }
        out
    }

    fn field_enabled(&self, key: &str) -> bool {
        key != AXIS || self.line.is_none()
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        if key != COMPONENTS {
            return Vec::new();
        }
        let row = |c: &ComponentId| ListRow {
            key: match self.held.contains(c) {
                true => "asm_gap_held_row",
                false => "asm_ft_member",
            },
            items: vec![Pick::Feature(view_id(*c, 0))],
            text: None,
        };
        self.components.iter().map(row).collect()
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        // A row clicked leaves the list, as a second pick of it does.
        if let (COMPONENTS, Some(i)) = (key, row) {
            if i < self.components.len() {
                self.components.remove(i);
                self.changed = true;
            }
        }
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (AXIS, FieldValue::Choice { selected, .. }) => self.axis = selected.min(2),
            (ELEMENT, FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.line = None;
                }
                self.on_line = active;
            }
            _ => return,
        }
        self.changed = true;
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.refused = None;
        if !self.on_line {
            match top_component(cx, item) {
                Some(c) => self.toggle(c),
                None => self.refused = Some("err_asm_outside_active"),
            }
            return Flow::Continue;
        }
        match choose(cx, item) {
            Ok((c, _)) if c.element.and_then(|e| e.direction()).is_some() => {
                self.line = Some(c);
                self.on_line = false;
                self.changed = true;
            }
            Ok(_) => self.refused = Some("err_asm_mi_direction"),
            Err(key) => self.refused = Some(key),
        }
        Flow::Continue
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn overlay(&self) -> Overlay {
        Overlay {
            curves: self.edges.clone(),
            ..Overlay::default()
        }
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let found = self.work_out(cx)?;
        self.found = Some(Ok(found));
        if !self.held.is_empty() {
            return Err("err_asm_gap_held");
        }
        let moves = self.moves();
        // Equal already: no undo step.
        if moves.is_empty() {
            return Ok(Flow::Finish);
        }
        cx.doc.checkpoint();
        if let Some(p) = cx.doc.product_mut() {
            for (c, by) in moves {
                if let Some(at) = p.world(c) {
                    p.set_world(c, &at.then(&Transform::translation(by)));
                }
            }
        }
        refresh(cx);
        Ok(Flow::Finish)
    }
}
