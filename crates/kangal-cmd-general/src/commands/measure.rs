// SPDX-License-Identifier: AGPL-3.0-or-later
//! Measure Item and Measure Between (INSPECT): the dialog
//! opens at once with its selection boxes; every pick updates the readings.
//! Nothing is stored in the document unless Keep measure is checked: then OK
//! adds a `Measure` feature (measure.md "Keep measure"), and a double-click on
//! it opens the dialog again on its references. What is measured and shown is
//! `crate::measure`; this is only the dialog around it.

use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, Flow, ListRow, Overlay, Pick, Request, SelFilter,
    SelItem,
};
use crate::doc::{FeatureId, FeatureKind};
use crate::measure::{
    self, wall::WallReading, Element, MeasureDef, MeasureMode, MeasureReach, Report, Selection,
    Taken,
};

#[path = "measure_after.rs"]
mod after;
#[path = "measure_chain.rs"]
mod chain;

/// The Keep measure check box: offered in Part Design for a new measure (a
/// kept measure being redefined stays kept).
fn keep_row(in_sketch: bool, editing: Option<FeatureId>, keep: bool) -> Option<Field> {
    (!in_sketch && editing.is_none()).then_some(Field {
        key: "f_m_keep",
        value: FieldValue::Bool(keep),
    })
}

/// OK with Keep measure (or on a kept measure): the measure becomes, or
/// redefines, the feature `Measure.N` holding the boxes' references.
fn keep(
    cx: &mut Cx,
    editing: Option<FeatureId>,
    mut def: MeasureDef,
    held: &[&Held],
    axes: &AxesBox,
    after: &after::AfterList,
) -> Result<(), &'static str> {
    if held.iter().any(|h| h.element.is_none()) {
        return Err("err_measure_keep_empty");
    }
    def.references = held
        .iter()
        .map(|h| {
            h.item
                .as_ref()
                .and_then(crate::transformation::reference_of)
                .ok_or("err_measure_keep_ref")
        })
        .collect::<Result<Vec<_>, _>>()?;
    let system = axes.item.as_ref();
    def.axes = system.and_then(crate::transformation::reference_of);
    def.after = after.chosen();
    super::feature::commit(cx, editing, "Measure", FeatureKind::Measure(def));
    Ok(())
}

/// Part Design measures faces, edges, vertices, planes and the elements of
/// the sketches shown and whole bodies; the Sketcher measures
/// the curves and points of the sketch.
fn filter(in_sketch: bool, axes: &AxesBox) -> SelFilter {
    match (in_sketch, axes.active) {
        (true, _) => SelFilter::SketchGeometry,
        (false, true) => SelFilter::AxisSystem,
        (false, false) => SelFilter::Measurable,
    }
}

/// The selection mode rows of Measure Between, one per box (the
/// Selection 1 mode and Selection 2 mode lists).
const SELECTION_ROWS: [&str; 2] = ["f_m_selection_1", "f_m_selection_2"];

fn note(text: &'static str) -> Field {
    Field {
        key: "f_m_note",
        value: FieldValue::Info(text),
    }
}

/// One selection box: what it holds and what that is as the model is now.
#[derive(Default)]
struct Held {
    item: Option<SelItem>,
    pick: Option<Pick>,
    element: Option<measure::Element>,
}

impl Held {
    fn set(&mut self, cx: &Cx, item: Option<SelItem>) {
        self.item = item;
        self.update(cx);
    }

    /// Resolves the item again (after an update of the model); an item that
    /// no longer exists empties the box.
    fn update(&mut self, cx: &Cx) {
        self.element = self.item.as_ref().and_then(|i| measure::element_of(cx, i));
        // A box that is measured always names what it holds: a face whose name
        // gives no pick shows its feature rather than nothing.
        self.pick = self.item.as_ref().and_then(|i| {
            measure::pick_of(cx, i).or(match i {
                SelItem::Sub { feature, .. } => Some(Pick::Feature(*feature)),
                _ => None,
            })
        });
        if self.element.is_none() || self.pick.is_none() {
            self.item = None;
            self.pick = None;
            self.element = None;
        }
    }

    fn clear(&mut self) {
        *self = Held::default();
    }
}

/// The Axis system box: the axes coordinates, directions and components are
/// given in; empty: the part's own.
#[derive(Default)]
struct AxesBox {
    item: Option<SelItem>,
    frame: Option<kangal_kernel::geom::Frame>,
    active: bool,
}

const AXES: &str = "f_m_axes";
/// The extent along the axes.
const SIZES: [&str; 3] = ["f_m_size_x", "f_m_size_y", "f_m_size_z"];

impl AxesBox {
    fn set(&mut self, cx: &Cx, item: Option<SelItem>) {
        self.item = item;
        self.update(cx);
    }

    fn update(&mut self, cx: &Cx) {
        let item = self.item.as_ref();
        self.frame = item.and_then(|i| measure::axes_of(&cx.doc, &cx.build, i));
        if self.frame.is_none() {
            self.item = None;
        }
    }

    fn row(&self, cx_in_sketch: bool) -> Option<Field> {
        (!cx_in_sketch).then_some(Field {
            key: AXES,
            value: FieldValue::Slot {
                filled: self.item.as_ref().and_then(|i| match i {
                    SelItem::Feature(id) => Some(Pick::Feature(*id)),
                    SelItem::Frame(frame) => Some(Pick::Frame(*frame)),
                    _ => None,
                }),
                active: self.active,
            },
        })
    }

    /// A click on the box, or on the active box (it empties).
    fn set_slot(&mut self, filled: Option<Pick>, active: bool) {
        self.active = active;
        if filled.is_none() {
            self.item = None;
            self.frame = None;
        }
    }
}

/// Measure Item: the readings of one element.
#[derive(Default)]
pub struct MeasureItem {
    in_sketch: bool,
    held: Held,
    axes: AxesBox,
    /// The number format of the last readings, for a change of the axes.
    decimals: Option<crate::units::NumberFormat>,
    report: Report,
    /// Keep measure is checked.
    keep: bool,
    /// The kept measure being redefined.
    editing: Option<FeatureId>,
    after: after::AfterList,
    /// Where the element was clicked: the wall there is read.
    at: Option<glam::DVec3>,
    wall: WallReading,
    /// Under More: the thinnest wall of the face; a flat face without its
    /// holes.
    least: bool,
    filled: bool,
    /// The rows of the element that stand under More.
    details: Vec<Field>,
}

const LEAST: &str = "f_m_wall_look";
const FILLED: &str = "f_m_filled";

impl MeasureItem {
    /// The dialog on the kept measure `id` (a double-click on it).
    pub fn edit(cx: &Cx, id: FeatureId, def: &MeasureDef) -> Self {
        let mut c = MeasureItem {
            keep: true,
            editing: Some(id),
            after: after::AfterList::of(def.after),
            ..Default::default()
        };
        let item = def
            .references
            .first()
            .and_then(crate::transformation::item_of);
        c.held.set(cx, item);
        let axes = def.axes.as_ref().and_then(crate::transformation::item_of);
        c.axes.set(cx, axes);
        c.recompute(cx.options.reading_format());
        c
    }

    fn recompute(&mut self, decimals: crate::units::NumberFormat) {
        self.decimals = Some(decimals);
        self.report = self
            .held
            .element
            .as_ref()
            .map(|e| measure::item_in(e, self.axes.frame, decimals))
            .unwrap_or_default();
        self.details = (self.held.element.as_ref())
            .map(|e| measure::details(e, self.axes.frame, self.filled))
            .unwrap_or_default();
    }

    /// The wall at the clicked place, worked out with the preview: on a large
    /// body it takes a moment.
    fn read_wall(&mut self, decimals: crate::units::NumberFormat) {
        let (Some(e @ Element::Face { .. }), Some(at)) = (&self.held.element, self.at) else {
            return;
        };
        if self.wall.read(e, at, self.least) {
            self.wall.add_to(&mut self.report, decimals);
            if self.least {
                let rows = self.wall.add_least(&mut self.report, decimals);
                self.details.splice(0..0, rows);
            }
        }
    }

    /// The choices of a face under More.
    fn choices(&self) -> Vec<Field> {
        let mut rows = Vec::new();
        let Some(e) = &self.held.element else {
            return rows;
        };
        let mut choice = |key, on| {
            rows.push(Field {
                key,
                value: FieldValue::Bool(on),
            })
        };
        if matches!(e, Element::Face { .. }) && self.at.is_some() {
            choice(LEAST, self.least);
        }
        if measure::has_holes(e) {
            choice(FILLED, self.filled);
        }
        rows
    }
}

impl Command for MeasureItem {
    fn id(&self) -> &'static str {
        "measure_item"
    }

    fn prompt(&self) -> &'static str {
        "prompt_measure_item"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(filter(self.in_sketch, &self.axes)),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.in_sketch = cx.active_sketch.is_some();
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let mut rows = vec![Field {
            key: "f_measure_item",
            value: FieldValue::Slot {
                filled: self.held.pick,
                active: !self.axes.active,
            },
        }];
        if self.held.element.is_none() {
            rows.push(note("m_select_one"));
        }
        // The size is what a whole body is measured for; of a face or an edge
        // it is a refinement.
        let whole = matches!(self.held.element, Some(Element::Body(_) | Element::Mesh(_)));
        let (sizes, readings): (Vec<Field>, Vec<Field>) = self
            .report
            .rows
            .iter()
            .copied()
            .partition(|r| !whole && SIZES.contains(&r.key));
        rows.extend(readings);
        rows.extend(keep_row(self.in_sketch, self.editing, self.keep));
        let axes = self.axes.row(self.in_sketch);
        let choices = self.choices();
        if axes.is_some() || !(sizes.is_empty() && choices.is_empty() && self.details.is_empty()) {
            rows.push(more_heading());
            rows.extend(axes);
            rows.extend(sizes);
            rows.extend(choices);
            rows.extend(self.details.iter().copied());
            rows.extend(self.after.row(self.keep && !self.in_sketch));
        }
        rows
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            after::AFTER => self.after.rows(),
            _ => Vec::new(),
        }
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        if key == after::AFTER {
            self.after.select(row);
        }
    }

    fn refined(&self) -> bool {
        self.axes.item.is_some() || self.least || self.filled
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_measure_item", FieldValue::Slot { filled, active }) => {
                if active {
                    self.axes.active = false;
                }
                if filled.is_none() {
                    self.held.clear();
                    self.at = None;
                    self.report = Report::default();
                    self.details = Vec::new();
                }
            }
            (LEAST, FieldValue::Bool(on)) => self.least = on,
            (FILLED, FieldValue::Bool(on)) => {
                self.filled = on;
                self.recompute(self.decimals.unwrap_or_else(metric));
            }
            (AXES, FieldValue::Slot { filled, active }) => {
                self.axes.set_slot(filled, active);
                self.recompute(self.decimals.unwrap_or_else(metric));
            }
            ("f_m_keep", FieldValue::Bool(on)) => self.keep = on,
            _ => {}
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if self.keep {
            let def = MeasureDef::new(MeasureMode::Item, Vec::new());
            keep(
                cx,
                self.editing,
                def,
                &[&self.held],
                &self.axes,
                &self.after,
            )?;
        }
        Ok(Flow::Finish)
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if self.axes.active {
            self.axes.set(cx, Some(item.clone()));
            // The next click measures again.
            self.axes.active = false;
        } else {
            self.held.set(cx, Some(item.clone()));
            self.at = cx.pick_at;
        }
        self.recompute(cx.options.reading_format());
        Flow::Continue
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.held.update(cx);
        self.axes.update(cx);
        self.after.sync(cx, self.editing);
        let decimals = cx.options.reading_format();
        self.recompute(decimals);
        self.read_wall(decimals);
    }

    fn overlay(&self) -> Overlay {
        self.report.overlay.clone()
    }

    fn held(&self) -> Vec<SelItem> {
        self.held.item.iter().cloned().collect()
    }

    fn adopt(&mut self, cx: &mut Cx, items: Vec<SelItem>) {
        // Between's first element is the item.
        if let Some(first) = items.into_iter().next() {
            self.pick(cx, &first);
        }
    }
}

/// The number format before any reading was made.
fn metric() -> crate::units::NumberFormat {
    crate::units::NumberFormat::metric(crate::command::READING_DECIMALS)
}

/// Measure Between: the minimum distance between two elements, its closest
/// points, the angle between them where it is defined.
#[derive(Default)]
pub struct MeasureBetween {
    in_sketch: bool,
    held: [Held; 2],
    /// The box the next pick fills.
    active: usize,
    report: Report,
    /// How each element is taken: as it is bounded, as the unbounded
    /// geometry it lies on, by its centre or its middle.
    selection: [Selection; 2],
    /// The least or the greatest distance.
    reach: MeasureReach,
    axes: AxesBox,
    /// What was selected before the command, still to be offered to it: a
    /// feature that was just made is not taken for its body.
    offered: Vec<SelItem>,
    /// The number format of the last readings (the view's label), for a
    /// change of the selection mode.
    decimals: Option<crate::units::NumberFormat>,
    /// Keep measure is checked.
    keep: bool,
    /// The kept measure being redefined.
    editing: Option<FeatureId>,
    after: after::AfterList,
    chain: chain::Chain,
}

const BOXES: [&str; 2] = ["f_m_first", "f_m_second"];
const REACH: &str = "f_m_reach";

impl MeasureBetween {
    /// The dialog on the kept measure `id` (a double-click on it).
    pub fn edit(cx: &Cx, id: FeatureId, def: &MeasureDef) -> Self {
        let mut c = MeasureBetween {
            keep: true,
            editing: Some(id),
            after: after::AfterList::of(def.after),
            active: 1,
            selection: def.selection,
            reach: def.reach,
            ..Default::default()
        };
        let axes = def.axes.as_ref().and_then(crate::transformation::item_of);
        c.axes.set(cx, axes);
        for (h, r) in c.held.iter_mut().zip(&def.references) {
            h.set(cx, crate::transformation::item_of(r));
        }
        c.recompute(cx.options.reading_format());
        c
    }

    fn recompute(&mut self, decimals: crate::units::NumberFormat) {
        self.decimals = Some(decimals);
        self.report = self.report_of(&self.held, decimals);
    }

    fn report_of(&self, held: &[Held; 2], decimals: crate::units::NumberFormat) -> Report {
        match (&held[0].element, &held[1].element) {
            (Some(a), Some(b)) => {
                let taken = Taken {
                    selection: self.selection,
                    reach: self.reach,
                    axes: self.axes.frame,
                };
                measure::between_as(&taken, a, b, decimals)
            }
            _ => Report::default(),
        }
    }
}

impl Command for MeasureBetween {
    fn id(&self) -> &'static str {
        "measure_between"
    }

    fn prompt(&self) -> &'static str {
        "prompt_measure_between"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(filter(self.in_sketch, &self.axes)),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.in_sketch = cx.active_sketch.is_some();
        self.offered = cx.selection.clone();
        // The selection modes used last (a kept measure has its own).
        if self.editing.is_none() {
            self.selection = cx.memory.measure_selection;
        }
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        // Each box after its selection mode.
        let mut rows = Vec::new();
        for i in 0..2 {
            rows.push(Field {
                key: SELECTION_ROWS[i],
                value: FieldValue::Choice {
                    options: Selection::OPTIONS,
                    selected: self.selection[i].index(),
                },
            });
            rows.push(Field {
                key: BOXES[i],
                value: FieldValue::Slot {
                    filled: self.held[i].pick,
                    active: self.active == i && !self.axes.active,
                },
            });
        }
        if self.held.iter().any(|h| h.element.is_none()) {
            rows.push(note("m_select_two"));
        }
        rows.extend(self.report.rows.iter().copied());
        rows.extend(self.chain.total(&self.report));
        rows.extend(keep_row(self.in_sketch, self.editing, self.keep));
        rows.push(more_heading());
        if self.editing.is_none() {
            rows.push(Field {
                key: chain::CHAIN,
                value: FieldValue::Bool(self.chain.on),
            });
        }
        rows.push(Field {
            key: REACH,
            value: FieldValue::Choice {
                options: MeasureReach::OPTIONS,
                selected: usize::from(!self.reach.is_least()),
            },
        });
        rows.extend(self.axes.row(self.in_sketch));
        rows.extend(self.after.row(self.keep && !self.in_sketch));
        rows
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            after::AFTER => self.after.rows(),
            _ => Vec::new(),
        }
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        if key == after::AFTER {
            self.after.select(row);
        }
    }

    fn refined(&self) -> bool {
        !self.reach.is_least() || self.axes.item.is_some() || self.chain.on
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if self.editing.is_none() {
            cx.memory.measure_selection = self.selection;
        }
        if self.keep {
            let def = MeasureDef {
                selection: self.selection,
                reach: self.reach,
                ..MeasureDef::new(MeasureMode::Between, Vec::new())
            };
            // A chain waiting for its next element keeps what it measured.
            let waits = self.chain.links().next().is_some() && self.held[1].element.is_none();
            let depth = cx.doc.undo_depth();
            let mut pairs: Vec<&[Held; 2]> = self.chain.links().collect();
            if !waits {
                pairs.push(&self.held);
            }
            for [a, b] in pairs {
                if let Err(e) = keep(
                    cx,
                    self.editing,
                    def.clone(),
                    &[a, b],
                    &self.axes,
                    &self.after,
                ) {
                    // All of them or none.
                    cx.doc.roll_back_to(depth);
                    return Err(e);
                }
            }
            if cx.doc.undo_depth() > depth + 1 {
                cx.doc.fold_undo_since(depth);
            }
        }
        Ok(Flow::Finish)
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_m_keep", FieldValue::Bool(on)) => {
                self.keep = on;
                return;
            }
            (chain::CHAIN, FieldValue::Bool(on)) => {
                self.chain.set(on);
                return;
            }
            (REACH, FieldValue::Choice { selected, .. }) => {
                self.reach = match selected {
                    0 => MeasureReach::Least,
                    _ => MeasureReach::Greatest,
                };
                self.recompute(self.decimals.unwrap_or_else(metric));
                return;
            }
            (AXES, FieldValue::Slot { filled, active }) => {
                self.axes.set_slot(filled, active);
                self.recompute(self.decimals.unwrap_or_else(metric));
                return;
            }
            (_, FieldValue::Choice { selected, .. }) if SELECTION_ROWS.contains(&key) => {
                let i = usize::from(key == SELECTION_ROWS[1]);
                if let Some(selection) = Selection::from_index(selected) {
                    self.selection[i] = selection;
                    self.recompute(self.decimals.unwrap_or_else(metric));
                }
                return;
            }
            _ => {}
        }
        let Some(i) = BOXES.iter().position(|k| *k == key) else {
            return;
        };
        if let FieldValue::Slot { filled, active } = value {
            if active {
                self.active = i;
                self.axes.active = false;
            }
            if filled.is_none() {
                self.held[i].clear();
                self.report = Report::default();
                if i == 0 {
                    self.chain.clear();
                }
            }
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let Some(at) = self.offered.iter().position(|o| o == item) {
            self.offered.remove(at);
            if matches!(item, SelItem::Feature(id) if cx.build.shape(*id).is_some()) {
                return Flow::Continue;
            }
        }
        if self.editing.is_none() {
            cx.memory.measure_selection = self.selection;
        }
        if self.axes.active {
            self.axes.set(cx, Some(item.clone()));
            self.axes.active = false;
            self.recompute(cx.options.reading_format());
            return Flow::Continue;
        }
        let i = self.active;
        if i == 1 {
            self.chain.go_on(cx, &mut self.held, &self.report);
        }
        self.held[i].set(cx, Some(item.clone()));
        // The first box passes on to the second; the second keeps taking
        // picks, so one element is measured against others in turn.
        if i == 0 && self.held[0].element.is_some() {
            self.active = 1;
        }
        self.recompute(cx.options.reading_format());
        Flow::Continue
    }

    fn sync(&mut self, cx: &mut Cx) {
        for h in &mut self.held {
            h.update(cx);
        }
        self.axes.update(cx);
        self.after.sync(cx, self.editing);
        let decimals = cx.options.reading_format();
        let mut chain = std::mem::take(&mut self.chain);
        chain.sync(cx, |held| self.report_of(held, decimals));
        self.chain = chain;
        self.recompute(decimals);
    }

    fn overlay(&self) -> Overlay {
        self.chain.overlay(self.report.overlay.clone())
    }

    fn held(&self) -> Vec<SelItem> {
        let boxes = self.held.iter().filter_map(|h| h.item.clone());
        self.chain.held().chain(boxes).collect()
    }
}
