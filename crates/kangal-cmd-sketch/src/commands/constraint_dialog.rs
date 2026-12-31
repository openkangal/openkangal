// SPDX-License-Identifier: AGPL-3.0-or-later
//! Constraints Defined in Dialog Box: the elements in boxes, a tick for every
//! constraint that fits them (docs/design/sketch-dimensions.md).

use super::constraint::{
    applicable, as_pair, existing, existing_pair, line_distance_parallel, picked_ref, CHAIN,
};
use super::constraint_group::GroupRow;
use super::surplus;
use crate::auto_constraint;
use crate::command::{Command, Cx, Field, FieldValue, Flow, Request};
use crate::constrain::{measure, on_current_branch, settle_keeping_radii};
use crate::doc::FeatureId;
use crate::sketch::{ConstraintId, ConstraintKind, Ref, Sketch};

/// One constraint the dialog offers: dialog key, template, the existing
/// constraint of that kind on the selection, and whether it is ticked.
type Row = (&'static str, ConstraintKind, Option<ConstraintId>, bool);

/// Keys of the dialog's selection boxes.
const SLOTS: [&str; 3] = ["f_element_1", "f_element_2", "f_element_3"];
/// The box of all further elements, for three or more of a kind.
const MORE: &str = "f_element_more";
const MORE_COUNT: &str = "f_element_more_count";

#[derive(Default)]
pub struct ConstraintDialog {
    sketch: Option<FeatureId>,
    /// The sketch as it was when the dialog opened (it does not change while
    /// the dialog is open), for working out the offered constraints.
    snapshot: Option<Sketch>,
    /// What the selection boxes hold; the next pick fills `active`.
    slots: [Option<Ref>; 3],
    /// `SLOTS.len()`: the box of further elements.
    active: usize,
    /// What is picked beyond the boxes.
    more: Vec<Ref>,
    rows: Vec<Row>,
    /// What three or more elements of a kind can get together.
    groups: Vec<GroupRow>,
    /// A ticked size is one too many, and it stays a size nonetheless.
    too_many: bool,
    as_size: bool,
}

/// `kind` on the branch the geometry is on, a size at its measured value.
fn at_measure(sketch: &Sketch, kind: ConstraintKind) -> ConstraintKind {
    let mut kind = on_current_branch(sketch, kind);
    if let Some(v) = measure(sketch, &kind) {
        kind.set_value(v);
    }
    kind
}

impl ConstraintDialog {
    fn refs(&self) -> Vec<Ref> {
        let boxes = self.slots.iter().flatten().copied();
        boxes.chain(self.more.iter().copied()).collect()
    }

    /// The box of further elements is there while it holds some, and when
    /// the three boxes hold elements of one kind or a chain.
    fn takes_more(&self) -> bool {
        let full = self.slots.iter().all(Option::is_some);
        let chain = self.rows.iter().any(|r| r.0 == CHAIN);
        !self.more.is_empty() || (full && (chain || !self.groups.is_empty()))
    }

    /// The constraints that fit what the boxes hold, ticked where they exist.
    fn update_rows(&mut self) {
        let Some(sketch) = &self.snapshot else {
            return;
        };
        let refs = self.refs();
        self.rows = applicable(sketch, &refs)
            .into_iter()
            .map(|(key, kind)| {
                let found = existing(sketch, &kind);
                (key, kind, found, found.is_some())
            })
            .collect();
        self.groups = GroupRow::offered(sketch, &refs);
        self.look_for_surplus();
    }

    /// Whether a newly ticked size says what the sketch has already: tried on
    /// a copy.
    fn look_for_surplus(&mut self) {
        let ticked = |r: &&Row| r.2.is_none() && r.3 && r.1.value().is_some();
        let sizes: Vec<ConstraintKind> = (self.rows.iter().filter(ticked))
            .map(|r| r.1.clone())
            .collect();
        self.too_many = self.snapshot.as_ref().is_some_and(|sketch| {
            let mut trial = sketch.clone();
            sizes.into_iter().any(|kind| {
                let id = trial.constrain(at_measure(&trial, kind));
                auto_constraint::replace_implied(&mut trial, id);
                surplus::is_one(&trial, id)
            })
        });
    }

    /// The first empty box, or the last one when all are full.
    fn next_empty(&self) -> usize {
        self.slots
            .iter()
            .position(Option::is_none)
            .unwrap_or(SLOTS.len() - 1)
    }
}

impl Command for ConstraintDialog {
    fn id(&self) -> &'static str {
        "constraint_dialog"
    }

    fn prompt(&self) -> &'static str {
        if self.refs().is_empty() {
            "prompt_constraint_slots"
        } else {
            "prompt_constraint_dialog"
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(crate::command::SelFilter::SketchGeometry),
            dialog: true,
            ..Default::default()
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let sketch_id = cx.active_sketch.ok_or("err_select_to_constrain")?;
        self.sketch = Some(sketch_id);
        self.snapshot = cx.doc.sketch(sketch_id).cloned();
        // What is selected fills the boxes; nothing selected is fine.
        let mut picked = cx.selected_refs(sketch_id).into_iter();
        for (slot, r) in self.slots.iter_mut().zip(picked.by_ref()) {
            *slot = Some(r);
        }
        self.more = picked.collect();
        self.active = self.next_empty();
        self.update_rows();
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let slots = SLOTS.iter().enumerate().map(|(i, key)| Field {
            key,
            value: FieldValue::Slot {
                filled: self.slots[i].map(crate::command::Pick::Sketch),
                active: self.active == i,
            },
        });
        let rows = self.rows.iter().map(|(key, _, _, wanted)| Field {
            key,
            value: FieldValue::Bool(*wanted),
        });
        let mut more = Vec::new();
        if self.takes_more() {
            let row = |key, value| Field { key, value };
            more.push(row(
                MORE,
                FieldValue::Slot {
                    filled: (self.more.first().copied()).map(crate::command::Pick::Sketch),
                    active: self.active == SLOTS.len(),
                },
            ));
            more.push(row(MORE_COUNT, FieldValue::Count(self.more.len())));
        }
        let groups = self.groups.iter().map(|g| Field {
            key: g.key,
            value: FieldValue::Bool(g.wanted),
        });
        let question = self.too_many.then(|| surplus::row(self.as_size));
        (slots.chain(more).chain(rows).chain(question))
            .chain(groups)
            .collect()
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if key == surplus::ROW {
            if let FieldValue::Choice { selected, .. } = value {
                self.as_size = selected == 1;
            }
            return;
        }
        if let Some(i) = SLOTS.iter().position(|k| *k == key) {
            if let FieldValue::Slot { filled, .. } = value {
                self.active = i;
                if filled.is_none() && self.slots[i].is_some() {
                    self.slots[i] = None;
                    self.update_rows();
                }
            }
            return;
        }
        if key == MORE {
            if let FieldValue::Slot { filled, .. } = value {
                self.active = SLOTS.len();
                if filled.is_none() && !self.more.is_empty() {
                    self.more.clear();
                    self.update_rows();
                }
            }
            return;
        }
        if let (Some(row), FieldValue::Bool(v)) =
            (self.groups.iter_mut().find(|g| g.key == key), value)
        {
            row.wanted = v;
            return;
        }
        if let (Some(row), FieldValue::Bool(v)) = (self.rows.iter_mut().find(|r| r.0 == key), value)
        {
            row.3 = v;
            self.look_for_surplus();
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &crate::command::SelItem) -> Flow {
        let Some(r) = picked_ref(item) else {
            return Flow::Continue;
        };
        if self.slots.contains(&Some(r)) {
            return Flow::Continue;
        }
        if let Some(id) = self.sketch {
            self.snapshot = cx.doc.sketch(id).cloned();
        }
        if self.active != SLOTS.len() && self.more.contains(&r) {
            // It is held already, as every element is that was selected
            // before the dialog: it must not push another out of its box.
            return Flow::Continue;
        }
        if self.active == SLOTS.len() {
            // A further element picked again leaves the box.
            match self.more.iter().position(|m| *m == r) {
                Some(k) => drop(self.more.remove(k)),
                None => self.more.push(r),
            }
            self.update_rows();
            return Flow::Continue;
        }
        self.slots[self.active] = Some(r);
        self.active = self.next_empty();
        self.update_rows();
        Flow::Continue
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let Some(sketch_id) = self.sketch else {
            return Ok(Flow::Finish);
        };
        if self.refs().is_empty() {
            return Err("err_select_to_constrain");
        }
        if self.rows.is_empty() && self.groups.is_empty() {
            return Err("err_nothing_to_constrain");
        }
        // The dialog's elements are not selected any more after
        // OK, so the next tool does not take them as its preselection.
        cx.selection.clear();
        let changes = self
            .rows
            .iter()
            .any(|(_, _, found, wanted)| found.is_some() != *wanted)
            || self.groups.iter().any(GroupRow::changes);
        if !changes {
            return Ok(Flow::Finish);
        }
        cx.doc.checkpoint();
        let Some(sketch) = cx.doc.sketch_mut(sketch_id) else {
            return Ok(Flow::Finish);
        };
        let mut implied = Vec::new();
        for (_, template, found, wanted) in &self.rows {
            match (found, wanted) {
                (Some(_), false) if as_pair(sketch, template).is_some() => {
                    for id in existing_pair(sketch, template).into_iter().flatten() {
                        sketch.unconstrain(id);
                    }
                }
                (Some(id), false) => {
                    sketch.unconstrain(*id);
                }
                (None, true) => {
                    if let Some(ends) = as_pair(sketch, template) {
                        for kind in ends {
                            if existing(sketch, &kind).is_none() {
                                let kind = on_current_branch(sketch, kind);
                                let id = sketch.constrain(kind);
                                settle_keeping_radii(sketch, id);
                            }
                        }
                        continue;
                    }
                    let kind = at_measure(sketch, template.clone());
                    let parallel = line_distance_parallel(sketch, &kind);
                    let id = sketch.constrain(kind);
                    // The stronger constraint replaces the weaker one it
                    // implies.
                    auto_constraint::replace_implied(sketch, id);
                    if !self.as_size && surplus::is_one(sketch, id) {
                        surplus::set(sketch, id, false);
                        continue;
                    }
                    implied.extend(parallel);
                    settle_keeping_radii(sketch, id);
                }
                _ => {}
            }
        }
        for kind in implied {
            auto_constraint::add(sketch, kind);
        }
        let refs = self.refs();
        for row in &self.groups {
            row.apply(sketch, &refs);
        }
        Ok(Flow::Finish)
    }
}
