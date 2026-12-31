// SPDX-License-Identifier: AGPL-3.0-or-later
//! Define Multi Instantiation and Fast Multi Instantiation (docs/design/
//! assembly-structure.md, product-drawing-options.md): copies of a
//! component along a direction, in rows and columns or around an axis. The
//! direction or axis is the product's or an element picked (an edge, the
//! axis of a bore, the normal of a face). The copies show before OK.

use super::asm_pick::{choose, choose_stored, slot, Chosen};
use super::kept_rows;
use crate::asm_constraint::{refresh, Element, ElementRef};
use crate::asm_flexible::AsBuilt;
use crate::asm_follow::settle::settle;
use crate::asm_follow::{places, ProductFeature, Row, RowMotion, Spaced};
use crate::asm_requests::{Layout, MultiSettings, MOST_COPIES};
use crate::clash::parts_below;
use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::params::ParamRef;
use crate::product::{component_of, constraint_item, constraint_of};
use crate::product::{is_root_item, part_of, view_id, ComponentId, Placement};
use kangal_kernel::geom::Mesh;
use kangal_kernel::transform::Transform;

/// The directions of Define Multi Instantiation: the product's axes.
pub const MI_AXES: &[&str] = &["asm_mi_axis_x", "asm_mi_axis_y", "asm_mi_axis_z"];

/// What the spacing or the angle typed is.
const MI_GIVEN: &[&str] = &["asm_mi_given_spacing", "asm_mi_given_total"];

/// The copies stay a row in the tree; the places without one.
const KEEP: &str = "f_asm_mi_keep";
const LEFT_OUT: &str = "f_asm_mi_left_out";

/// The most copies the preview draws; OK makes them all.
const MOST_SHOWN: usize = 200;

/// Loose copies of `of` at the places the settings ask for, `line` being
/// the element picked. One undo step. The new components.
fn instantiate(
    cx: &mut Cx,
    of: &[ComponentId],
    settings: &MultiSettings,
    line: Option<Element>,
) -> Result<Vec<ComponentId>, &'static str> {
    let mut trial = cx.doc.product().ok_or("err_asm_not_product")?.clone();
    let spaced = Spaced {
        settings: *settings,
        line: None,
    };
    let mut made = Vec::new();
    for (_, worlds) in places::spaced(&trial, of, &spaced, line)? {
        for (c, world) in of.iter().zip(worlds) {
            let id = trial.copy_component(*c, Placement::IDENTITY);
            let id = id.ok_or("err_asm_mi_component")?;
            trial.set_world(id, &world);
            made.push(id);
        }
    }
    cx.doc.checkpoint();
    if let Some(p) = cx.doc.product_mut() {
        *p = trial;
    }
    cx.selection = made
        .iter()
        .map(|&id| SelItem::Feature(view_id(id, 0)))
        .collect();
    Ok(made)
}

/// What a box for components shows.
pub(super) fn components_shown(list: &[ComponentId]) -> Option<Pick> {
    match list {
        [] => None,
        [c] => Some(Pick::Feature(view_id(*c, 0))),
        more => Some(Pick::Several(more.len())),
    }
}

/// `mesh` with what `more` shows, moved by `t`.
pub(super) fn add_moved(mesh: &mut Mesh, more: &Mesh, t: &Transform) {
    let first = mesh.edge_of.iter().max().map_or(0, |e| e + 1);
    let mut more = more.moved(t);
    more.edge_of.iter_mut().for_each(|e| *e += first);
    mesh.join(more);
}

/// `asm_multi_instantiation`: Define Multi Instantiation; `asm_row_edit`:
/// the same dialog on a row there is.
pub struct MultiInstantiation {
    components: Vec<ComponentId>,
    settings: MultiSettings,
    /// The element that gives the direction or the axis instead.
    line: Option<Chosen>,
    /// That of the row edited, kept while it cannot be found.
    lost_line: Option<ElementRef>,
    /// The box the next pick fills: the element's, not the components'.
    on_line: bool,
    refused: Option<&'static str>,
    /// Define as default: Fast Multi Instantiation uses these values.
    default: bool,
    /// The copies stay a row in the tree (asm_follow/).
    keep: bool,
    /// The places left out, as typed.
    left_out: String,
    /// The row that is edited.
    editing: Option<Row>,
    /// Opened to edit one.
    edits: bool,
}

impl Default for MultiInstantiation {
    fn default() -> Self {
        MultiInstantiation {
            components: Vec::new(),
            settings: MultiSettings::default(),
            line: None,
            lost_line: None,
            on_line: false,
            refused: None,
            default: false,
            keep: true,
            left_out: String::new(),
            editing: None,
            edits: false,
        }
    }
}

impl MultiInstantiation {
    pub fn new() -> Self {
        Self::default()
    }

    /// `asm_row_edit`.
    pub fn edit() -> Self {
        MultiInstantiation {
            edits: true,
            ..Self::default()
        }
    }

    /// The row edited follows the pattern of a part.
    fn on_pattern(&self) -> bool {
        let motion = self.editing.as_ref().map(|r| &r.motion);
        matches!(motion, Some(RowMotion::Pattern(_)))
    }

    /// The element picked.
    fn picked(&self) -> Option<Element> {
        self.line.as_ref()?.element
    }

    /// Reads the row selected.
    fn open(&mut self, cx: &Cx) -> Result<(), &'static str> {
        let p = cx.doc.product().ok_or("err_asm_not_product")?;
        let ids = cx.selection.iter().filter_map(|item| match item {
            SelItem::Feature(f) => constraint_of(*f),
            _ => None,
        });
        let id = ids.last().ok_or("err_row_pick")?;
        if let Some(ProductFeature::Twin(_)) = p.feature_of(id) {
            return Err("err_row_twin");
        }
        let row = p.row(id).ok_or("err_row_pick")?;
        self.components = row.of.clone();
        self.keep = true;
        let places = row.left_out.iter().map(|k| row.place_text(*k));
        self.left_out = places.collect::<Vec<_>>().join(", ");
        if let RowMotion::Spaced(s) = &row.motion {
            self.settings = s.settings;
            self.line = s.line.as_ref().and_then(|e| {
                // An element that is gone leaves the box empty.
                choose_stored(cx, e).ok().map(|(chosen, _)| chosen)
            });
            self.lost_line = s.line.clone().filter(|_| self.line.is_none());
        }
        self.editing = Some(row.clone());
        Ok(())
    }

    /// The row as the dialog stands, to be made or in place of the one
    /// edited.
    fn row(&self) -> Result<Row, &'static str> {
        let motion = match &self.editing {
            Some(r) if self.on_pattern() => r.motion.clone(),
            _ => RowMotion::Spaced(Spaced {
                settings: self.settings,
                line: (self.line.as_ref().map(|l| l.reference.clone()))
                    .or_else(|| self.lost_line.clone()),
            }),
        };
        let mut row = Row {
            id: 0,
            name: String::new(),
            of: self.components.clone(),
            motion,
            copies: Vec::new(),
            left_out: Vec::new(),
        };
        row.left_out = row.places_of(&self.left_out).ok_or("err_row_places")?;
        if let Some(old) = &self.editing {
            row.id = old.id;
            row.name = old.name.clone();
            row.copies = old.copies.clone();
        }
        Ok(row)
    }

    /// Makes or changes the row and brings its copies to their places.
    fn settle_row(&self, cx: &mut Cx) -> Result<(u64, usize, Vec<String>), &'static str> {
        let row = self.row()?;
        let mut trial = cx.doc.product().ok_or("err_asm_not_product")?.clone();
        let copied = |c: &ComponentId| trial.copied_in(*c).is_some() || trial.is_image(*c);
        if row.of.iter().any(copied) {
            return Err("err_row_of_copy");
        }
        let id = match self.editing.as_ref().map(|r| r.id) {
            Some(id) => {
                *trial.row_mut(id).ok_or("err_row_pick")? = row;
                id
            }
            None => trial.add_feature("Pattern", |id, name| {
                ProductFeature::Row(Row { id, name, ..row })
            }),
        };
        let built = AsBuilt::of(cx).ok_or("err_asm_not_product")?;
        // The places are worked out once by themselves, for what is wrong
        // with them.
        if let Some(row) = trial.row(id) {
            let places = places::of_row(&trial, row, &cx.constraints.followed, &built)?;
            if self.editing.is_some() && places.is_none() {
                return Err("err_row_part_gone");
            }
        }
        let done = settle(&mut trial, &cx.constraints.followed, &built);
        let row = trial.row(id).ok_or("err_row_pick")?;
        let made = row.copies.len() * row.of.len();
        cx.doc.checkpoint();
        if let Some(p) = cx.doc.product_mut() {
            *p = trial;
        }
        refresh(cx);
        Ok((id, made, done.lost))
    }
}

fn row(key: &'static str, value: FieldValue) -> Field {
    Field { key, value }
}

fn count(value: i64) -> FieldValue {
    FieldValue::Integer {
        value,
        min: 1,
        max: MOST_COPIES,
    }
}

fn choice(options: &'static [&'static str], selected: usize) -> FieldValue {
    FieldValue::Choice { options, selected }
}

impl Command for MultiInstantiation {
    fn id(&self) -> &'static str {
        if self.edits {
            "asm_row_edit"
        } else {
            "asm_multi_instantiation"
        }
    }

    fn prompt(&self) -> &'static str {
        if self.edits && !self.on_line {
            "prompt_asm_row_edit"
        } else if self.on_line {
            "prompt_asm_mi_element"
        } else {
            "prompt_asm_multi_instantiation"
        }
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

    fn held(&self) -> Vec<SelItem> {
        self.components
            .iter()
            .map(|&c| SelItem::Feature(view_id(c, 0)))
            .chain(self.line.as_ref().map(|l| l.item.clone()))
            .collect()
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.doc.product().ok_or("err_asm_not_product")?;
        if self.edits {
            self.open(cx)?;
            return Ok(Flow::Continue);
        }
        self.settings = cx.memory.multi_instantiation;
        // What is selected comes as picks (`Session::run`).
        kept_rows::recall(cx, self, &[KEEP]);
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let s = &self.settings;
        let around = s.layout == Layout::Around;
        let mut out = vec![row(
            "f_component",
            FieldValue::Slot {
                filled: components_shown(&self.components),
                active: !self.on_line && !self.edits,
            },
        )];
        if self.on_pattern() {
            out.push(row(LEFT_OUT, FieldValue::Edit));
            return out;
        }
        out.extend([
            row("f_asm_mi_layout", choice(Layout::KEYS, s.layout.index())),
            row("f_asm_mi_count", count(s.count)),
        ]);
        out.push(if around {
            row("f_asm_mi_angle", FieldValue::Angle(s.angle))
        } else {
            row("f_asm_mi_spacing", FieldValue::Length(s.spacing))
        });
        out.push(row(
            "f_asm_mi_given",
            choice(MI_GIVEN, usize::from(s.total)),
        ));
        out.push(row("f_asm_mi_axis", choice(MI_AXES, s.axis)));
        out.push(row(
            "f_asm_mi_element",
            slot(self.line.as_ref(), self.on_line),
        ));
        out.push(row("f_asm_mi_reverse", FieldValue::Bool(s.reverse)));
        if around {
            out.push(row("f_asm_mi_turned", FieldValue::Bool(s.turned)));
        }
        if s.layout == Layout::Grid {
            out.extend([
                row("f_asm_mi_rows", count(s.rows)),
                row("f_asm_mi_row_spacing", FieldValue::Length(s.row_spacing)),
                row("f_asm_mi_row_axis", choice(MI_AXES, s.row_axis)),
                row("f_asm_mi_row_reverse", FieldValue::Bool(s.row_reverse)),
            ]);
        }
        if !self.edits {
            out.push(row(KEEP, FieldValue::Bool(self.keep)));
        }
        out.push(row(LEFT_OUT, FieldValue::Edit));
        if !self.edits {
            out.push(row("f_asm_mi_default", FieldValue::Bool(self.default)));
        }
        out
    }

    fn field_enabled(&self, key: &str) -> bool {
        match key {
            "f_asm_mi_axis" => self.line.is_none(),
            // The copies there are belong to their originals.
            "f_component" => !self.edits,
            LEFT_OUT => self.keep,
            _ => true,
        }
    }

    fn text(&self, key: &str, _lang: crate::i18n::Lang) -> String {
        match key {
            LEFT_OUT => self.left_out.clone(),
            _ => String::new(),
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if key == LEFT_OUT {
            let before = std::mem::replace(&mut self.left_out, text.trim().to_owned());
            if let Err(why) = self.row() {
                self.left_out = before;
                return Err(why);
            }
        }
        Ok(())
    }

    fn param_target(&self, key: &str) -> Option<ParamRef> {
        let id = self.editing.as_ref()?.id;
        let path = match key {
            "f_asm_mi_count" => "Count",
            "f_asm_mi_spacing" => "Spacing",
            "f_asm_mi_angle" => "Angle",
            "f_asm_mi_rows" => "Rows",
            "f_asm_mi_row_spacing" => "RowSpacing",
            _ => return None,
        };
        Some(ParamRef::feature(constraint_item(id), path))
    }

    fn formula_row(&self, key: &str) -> Option<bool> {
        // A row must be there before a formula can give it a value.
        key.starts_with("f_asm_mi_")
            .then(|| self.param_target(key).is_some())
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        let s = &mut self.settings;
        match (key, value) {
            ("f_component", FieldValue::Slot { filled, active }) => {
                if filled.is_none() && !self.edits {
                    self.components.clear();
                }
                self.on_line = self.on_line && !active;
            }
            ("f_asm_mi_element", FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.line = None;
                    self.lost_line = None;
                }
                self.on_line = active;
            }
            ("f_asm_mi_layout", FieldValue::Choice { selected, .. }) => {
                let layout = Layout::from_index(selected);
                // Around an axis one gives the whole turn, else a spacing.
                if (layout == Layout::Around) != (s.layout == Layout::Around) {
                    s.total = layout == Layout::Around;
                }
                s.layout = layout;
            }
            ("f_asm_mi_count", FieldValue::Integer { value, .. }) => {
                s.count = value.clamp(1, MOST_COPIES)
            }
            ("f_asm_mi_rows", FieldValue::Integer { value, .. }) => {
                s.rows = value.clamp(1, MOST_COPIES)
            }
            ("f_asm_mi_spacing", FieldValue::Length(v)) if v.is_finite() => s.spacing = v,
            ("f_asm_mi_row_spacing", FieldValue::Length(v)) if v.is_finite() => s.row_spacing = v,
            ("f_asm_mi_angle", FieldValue::Angle(v)) if v.is_finite() => s.angle = v,
            ("f_asm_mi_given", FieldValue::Choice { selected, .. }) => s.total = selected == 1,
            ("f_asm_mi_axis", FieldValue::Choice { selected, .. }) => s.axis = selected.min(2),
            ("f_asm_mi_row_axis", FieldValue::Choice { selected, .. }) => {
                s.row_axis = selected.min(2)
            }
            ("f_asm_mi_reverse", FieldValue::Bool(b)) => s.reverse = b,
            ("f_asm_mi_row_reverse", FieldValue::Bool(b)) => s.row_reverse = b,
            ("f_asm_mi_turned", FieldValue::Bool(b)) => s.turned = b,
            ("f_asm_mi_default", FieldValue::Bool(b)) => self.default = b,
            (KEEP, FieldValue::Bool(b)) => self.keep = b,
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.refused = None;
        if self.on_line {
            match choose(cx, item) {
                Ok((c, _)) if c.element.as_ref().and_then(places::line_of).is_some() => {
                    self.line = Some(c);
                    self.lost_line = None;
                    self.on_line = false;
                }
                Ok(_) => self.refused = Some("err_asm_mi_direction"),
                Err(key) => self.refused = Some(key),
            }
            return Flow::Continue;
        }
        if self.edits {
            return Flow::Continue;
        }
        if let SelItem::Feature(f) | SelItem::Sub { feature: f, .. } = item {
            let c = component_of(*f);
            // The component just below the product picked in: a part of a
            // sub-product document copies that instance.
            if !is_root_item(*f) && cx.doc.product().is_some_and(|p| p.component(c).is_some()) {
                // Clicked again it leaves the list.
                match self.components.iter().position(|k| *k == c) {
                    Some(i) => drop(self.components.remove(i)),
                    None => self.components.push(c),
                }
            }
        }
        Flow::Continue
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn preview(&self, cx: &Cx) -> Option<Mesh> {
        let p = cx.doc.product()?;
        if self.on_pattern() {
            return None;
        }
        let row = self.row().ok()?;
        let RowMotion::Spaced(spaced) = &row.motion else {
            return None;
        };
        let left_out: &[_] = if self.keep { &row.left_out } else { &[] };
        let places = places::spaced(p, &row.of, spaced, self.picked()).ok()?;
        let shapes = &cx.build.shapes;
        // All copies share the solids of the parts.
        let mut solids = Vec::new();
        let mut drawn: Vec<(Transform, Vec<Mesh>)> = Vec::new();
        for &c in &row.of {
            let parts = parts_below(p, shapes, c);
            let of = shapes
                .iter()
                .filter(|s| parts.contains(&part_of(s.feature)));
            let meshes = of.map(|s| cx.build.preview_of(s, &mut solids)).collect();
            drawn.push((p.world(c)?.inverse(), meshes));
        }
        let mut mesh = Mesh::default();
        let shown = places.iter().filter(|(key, _)| !left_out.contains(key));
        for (_, worlds) in shown.take(MOST_SHOWN) {
            for ((back, meshes), to) in drawn.iter().zip(worlds) {
                for one in meshes {
                    add_moved(&mut mesh, one, &back.then(to));
                }
            }
        }
        (!mesh.tris.is_empty()).then_some(mesh)
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if self.components.is_empty() {
            return Err("err_asm_mi_component");
        }
        let mut lost = Vec::new();
        let made = if self.keep {
            let (id, made, gone) = self.settle_row(cx)?;
            lost = gone;
            cx.selection = vec![SelItem::Feature(constraint_item(id))];
            made
        } else {
            instantiate(cx, &self.components, &self.settings, self.picked())?.len()
        };
        if !self.edits {
            kept_rows::remember(cx, self, &[KEEP]);
            if self.default {
                cx.memory.multi_instantiation = self.settings;
            }
        }
        cx.note = Some(match lost.is_empty() {
            true => ("note_asm_instances_made", made.to_string()),
            false => ("note_asm_row_lost", lost.join(", ")),
        });
        Ok(Flow::Finish)
    }
}

/// `asm_fast_multi_instantiation`: the selected component copied at once
/// with the values Define Multi Instantiation keeps as default; with
/// nothing selected, a box to pick it.
#[derive(Default)]
pub struct FastMultiInstantiation {
    component: Option<ComponentId>,
}

impl FastMultiInstantiation {
    pub fn new() -> Self {
        Self::default()
    }

    fn run(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let c = self.component.ok_or("err_asm_mi_component")?;
        let s = cx.memory.multi_instantiation;
        let made = instantiate(cx, &[c], &s, None)?;
        cx.note = Some(("note_asm_instances_made", made.len().to_string()));
        Ok(Flow::Finish)
    }
}

impl Command for FastMultiInstantiation {
    fn id(&self) -> &'static str {
        "asm_fast_multi_instantiation"
    }

    fn prompt(&self) -> &'static str {
        "prompt_asm_fast_multi_instantiation"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Component),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let p = cx.doc.product().ok_or("err_asm_not_product")?;
        let picked = cx.selection.iter().find_map(|item| match item {
            SelItem::Feature(f) | SelItem::Sub { feature: f, .. } if !is_root_item(*f) => {
                p.component(component_of(*f)).map(|c| c.id)
            }
            _ => None,
        });
        if let Some(c) = picked {
            self.component = Some(c);
            return self.run(cx);
        }
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        vec![Field {
            key: "f_component",
            value: FieldValue::Slot {
                filled: self.component.map(|c| Pick::Feature(view_id(c, 0))),
                active: true,
            },
        }]
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let ("f_component", FieldValue::Slot { filled: None, .. }) = (key, value) {
            self.component = None;
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let SelItem::Feature(f) | SelItem::Sub { feature: f, .. } = item {
            let c = component_of(*f);
            if !is_root_item(*f) && cx.doc.product().is_some_and(|p| p.component(c).is_some()) {
                self.component = Some(c);
                return self.run(cx).unwrap_or(Flow::Continue);
            }
        }
        Flow::Continue
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.run(cx)
    }
}
