// SPDX-License-Identifier: AGPL-3.0-or-later
//! The dialogs of the specification tree operations (docs/design/
//! features.md §15): Reorder, Deactivate / Activate (with the children or
//! parents they take along) and Delete with dependents. They follow the
//! dialog rules of the project (§11): they open at once with selection
//! boxes filled from the selection, an empty box is never an error while
//! the dialog is open, OK says what is missing and is refused with a reason
//! when the values cannot be carried out. Each OK is one undo step.

use super::feature::{self, Outcome};
use crate::body::{Detail, Failure, Word};
use crate::command::{
    Command, Cx, Field, FieldValue, Flow, ListRow, Pick, Request, SelFilter, SelItem,
};
use crate::doc::FeatureId;
use crate::i18n::Lang;
use crate::tree_ops::ReorderPlan;

/// What a box of features shows: one feature, or how many.
fn slot_of(ids: &[FeatureId], active: bool) -> FieldValue {
    FieldValue::Slot {
        filled: match ids {
            [] => None,
            [one] => Some(Pick::Feature(*one)),
            more => Some(Pick::Several(more.len())),
        },
        active,
    }
}

/// The selected features, in selection order.
fn selected(cx: &Cx) -> Vec<FeatureId> {
    cx.selected_features().collect()
}

/// List rows naming features (the children or parents of a dialog).
fn rows(key: &'static str, ids: &[FeatureId]) -> Vec<ListRow> {
    ids.iter()
        .map(|&id| ListRow {
            key,
            items: vec![Pick::Feature(id)],
            text: None,
        })
        .collect()
}

// ---- Reorder -----------------------------------------------------------------

/// The note row of Reorder.
const REORDER_NOTE: &str = "f_reorder_state";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ReorderSlot {
    Feature,
    After,
}

/// Reorder... (the Reorder dialog): the feature to move and the
/// feature (or body: first in it) it is to follow.
pub struct Reorder {
    feature: Option<FeatureId>,
    after: Option<FeatureId>,
    active: ReorderSlot,
    outcome: Outcome<ReorderPlan>,
}

impl Reorder {
    pub fn new() -> Self {
        Reorder {
            feature: None,
            after: None,
            active: ReorderSlot::Feature,
            outcome: Outcome::Missing("err_reorder_no_feature"),
        }
    }

    fn compute(&self, cx: &Cx) -> Outcome<ReorderPlan> {
        let Some(feature) = self.feature else {
            return Outcome::Missing("err_reorder_no_feature");
        };
        let Some(after) = self.after else {
            return Outcome::Missing("err_reorder_no_after");
        };
        Outcome::of(cx.doc.plan_reorder(feature, after))
    }
}

impl Default for Reorder {
    fn default() -> Self {
        Self::new()
    }
}

impl Command for Reorder {
    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(self.outcome.ready().map(|_| ()))
    }

    fn id(&self) -> &'static str {
        "reorder"
    }

    fn prompt(&self) -> &'static str {
        match self.active {
            ReorderSlot::Feature if self.feature.is_none() => "prompt_reorder_feature",
            ReorderSlot::After if self.after.is_none() => "prompt_reorder_after",
            _ => "prompt_reorder_ok",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::TreeNode),
            point: false,
            dialog: true,
        }
    }

    fn held(&self) -> Vec<SelItem> {
        self.feature.map(SelItem::Feature).into_iter().collect()
    }

    fn fields(&self) -> Vec<Field> {
        let mut rows = vec![
            Field {
                key: "f_reorder_feature",
                value: slot_of(
                    &self.feature.into_iter().collect::<Vec<_>>(),
                    self.active == ReorderSlot::Feature,
                ),
            },
            Field {
                key: "f_reorder_after",
                value: slot_of(
                    &self.after.into_iter().collect::<Vec<_>>(),
                    self.active == ReorderSlot::After,
                ),
            },
        ];
        rows.extend(feature::note_row(REORDER_NOTE, self.outcome.failure()));
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        feature::note_text(key, REORDER_NOTE, self.outcome.failure(), lang)
    }

    fn sync(&mut self, cx: &mut Cx) {
        for b in [&mut self.feature, &mut self.after] {
            if b.is_some_and(|id| cx.doc.feature(id).is_none()) {
                *b = None;
            }
        }
        self.outcome = self.compute(cx);
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        let FieldValue::Slot { filled, active } = value else {
            return;
        };
        let slot = match key {
            "f_reorder_feature" => ReorderSlot::Feature,
            "f_reorder_after" => ReorderSlot::After,
            _ => return,
        };
        let held = match filled {
            Some(Pick::Feature(id)) => Some(id),
            _ => None,
        };
        match slot {
            ReorderSlot::Feature => self.feature = held,
            ReorderSlot::After => self.after = held,
        }
        if active {
            self.active = slot;
        }
    }

    fn pick(&mut self, _cx: &mut Cx, item: &SelItem) -> Flow {
        let SelItem::Feature(id) = item else {
            return Flow::Continue;
        };
        match self.active {
            ReorderSlot::Feature => {
                self.feature = Some(*id);
                self.active = ReorderSlot::After;
            }
            ReorderSlot::After => self.after = Some(*id),
        }
        Flow::Continue
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.outcome = self.compute(cx);
        let plan = self.outcome.ready()?.clone();
        let mut trial = cx.doc.without_history();
        trial.apply_reorder(&plan);
        if trial.state != cx.doc.state {
            cx.doc.checkpoint();
            cx.doc.apply_reorder(&plan);
        }
        if let Some(&moved) = plan.moved.last() {
            cx.select_only(moved);
        }
        Ok(Flow::Finish)
    }
}

// ---- Deactivate / Activate -------------------------------------------------------

/// The note row of Deactivate and Activate.
const ACTIVATION_NOTE: &str = "f_deact_state";

/// Deactivate (and Activate): the features to switch, the features they
/// take along (Deactivate: the active children; Activate: the deactivated
/// parents) and the check box "Deactivate all children" / "Activate all
/// parents" (on by default). With nothing to take along, the command does
/// its work at once without a dialog.
pub struct Activation {
    /// `true` for Activate.
    activate: bool,
    targets: Vec<FeatureId>,
    /// The features taken along, as of the last update.
    along: Vec<FeatureId>,
    /// The targets `along` was worked out for (Deactivate).
    listed_for: Option<Vec<FeatureId>>,
    all: bool,
    /// Activate only: the deactivated children, as of the last update, and
    /// the check box "Activate all children" (on by default).
    children: Vec<FeatureId>,
    all_children: bool,
    /// Why the box cannot be carried out, as of the last update.
    note: Option<Failure>,
}

impl Activation {
    pub fn new(activate: bool) -> Self {
        Activation {
            activate,
            targets: Vec::new(),
            along: Vec::new(),
            listed_for: None,
            all: true,
            children: Vec::new(),
            all_children: true,
            note: None,
        }
    }

    /// Can `id` be switched by this command?
    fn suits(&self, cx: &Cx, id: FeatureId) -> bool {
        match cx.doc.feature(id) {
            Some(f) if self.activate => f.deactivated,
            Some(f) => !f.deactivated && cx.doc.can_deactivate(id),
            None => false,
        }
    }

    /// Brings the list and the note up to date. Deactivate lists the
    /// children, then the features that would fail without naming the
    /// targets ([`Document::deactivation_breaks`], worked out again only
    /// when the targets change).
    fn update(&mut self, cx: &Cx) {
        if self.activate {
            self.along = cx.doc.activation_parents(&self.targets);
            self.children = cx.doc.activation_children(&self.targets);
        } else {
            self.children = Vec::new();
            if self.listed_for.as_deref() != Some(&self.targets[..]) {
                let mut along = cx.doc.deactivation_children(&self.targets);
                let off: Vec<FeatureId> = self.targets.iter().chain(&along).copied().collect();
                let breaks = cx.doc.deactivation_breaks(&cx.build, &off);
                for b in breaks {
                    if !along.contains(&b) {
                        along.push(b);
                    }
                }
                along.sort_by_key(|&f| cx.doc.index(f));
                self.along = along;
                self.listed_for = Some(self.targets.clone());
            }
        }
        self.note = self.targets.iter().any(|&id| !self.suits(cx, id)).then(|| {
            Failure::from(if self.activate {
                "err_act_kind"
            } else {
                "err_deact_kind"
            })
        });
        if self.note.is_none() {
            self.note = self.held_by_formula(cx);
        }
    }

    /// What would be switched.
    fn switched(&self) -> Vec<FeatureId> {
        let mut ids = self.targets.clone();
        if self.all {
            ids.extend(&self.along);
        }
        if self.activate && self.all_children {
            ids.extend(&self.children);
        }
        ids
    }

    /// A formula, a rule or a table says whether one of them is there: it
    /// would switch it back at once.
    fn held_by_formula(&self, cx: &Cx) -> Option<Failure> {
        let (id, by) = cx.doc.switched_by(&self.switched())?;
        let name = cx.doc.feature(id).map(|f| f.name.clone());
        Some(Failure {
            key: "err_switched",
            detail: Some(Detail(vec![
                Word::Feature {
                    id,
                    name: name.unwrap_or_default(),
                },
                Word::Sep(": "),
                Word::Raw(by),
            ])),
        })
    }

    fn keys(&self) -> (&'static str, &'static str, &'static str, &'static str) {
        if self.activate {
            ("f_act_objects", "f_act_parents", "f_act_all", "tree_parent")
        } else {
            (
                "f_deact_objects",
                "f_deact_children",
                "f_deact_all",
                "tree_child",
            )
        }
    }

    fn apply(&self, cx: &mut Cx) {
        let ids = self.switched();
        cx.doc.checkpoint();
        cx.doc.set_deactivated(&ids, !self.activate);
    }
}

impl Command for Activation {
    fn id(&self) -> &'static str {
        if self.activate {
            "activate"
        } else {
            "deactivate"
        }
    }

    fn prompt(&self) -> &'static str {
        match (self.targets.is_empty(), self.activate) {
            (true, false) => "prompt_deactivate",
            (true, true) => "prompt_activate",
            (false, _) => "prompt_tree_ok",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::TreeNode),
            point: false,
            dialog: true,
        }
    }

    fn held(&self) -> Vec<SelItem> {
        self.targets
            .iter()
            .map(|&id| SelItem::Feature(id))
            .collect()
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.targets = selected(cx)
            .into_iter()
            .filter(|&id| self.suits(cx, id))
            .collect();
        self.update(cx);
        let is_alone = self.along.is_empty() && self.children.is_empty();
        if !self.targets.is_empty() && is_alone && self.note.is_none() {
            self.apply(cx);
            return Ok(Flow::Finish);
        }
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let (objects, list, all, _) = self.keys();
        let mut rows = vec![
            Field {
                key: objects,
                value: slot_of(&self.targets, true),
            },
            Field {
                key: list,
                value: FieldValue::List {
                    rows: self.along.len(),
                    selected: None,
                },
            },
            Field {
                key: all,
                value: FieldValue::Bool(self.all),
            },
        ];
        if self.activate {
            rows.push(Field {
                key: "f_act_children",
                value: FieldValue::List {
                    rows: self.children.len(),
                    selected: None,
                },
            });
            rows.push(Field {
                key: "f_act_all_children",
                value: FieldValue::Bool(self.all_children),
            });
        }
        rows.extend(feature::note_row(ACTIVATION_NOTE, self.note.as_ref()));
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        feature::note_text(key, ACTIVATION_NOTE, self.note.as_ref(), lang)
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        let (_, list, _, row) = self.keys();
        if key == list {
            rows(row, &self.along)
        } else if key == "f_act_children" {
            rows("tree_child", &self.children)
        } else {
            Vec::new()
        }
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.targets.retain(|&id| cx.doc.feature(id).is_some());
        self.update(cx);
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        let (objects, _, all, _) = self.keys();
        match value {
            FieldValue::Bool(on) if key == all => self.all = on,
            FieldValue::Bool(on) if key == "f_act_all_children" => self.all_children = on,
            FieldValue::Slot { filled: None, .. } if key == objects => self.targets.clear(),
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let SelItem::Feature(id) = item else {
            return Flow::Continue;
        };
        if !self.targets.contains(id) {
            if self.suits(cx, *id) && self.targets.iter().all(|&t| self.suits(cx, t)) {
                self.targets.push(*id);
            } else {
                self.targets = vec![*id];
            }
        }
        self.update(cx);
        Flow::Continue
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.update(cx);
        if self.targets.is_empty() {
            return Err(if self.activate {
                "err_act_none"
            } else {
                "err_deact_none"
            });
        }
        if let Some(f) = &self.note {
            return Err(f.key);
        }
        self.apply(cx);
        Ok(Flow::Finish)
    }
}

// ---- Delete with dependents ----------------------------------------------------------

/// The Delete dialog, opened when what is deleted has children: the
/// objects, the children that would be affected and "Delete all children"
/// (on by default). With it off the children stay and fail at update with a
/// broken reference. Dress-ups that also hold edges of features that stay
/// are listed apart: they stay and lose the deleted edges
/// (`Document::delete_kept`).
pub struct DeleteDialog {
    targets: Vec<FeatureId>,
    /// The children, as of the last update.
    children: Vec<FeatureId>,
    /// The dress-ups kept with fewer edges, as of the last update.
    kept: Vec<FeatureId>,
    all: bool,
    /// "Delete exclusive parents": the sketches and elements nothing else
    /// uses go too; which, as of the last update.
    with_parents: bool,
    parents: Vec<FeatureId>,
}

impl DeleteDialog {
    pub fn new() -> Self {
        DeleteDialog {
            targets: Vec::new(),
            children: Vec::new(),
            kept: Vec::new(),
            all: true,
            with_parents: false,
            parents: Vec::new(),
        }
    }
}

impl Default for DeleteDialog {
    fn default() -> Self {
        Self::new()
    }
}

impl Command for DeleteDialog {
    fn id(&self) -> &'static str {
        "delete"
    }

    fn prompt(&self) -> &'static str {
        if self.targets.is_empty() {
            "prompt_delete"
        } else {
            "prompt_tree_ok"
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::TreeNode),
            point: false,
            dialog: true,
        }
    }

    fn held(&self) -> Vec<SelItem> {
        self.targets
            .iter()
            .map(|&id| SelItem::Feature(id))
            .collect()
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.targets = selected(cx)
            .into_iter()
            .filter(|&id| cx.doc.deletable(id))
            .collect();
        self.all = (cx.options).flag(&kangal_core::options::table::DELETE_CHILDREN);
        self.refresh(cx);
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let mut fields = vec![
            Field {
                key: "f_delete_objects",
                value: slot_of(&self.targets, true),
            },
            Field {
                key: "f_delete_children",
                value: FieldValue::List {
                    rows: self.children.len(),
                    selected: None,
                },
            },
        ];
        if !self.kept.is_empty() {
            fields.push(Field {
                key: "f_delete_kept",
                value: FieldValue::List {
                    rows: self.kept.len(),
                    selected: None,
                },
            });
        }
        fields.push(Field {
            key: "f_delete_all",
            value: FieldValue::Bool(self.all),
        });
        if !self.parents.is_empty() {
            fields.extend([
                Field {
                    key: "f_delete_parents",
                    value: FieldValue::Bool(self.with_parents),
                },
                Field {
                    key: "f_delete_parents_list",
                    value: FieldValue::List {
                        rows: self.parents.len(),
                        selected: None,
                    },
                },
            ]);
        }
        fields
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            "f_delete_children" => rows("tree_child", &self.children),
            "f_delete_kept" => rows("tree_kept_dress_up", &self.kept),
            "f_delete_parents_list" => rows("tree_parent", &self.parents),
            _ => Vec::new(),
        }
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.targets.retain(|&id| cx.doc.feature(id).is_some());
        self.refresh(cx);
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_delete_all", FieldValue::Bool(on)) => self.all = on,
            ("f_delete_parents", FieldValue::Bool(on)) => self.with_parents = on,
            ("f_delete_objects", FieldValue::Slot { filled: None, .. }) => self.targets.clear(),
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let SelItem::Feature(id) = item {
            if cx.doc.deletable(*id) && !self.targets.contains(id) {
                self.targets.push(*id);
            }
        }
        self.refresh(cx);
        Flow::Continue
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if self.targets.is_empty() {
            return Err("err_delete_none");
        }
        cx.doc.checkpoint();
        let parents = if self.with_parents {
            cx.doc.exclusive_parents(&self.targets, self.all)
        } else {
            Vec::new()
        };
        cx.doc.delete_targets(&self.targets, self.all);
        cx.doc.delete_targets(&parents, false);
        cx.selection.clear();
        Ok(Flow::Finish)
    }
}

impl DeleteDialog {
    /// The children and the kept dress-ups of the targets as they are now.
    fn refresh(&mut self, cx: &Cx) {
        self.children = cx.doc.delete_children(&self.targets);
        self.kept = cx.doc.delete_kept(&self.targets);
        self.parents = cx.doc.exclusive_parents(&self.targets, self.all);
    }
}
