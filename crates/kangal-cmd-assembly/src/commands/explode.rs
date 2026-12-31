// SPDX-License-Identifier: AGPL-3.0-or-later
//! Explode (`asm_explode`, Explode of the Move group): the
//! components of a product spread out so that each can be seen, by the
//! rule of `explode::spread` (docs/design/assembly.md "Explode").
//!
//! The dialog shows the result at once: the placements of the document
//! move while it is open, inside one undo step taken when it starts. OK
//! keeps that step (none when nothing moved); Cancel rolls it back, so the
//! components are where they were and nothing in the document changed.

use super::asm_multi::MI_AXES;
use super::asm_pick::{choose, slot, Chosen};
use super::kept_rows;
use crate::asm_flexible::{inner_id, Inner};
use crate::command::{
    Command, Cx, Field, FieldValue, Flow, Overlay, Pick, Request, SelFilter, SelItem,
};
use crate::explode::{spread, Depth, Piece, Way};
use crate::product::{
    component_of, is_context_item, is_root_item, part_of, root_item, view_id, ComponentId,
    LinkKind, Product, Source,
};
use glam::DVec3;
use kangal_kernel::transform::Transform;
use std::collections::HashMap;

/// The Depth choices, in list order.
const DEPTHS: &[&str] = &["explode_all_levels", "explode_first_level"];
/// The Type choices (Constrained is open), and along one direction.
const TYPES: &[&str] = &["explode_3d", "explode_2d", "explode_axis"];
/// The rows kept from one run to the next.
const KEPT: &[&str] = &["f_explode_paths"];

/// The command `asm_explode`.
pub struct Explode {
    /// The product exploded: `None` for the product itself, else a
    /// sub-product of its own.
    target: Option<ComponentId>,
    depth: usize,
    /// 0 in space, 1 in a plane, 2 along a direction.
    way: usize,
    /// The plane's normal or the direction: the product's axis, or that of
    /// an element picked.
    axis: usize,
    line: Option<Chosen>,
    on_line: bool,
    /// Along a direction: one after another at even steps.
    stacked: bool,
    /// The path of each component is drawn, from where it was.
    paths: bool,
    trails: Vec<[DVec3; 2]>,
    refused: Option<&'static str>,
    factor: f64,
    /// The undo depth before the command's step; `None` before `begin`.
    base: Option<usize>,
    /// The product when the command started.
    start: Option<Product>,
    /// The centre of each component's box (with what it holds) then.
    centres: HashMap<ComponentId, DVec3>,
    moved: bool,
}

impl Default for Explode {
    fn default() -> Self {
        Explode {
            target: None,
            depth: 0,
            way: 0,
            axis: 2,
            line: None,
            on_line: false,
            stacked: false,
            paths: false,
            trails: Vec::new(),
            refused: None,
            factor: 1.0,
            base: None,
            start: None,
            centres: HashMap::new(),
            moved: false,
        }
    }
}

/// The centre of the box of every component of `p` around the solids the
/// view shows of it and of what it holds (in the frame of the product).
pub(super) fn centres(cx: &Cx, p: &Product) -> HashMap<ComponentId, DVec3> {
    let mut boxes: HashMap<ComponentId, (DVec3, DVec3)> = HashMap::new();
    for s in &cx.build.shapes {
        let mut at = component_of(s.feature);
        if is_context_item(s.feature) || p.component(at).is_none() {
            continue;
        }
        let below = cx.constraints.paths.path(part_of(s.feature)).first();
        let Some((lo, hi)) = s.mesh.bounds() else {
            continue;
        };
        let mut join = |c: ComponentId| {
            boxes
                .entry(c)
                .and_modify(|b| *b = (b.0.min(lo), b.1.max(hi)))
                .or_insert((lo, hi));
        };
        if let Some(&child) = below {
            join(inner_id(at, child));
        }
        loop {
            join(at);
            match p.parent_of(at) {
                Some(parent) => at = parent,
                None => break,
            }
        }
    }
    boxes
        .into_iter()
        .map(|(c, (lo, hi))| (c, (lo + hi) / 2.0))
        .collect()
}

impl Explode {
    pub fn new() -> Self {
        Self::default()
    }

    fn depth(&self) -> Depth {
        if self.depth == 1 {
            Depth::FirstLevel
        } else {
            Depth::AllLevels
        }
    }

    fn way(&self) -> Way {
        let picked = self.line.as_ref().and_then(|l| l.element?.direction());
        let d = picked
            .and_then(DVec3::try_normalize)
            .unwrap_or(DVec3::AXES[self.axis.min(2)]);
        match (self.way, self.stacked) {
            (1, _) => Way::InPlane(d),
            (2, true) => Way::Stacked(d),
            (2, false) => Way::Along(d),
            _ => Way::Space,
        }
    }

    fn piece(&self, p: &Product, id: ComponentId, fixed: bool) -> Piece<ComponentId> {
        Piece {
            key: id,
            centre: self
                .centres
                .get(&id)
                .copied()
                .unwrap_or_else(|| p.world(id).map_or(DVec3::ZERO, |t| t.translation)),
            fixed,
            children: Vec::new(),
        }
    }

    /// The components inside instance `c` of a product document, the
    /// instance made flexible.
    fn inside(&self, p: &Product, c: ComponentId) -> Vec<Piece<ComponentId>> {
        let inner = p.component(c).map_or(&[][..], |k| &k.inner);
        inner
            .iter()
            .map(|m| self.piece(p, inner_id(c, m.component), false))
            .collect()
    }

    /// The pieces of product `owner` of `p` (`None`: the product itself).
    /// A component of the product's own lists its children, a flexible
    /// instance its own components; an instance of a part is one piece.
    fn pieces(&self, p: &Product, owner: Option<ComponentId>) -> Vec<Piece<ComponentId>> {
        if let Some(c) = owner.filter(|&c| p.is_flexible(c)) {
            return self.inside(p, c);
        }
        let Some(list) = p.children(owner) else {
            return Vec::new();
        };
        list.iter()
            .map(|c| Piece {
                children: match &c.source {
                    Source::Component { .. } => self.pieces(p, Some(c.id)),
                    Source::Document(_) => self.inside(p, c.id),
                },
                ..self.piece(p, c.id, p.fixed_in(owner, c.id))
            })
            .collect()
    }

    /// The instances of product documents that open up: the one exploded,
    /// and at all levels those below the product exploded.
    fn opened(&self, p: &Product, inner: &Inner) -> Vec<ComponentId> {
        let below = |mut c: ComponentId| loop {
            match p.parent_of(c) {
                found if found == self.target => return true,
                Some(up) => c = up,
                None => return false,
            }
        };
        inner
            .keys()
            .copied()
            .filter(|&c| self.target == Some(c) || (self.depth() == Depth::AllLevels && below(c)))
            .collect()
    }

    /// Puts every component back where it was, then spreads the target.
    /// The instances that open up become flexible (asm_flexible.rs): their
    /// documents, and the other instances of them, stay as they are.
    fn apply(&mut self, cx: &mut Cx) {
        let Some(mut p) = self.start.clone() else {
            return;
        };
        let inner = &cx.constraints.inner;
        for c in self.opened(&p, inner) {
            if !p.is_flexible(c) {
                p.set_flexible(c, &inner[&c], true);
            }
        }
        let pieces = self.pieces(&p, self.target);
        let offsets = spread(&pieces, self.depth(), self.way(), self.factor);
        self.trails = offsets
            .iter()
            .filter(|(_, v)| v.length() > 1e-9)
            .filter_map(|(c, v)| {
                let from = *self.centres.get(c)?;
                Some([from, from + *v])
            })
            .collect();
        self.moved = offsets.iter().any(|(_, v)| v.length() > 1e-12);
        let at: Vec<(ComponentId, Transform)> = offsets
            .iter()
            .filter_map(|(c, v)| Some((*c, p.world(*c)?.then(&Transform::translation(*v)))))
            .collect();
        for (c, t) in &at {
            p.set_world(*c, t);
        }
        if let Some(now) = cx.doc.product_mut() {
            *now = p;
        }
    }

    /// The pick of `item`: the product it names, a sub-product of the
    /// product's own, or the product that holds a part instance.
    fn take(&mut self, p: &Product, item: &SelItem) -> bool {
        let (SelItem::Feature(f) | SelItem::Sub { feature: f, .. }) = item else {
            return false;
        };
        if is_root_item(*f) {
            self.target = None;
            return true;
        }
        let c = component_of(*f);
        let Some(comp) = p.component(c) else {
            return false;
        };
        match &comp.source {
            Source::Component { .. } => self.target = Some(c),
            Source::Document(d) if p.link(d).is_some_and(|l| l.kind == LinkKind::Product) => {
                self.target = Some(c);
            }
            Source::Document(_) => self.target = p.parent_of(c),
        }
        true
    }
}

impl Command for Explode {
    fn id(&self) -> &'static str {
        "asm_explode"
    }

    fn prompt(&self) -> &'static str {
        "prompt_explode"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(if self.on_line {
                SelFilter::AsmElement
            } else {
                SelFilter::Component
            }),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let Some(p) = cx.doc.product() else {
            return Ok(Flow::Continue);
        };
        self.start = Some(p.clone());
        self.centres = centres(cx, p);
        self.base = Some(cx.doc.undo_depth());
        cx.doc.checkpoint();
        kept_rows::recall(cx, self, KEPT);
        self.apply(cx);
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let shown = match self.target {
            None => Pick::Feature(root_item()),
            Some(c) => Pick::Feature(view_id(c, 0)),
        };
        let mut out = vec![
            Field {
                key: "f_explode_depth",
                value: FieldValue::Choice {
                    options: DEPTHS,
                    selected: self.depth,
                },
            },
            Field {
                key: "f_explode_selection",
                value: FieldValue::Slot {
                    filled: Some(shown),
                    active: !self.on_line,
                },
            },
            Field {
                key: "f_explode_type",
                value: FieldValue::Choice {
                    options: TYPES,
                    selected: self.way,
                },
            },
        ];
        if self.way > 0 {
            out.push(Field {
                key: "f_explode_axis",
                value: FieldValue::Choice {
                    options: MI_AXES,
                    selected: self.axis,
                },
            });
            out.push(Field {
                key: "f_explode_element",
                value: slot(self.line.as_ref(), self.on_line),
            });
        }
        if self.way == 2 {
            out.push(Field {
                key: "f_explode_stacked",
                value: FieldValue::Bool(self.stacked),
            });
        }
        out.push(Field {
            key: "f_explode_factor",
            value: FieldValue::Number(self.factor),
        });
        out.push(Field {
            key: "f_explode_paths",
            value: FieldValue::Bool(self.paths),
        });
        out
    }

    fn field_enabled(&self, key: &str) -> bool {
        key != "f_explode_axis" || self.line.is_none()
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_explode_type", FieldValue::Choice { selected, .. }) if selected < TYPES.len() => {
                self.way = selected;
                self.on_line = self.on_line && selected > 0;
            }
            ("f_explode_axis", FieldValue::Choice { selected, .. }) => self.axis = selected.min(2),
            ("f_explode_element", FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.line = None;
                }
                self.on_line = active;
            }
            ("f_explode_stacked", FieldValue::Bool(b)) => self.stacked = b,
            ("f_explode_paths", FieldValue::Bool(b)) => self.paths = b,
            ("f_explode_depth", FieldValue::Choice { selected, .. }) if selected < DEPTHS.len() => {
                self.depth = selected
            }
            // An empty box explodes the product itself.
            ("f_explode_selection", FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.target = None;
                }
                self.on_line = self.on_line && !active;
            }
            ("f_explode_factor", FieldValue::Number(v)) if v.is_finite() => {
                self.factor = v.clamp(0.0, MAX_FACTOR)
            }
            _ => {}
        }
    }

    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        self.set_field(key, value);
        self.apply(cx);
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.refused = None;
        if self.on_line {
            match choose(cx, item) {
                Ok((c, _)) if c.element.and_then(|e| e.direction()).is_some() => {
                    self.line = Some(c);
                    self.on_line = false;
                    self.apply(cx);
                }
                Ok(_) => self.refused = Some("err_asm_mi_direction"),
                Err(key) => self.refused = Some(key),
            }
            return Flow::Continue;
        }
        let Some(p) = cx.doc.product() else {
            return Flow::Continue;
        };
        if self.take(p, item) {
            self.apply(cx);
        }
        Flow::Continue
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn overlay(&self) -> Overlay {
        Overlay {
            curves: if self.paths {
                self.trails.clone()
            } else {
                Vec::new()
            },
            ..Overlay::default()
        }
    }

    fn cancel(&mut self, cx: &mut Cx) -> bool {
        match self.base.take() {
            Some(b) => {
                cx.doc.roll_back_to(b);
                true
            }
            None => false,
        }
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        kept_rows::remember(cx, self, KEPT);
        // Nothing moved: no undo step is left.
        if let Some(b) = self.base.take() {
            if !self.moved {
                cx.doc.roll_back_to(b);
            }
        }
        Ok(Flow::Finish)
    }
}

/// The largest factor taken: ten times the distances from the centres.
const MAX_FACTOR: f64 = 10.0;
