// SPDX-License-Identifier: AGPL-3.0-or-later
//! Output Feature and Profile Feature (docs/design/sketch-outputs.md): curves
//! of the sketch as features of their own in a geometrical set, `Output.1` and
//! `Profile.1`. They follow the sketch and are taken by every tool that takes
//! a curve; Pad and its kin take a planar one as their profile.
//!
//! Each is a Join of sketch elements, so it is edited, shown and stored like
//! any other curve.

use super::modify::ElementBox;
use crate::command::{Command, Cx, Field, FieldValue, Flow, Request, SelFilter, SelItem};
use crate::doc::{FeatureId, FeatureKind, Reference};
use crate::operations::{self, Join};
use crate::sketch::{ElementId, ElementRole, Sketch, SketchEntity};

const ELEMENTS: &str = "so_elements";
const COUNT: &str = "so_count";
const TAKEN: &str = "so_taken";
const FOLLOW: &str = "so_follow";
const WAYS: [&str; 2] = ["so_follow_chain", "so_follow_picked"];
const CONNEXITY: &str = "so_connexity";
const TANGENCY: &str = "so_tangency";
const ONLY: &str = "so_only";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// One feature per element.
    Output,
    /// One feature of all.
    Profile,
}

pub struct SketchOutput {
    kind: Kind,
    elems: ElementBox,
    /// Profile: only the elements picked, not what they are joined to.
    picked_only: bool,
    connexity: bool,
    tangency: bool,
    /// They leave the sketch's own profile (they become construction
    /// elements of it).
    only: bool,
    /// How many elements a Profile takes.
    taken: usize,
}

impl SketchOutput {
    pub fn new(kind: Kind) -> Self {
        SketchOutput {
            kind,
            elems: ElementBox::default(),
            picked_only: false,
            connexity: true,
            tangency: false,
            only: kind == Kind::Output,
            taken: 0,
        }
    }

    /// The elements the result is made of, in the order of the sketch.
    fn elements(&self, s: &Sketch) -> Vec<ElementId> {
        let ids = &self.elems.ids;
        let there = |id: &ElementId| s.element(*id).is_some();
        if self.kind == Kind::Profile && !self.picked_only {
            if let Ok(joined) = crate::profile_source::outlines(s, ids) {
                let mut out: Vec<ElementId> = joined.elements.iter().map(|e| e.id).collect();
                // A construction element picked is wanted all the same.
                out.extend(
                    ids.iter()
                        .filter(|id| there(id) && !joined_has(&joined, id)),
                );
                return out;
            }
        }
        ids.iter().copied().filter(there).collect()
    }

    fn count(&mut self, cx: &Cx) {
        let sketch = cx.active_sketch.and_then(|id| cx.doc.sketch(id));
        self.taken = sketch.map_or(0, |s| self.elements(s).len());
    }

    fn join(&self, sketch: FeatureId, elements: &[ElementId]) -> Join {
        let reference = |id: &ElementId| Reference::Element {
            sketch,
            element: *id,
        };
        Join {
            elements: elements.iter().map(reference).collect(),
            connexity: self.connexity,
            tangency: self.tangency,
            ..Join::default()
        }
    }
}

fn joined_has(joined: &Sketch, id: &ElementId) -> bool {
    joined.elements.iter().any(|e| e.id == *id)
}

impl Command for SketchOutput {
    fn id(&self) -> &'static str {
        match self.kind {
            Kind::Output => "sketch_output",
            Kind::Profile => "sketch_profile",
        }
    }

    fn prompt(&self) -> &'static str {
        match (self.elems.ids.is_empty(), self.kind) {
            (true, Kind::Output) => "prompt_sketch_output",
            (true, Kind::Profile) => "prompt_sketch_profile",
            _ => "prompt_modify_ok",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::SketchGeometry),
            dialog: true,
            ..Default::default()
        }
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let mut out = vec![self.elems.slot(ELEMENTS, true), self.elems.count(COUNT)];
        if self.kind == Kind::Profile {
            out.push(row(
                FOLLOW,
                FieldValue::Choice {
                    options: &WAYS,
                    selected: usize::from(self.picked_only),
                },
            ));
            out.push(row(TAKEN, FieldValue::Count(self.taken)));
            out.push(row(CONNEXITY, FieldValue::Bool(self.connexity)));
            out.push(row(TANGENCY, FieldValue::Bool(self.tangency)));
        }
        out.push(row(ONLY, FieldValue::Bool(self.only)));
        out
    }

    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        match (key, value) {
            (ELEMENTS, FieldValue::Slot { filled: None, .. }) => self.elems.ids.clear(),
            (FOLLOW, FieldValue::Choice { selected, .. }) => self.picked_only = selected == 1,
            (CONNEXITY, FieldValue::Bool(on)) => self.connexity = on,
            (TANGENCY, FieldValue::Bool(on)) => self.tangency = on,
            (ONLY, FieldValue::Bool(on)) => self.only = on,
            _ => {}
        }
        self.count(cx);
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if matches!(item, SelItem::Element { sketch, .. } if Some(*sketch) == cx.active_sketch) {
            self.elems.pick(item);
            self.count(cx);
        }
        Flow::Continue
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let Some(id) = cx.active_sketch else {
            return Ok(Flow::Finish);
        };
        let Some(sketch) = cx.doc.sketch(id) else {
            return Ok(Flow::Finish);
        };
        let elements = self.elements(sketch);
        if elements.is_empty() {
            return Err("err_modify_elements");
        }
        let curve = |id: &ElementId| {
            sketch
                .element(*id)
                .is_some_and(|e| !e.infinite && !matches!(e.curve, SketchEntity::Point { .. }))
        };
        if !elements.iter().all(curve) {
            return Err("err_sketch_output_curve");
        }
        let joins: Vec<Join> = match self.kind {
            Kind::Output => (elements.iter())
                .map(|e| self.join(id, std::slice::from_ref(e)))
                .collect(),
            Kind::Profile => vec![self.join(id, &elements)],
        };
        // What the update would refuse is said here, with nothing made.
        for join in &joins {
            operations::join(&cx.doc, &cx.build, join, id, &|_| None).map_err(|f| f.key)?;
        }
        let base = match self.kind {
            Kind::Output => "Output",
            Kind::Profile => "Profile",
        };
        cx.doc.checkpoint();
        for join in joins {
            cx.doc.add(base, FeatureKind::Join(join));
        }
        if self.only {
            if let Some(s) = cx.doc.sketch_mut(id) {
                for e in elements {
                    if s.element(e)
                        .is_some_and(|e| e.role == ElementRole::Standard)
                    {
                        s.set_role(e, ElementRole::Construction);
                    }
                }
            }
        }
        cx.selection.clear();
        Ok(Flow::Finish)
    }
}
