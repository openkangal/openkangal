// SPDX-License-Identifier: AGPL-3.0-or-later
//! Add, Remove, Intersect and Assemble: one dialog for the four boolean
//! features between bodies, also used to redefine one (docs/design/
//! features.md §12).
//!
//! The dialog opens at once with two boxes: the body to operate (filled from
//! the selection when a body or a feature of one is selected) and the target
//! body (by default the In Work Object's body, or the main body when that is
//! the operated one). An empty box is never an error while the dialog is open;
//! OK says what is missing. Values that cannot make the feature (the same body
//! twice, the main body operated, a body already operated, a cycle, an
//! operated body without material) are said in the note row and refuse OK. The
//! preview is the operated body's solid, drawn through the model like a pad's
//! tool. OK makes the new feature the In Work Object, in its target body,
//! always.

use super::feature::{self, Outcome};
use crate::build::{body_sign, combine_bodies};
use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem,
};
use crate::doc::{BooleanOp, Document, FeatureId, FeatureKind};
use crate::i18n::Lang;
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;
use std::sync::Arc;

/// The note row: why the values cannot make the feature.
const NOTE: &str = "f_bool_state";

/// Which box the next pick fills.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Slot {
    Body,
    Target,
    /// Further bodies operated on the same target (under More).
    Others,
}

/// The Operation list of a redefined boolean, in `BooleanOp::ALL` order.
pub const OPERATIONS: &[&str] = &[
    "f_bool_add",
    "f_bool_remove",
    "f_bool_intersect",
    "f_bool_assemble",
];

/// The target of an operation of `operated` when none is chosen: the In
/// Work Object's body, or the main body when that is the operated one.
pub(super) fn default_target(cx: &Cx, operated: Option<FeatureId>) -> Option<FeatureId> {
    let in_work = cx.doc.in_work_body();
    if in_work.is_some() && in_work == operated {
        cx.doc.main_body()
    } else {
        in_work
    }
}

/// Why `bodies` cannot be operated into `target` by features of `kind`
/// (`editing` is the one being redefined); `None` when they can.
pub(super) fn refusal(
    doc: &Document,
    editing: Option<FeatureId>,
    bodies: &[FeatureId],
    target: FeatureId,
    kind: impl Fn(FeatureId) -> FeatureKind,
) -> Option<&'static str> {
    for &body in bodies {
        if body == target {
            return Some("err_bool_self");
        }
        if Some(body) == doc.main_body() {
            return Some("err_bool_main");
        }
        if doc.operated_by(body).is_some_and(|b| Some(b) != editing) {
            return Some("err_bool_used");
        }
    }
    if (1..bodies.len()).any(|i| bodies[..i].contains(&bodies[i])) {
        return Some("err_bool_twice");
    }
    // The feature as OK would write it must leave the update order without
    // a cycle.
    let mut trial = doc.without_history();
    for &body in bodies {
        match editing {
            Some(id) => {
                if let Some(f) = trial.feature_mut(id) {
                    f.kind = kind(body);
                }
                trial.move_to_end(id, target);
            }
            None => {
                trial.add_to(Some(target), "", kind(body));
            }
        }
    }
    (!trial.update_order().1.is_empty()).then_some("err_bool_cycle")
}

/// Writes the operations `features` (base name and kind) into `target` as
/// one undo step, or redefines `editing` as the first of them, and selects
/// the last. `body` is the first one operated.
pub(super) fn commit(
    cx: &mut Cx,
    editing: Option<FeatureId>,
    target: FeatureId,
    features: &[(&str, FeatureKind)],
    body: FeatureId,
) {
    cx.doc.checkpoint();
    let mut last = editing;
    for (base, kind) in features {
        match editing {
            Some(id) => {
                if let Some(f) = cx.doc.feature_mut(id) {
                    f.kind = kind.clone();
                }
                cx.doc.move_to_end(id, target);
            }
            None => last = Some(cx.doc.add_to(Some(target), base, kind.clone())),
        }
    }
    let Some(last) = last else { return };
    // The result is in work: a new boolean always, a redefined one
    // when the body in work is the one it now consumes, so the next feature
    // goes after it and not into a body whose solid is no longer shown. The
    // undo checkpoint above holds the previous In Work Object.
    if editing.is_none() || cx.doc.in_work_body() == Some(body) {
        cx.doc.set_in_work(last);
    }
    cx.select_only(last);
    cx.committed = Some(last);
}

/// The Add / Remove / Intersect / Assemble dialog.
pub struct BooleanCommand {
    op: BooleanOp,
    editing: Option<FeatureId>,
    /// The operated body.
    body: Option<FeatureId>,
    /// The target body as chosen; `None` takes the default.
    target: Option<FeatureId>,
    /// More bodies for the same target: each gets a feature of its own
    /// after the first one's, in one undo step (a new boolean only).
    others: Vec<FeatureId>,
    active: Slot,
    /// What the values make, as of the last update: the operated body's
    /// mesh, or why not.
    outcome: Outcome<Mesh>,
}

impl BooleanCommand {
    pub fn new(op: BooleanOp) -> Self {
        BooleanCommand {
            op,
            editing: None,
            body: None,
            target: None,
            others: Vec::new(),
            active: Slot::Body,
            outcome: Outcome::Missing("err_bool_no_body"),
        }
    }

    /// Redefines the boolean feature `id` (its body is the target).
    pub fn edit(cx: &Cx, id: FeatureId) -> Option<Self> {
        let (op, body) = cx.doc.feature(id)?.kind.boolean()?;
        Some(BooleanCommand {
            editing: Some(id),
            body: Some(body),
            target: cx.doc.body_of(id),
            active: Slot::Target,
            ..Self::new(op)
        })
    }

    /// The key of the operated body's box (its label: Add, Remove, ...).
    fn body_key(&self) -> &'static str {
        match self.op {
            BooleanOp::Add => "f_bool_add",
            BooleanOp::Remove => "f_bool_remove",
            BooleanOp::Intersect => "f_bool_intersect",
            BooleanOp::Assemble => "f_bool_assemble",
        }
    }

    /// The key of the target's box: From for Remove, To otherwise.
    fn target_key(&self) -> &'static str {
        match self.op {
            BooleanOp::Remove => "f_bool_from",
            _ => "f_bool_to",
        }
    }

    /// The target body: as chosen, else the In Work Object's body, or the
    /// main body when the in-work body is the operated one.
    fn target(&self, cx: &Cx) -> Option<FeatureId> {
        self.target.or_else(|| default_target(cx, self.body))
    }

    /// What the dialog's values make now.
    fn compute(&self, cx: &Cx) -> Outcome<Mesh> {
        let Some(body) = self.body else {
            return Outcome::Missing("err_bool_no_body");
        };
        let Some(target) = self.target(cx) else {
            return Outcome::Missing("err_bool_no_target");
        };
        let bodies: Vec<FeatureId> = [body].into_iter().chain(self.others.clone()).collect();
        let kind = |body| self.op.kind(body);
        if let Some(key) = refusal(&cx.doc, self.editing, &bodies, target, kind) {
            return Outcome::Failed(key.into());
        }
        let mut mesh = Mesh::default();
        let mut note = None;
        let mut whole = match self.editing {
            Some(_) => cx.build.input(&cx.doc, self.editing),
            None => cx.build.body(target),
        };
        for &body in &bodies {
            let Some(solid) = cx.build.body(body) else {
                return Outcome::Failed("err_bool_body_empty".into());
            };
            mesh.join(preview_mesh(&solid.solid));
            // Said of the first that changes nothing. Whether the operation
            // goes through is the update's business.
            let negative = body_sign(&cx.doc, body, None) == Some(false);
            let (before, tool) = (whole.as_deref(), Some(&*solid));
            whole = combine_bodies(&cx.doc, self.op, before, tool, negative, &mut note)
                .ok()
                .map(Arc::new);
            if whole.is_none() {
                break;
            }
        }
        match note {
            Some(note) => Outcome::Noted(mesh, note),
            None => Outcome::Made(mesh),
        }
    }

    fn slot(&self, filled: Option<FeatureId>, active: bool) -> FieldValue {
        FieldValue::Slot {
            filled: filled.map(Pick::Feature),
            active,
        }
    }
}

impl Command for BooleanCommand {
    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(self.outcome.ready().map(|_| ()))
    }

    fn id(&self) -> &'static str {
        self.op.command()
    }

    fn prompt(&self) -> &'static str {
        match self.active {
            Slot::Body if self.body.is_none() => "prompt_bool_body",
            Slot::Target if self.target.is_none() && self.body.is_none() => "prompt_bool_target",
            Slot::Others => "prompt_bool_others",
            _ => "prompt_bool_define",
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::BodyNode),
            point: false,
            dialog: true,
        }
    }

    fn held(&self) -> Vec<SelItem> {
        self.body
            .iter()
            .chain(&self.others)
            .map(|id| SelItem::Feature(*id))
            .collect()
    }

    fn fields(&self) -> Vec<Field> {
        let mut rows = vec![
            Field {
                key: self.body_key(),
                value: self.slot(self.body, self.active == Slot::Body),
            },
            Field {
                key: self.target_key(),
                value: self.slot(self.target, self.active == Slot::Target),
            },
        ];
        if self.editing.is_some() {
            // Another operation of the same two bodies, without making the
            // feature again.
            rows.push(Field {
                key: "f_bool_operation",
                value: FieldValue::Choice {
                    options: OPERATIONS,
                    selected: BooleanOp::ALL
                        .iter()
                        .position(|o| *o == self.op)
                        .unwrap_or(0),
                },
            });
        }
        rows.extend(feature::note_row(NOTE, self.outcome.failure()));
        if self.editing.is_none() {
            rows.extend([
                more_heading(),
                Field {
                    key: "f_bool_others",
                    value: FieldValue::Slot {
                        filled: match self.others.as_slice() {
                            [] => None,
                            [one] => Some(Pick::Feature(*one)),
                            many => Some(Pick::Several(many.len())),
                        },
                        active: self.active == Slot::Others,
                    },
                },
            ]);
        }
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        feature::note_text(key, NOTE, self.outcome.failure(), lang)
    }

    fn sync(&mut self, cx: &mut Cx) {
        // Show the default target in its box, so To is filled.
        if self.target.is_none() {
            self.target = self.target(cx);
        }
        // Boxes whose body is gone (undo, delete) are emptied.
        for b in [&mut self.body, &mut self.target] {
            if b.is_some_and(|id| !cx.doc.is_body(id)) {
                *b = None;
            }
        }
        self.others.retain(|&id| cx.doc.is_body(id));
        self.outcome = self.compute(cx);
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let ("f_bool_operation", FieldValue::Choice { selected, .. }) = (key, &value) {
            self.op = BooleanOp::ALL.get(*selected).copied().unwrap_or(self.op);
            return;
        }
        let FieldValue::Slot { filled, active } = value else {
            return;
        };
        let slot = if key == self.body_key() {
            Slot::Body
        } else if key == self.target_key() {
            Slot::Target
        } else if key == "f_bool_others" {
            Slot::Others
        } else {
            return;
        };
        let box_value = match filled {
            Some(Pick::Feature(id)) => Some(id),
            _ => None,
        };
        match slot {
            Slot::Body => self.body = box_value,
            Slot::Target => self.target = box_value,
            Slot::Others if box_value.is_none() => self.others.clear(),
            Slot::Others => {}
        }
        if active {
            self.active = slot;
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let Some(body) = cx.body_of_item(item) else {
            return Flow::Continue;
        };
        match self.active {
            Slot::Body => {
                self.body = Some(body);
                // The default target follows the operated body.
                if self.target == Some(body) {
                    self.target = None;
                }
                self.active = Slot::Target;
            }
            Slot::Target => self.target = Some(body),
            // One clicked again leaves the box.
            Slot::Others => match self.others.iter().position(|b| *b == body) {
                Some(at) => {
                    self.others.remove(at);
                }
                None => self.others.push(body),
            },
        }
        Flow::Continue
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.outcome.made().cloned()
    }

    /// A solid feature: refused while a geometrical set is in work.
    fn needs_body(&self) -> bool {
        true
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        // The values must make the feature now; the note says why not.
        self.outcome = self.compute(cx);
        self.outcome.ready()?;
        let (Some(body), Some(target)) = (self.body, self.target(cx)) else {
            return Err("err_bool_no_body");
        };
        let features: Vec<_> = [body]
            .iter()
            .chain(&self.others)
            .map(|&b| (self.op.base(), self.op.kind(b)))
            .collect();
        commit(cx, self.editing, target, &features, body);
        Ok(Flow::Finish)
    }
}
