// SPDX-License-Identifier: AGPL-3.0-or-later
//! The checks of a loaded document: what does not hold together in a file that
//! parses.

use super::{Document, FeatureId, FeatureKind};
use crate::i18n::{tr, Lang};
use crate::sketch::{ElementId, Sketch};

impl Document {
    /// Does the document hold together? Every feature id once, `next_id`
    /// above all of them, every feature a feature refers to present
    /// ([`FeatureKind::depends_on`]); in every sketch every element id once,
    /// `next_element` and `next_constraint` above the ids in use, and every
    /// element a constraint names present. A file is checked after its
    /// parsing, before it is used; what `Document`'s own operations make
    /// always passes. Returns the first problem, in feature order.
    pub fn check(&self) -> Result<(), Problem> {
        let features = &self.state.features;
        let mut seen: Vec<FeatureId> = Vec::with_capacity(features.len());
        for f in features {
            if seen.contains(&f.id) {
                return Err(Problem::DuplicateId(f.id.0));
            }
            seen.push(f.id);
        }
        if let Some(max) = seen.iter().max() {
            if self.state.next_id <= max.0 {
                return Err(Problem::NextId {
                    next: self.state.next_id,
                    used: max.0,
                });
            }
        }
        for f in features {
            // An id below `next_id` that no feature has is a broken reference
            // (its feature was deleted): the feature fails at update. An id
            // never given out is a file error.
            if let Some(missing) = f
                .kind
                .depends_on()
                .into_iter()
                .find(|id| !seen.contains(id) && id.0 >= self.state.next_id)
            {
                return Err(Problem::MissingFeature {
                    feature: f.name.clone(),
                    missing: missing.0,
                });
            }
            if let FeatureKind::Sketch(sketch) = &f.kind {
                check_sketch(&f.name, sketch)?;
            }
        }
        self.check_parameters()?;
        self.check_bodies()
    }

    /// The body rules (docs/design/features.md §12): every sketch and solid
    /// feature lies in a body (none before the first); a boolean operates a
    /// body other than the main body; a body is operated at most once; the
    /// booleans make no cycle; the In Work Object is a body.
    fn check_bodies(&self) -> Result<(), Problem> {
        let main = self.main_body();
        // Axis systems may also lie below the part's Axis Systems node.
        let node_axes = self.node_axis_systems();
        for f in &self.state.features {
            // Sketches and reference elements lie in a body or a set; solid
            // features in a body (features.md §16).
            let member = matches!(f.kind, FeatureKind::Sketch(_))
                || f.kind.is_solid_feature()
                || f.kind.is_reference_element()
                || f.kind.is_geometry_feature();
            if member && self.container_of(f.id).is_none() && !node_axes.contains(&f.id) {
                return Err(Problem::OutsideBody(f.name.clone()));
            }
            // A nested set names another set, and no set is in itself
            // (open-bodies.md).
            if let FeatureKind::GeometricalSet(g) = &f.kind {
                let bad_father = g.father.is_some_and(|d| d == f.id || !self.is_set(d));
                let mut seen = vec![f.id];
                let mut at = g.father;
                let mut cycle = false;
                while let Some(d) = at {
                    if seen.contains(&d) {
                        cycle = true;
                        break;
                    }
                    seen.push(d);
                    at = match self.feature(d).map(|f| &f.kind) {
                        Some(FeatureKind::GeometricalSet(g)) => g.father,
                        _ => None,
                    };
                }
                if bad_father || cycle {
                    return Err(Problem::SetFather(f.name.clone()));
                }
            }
            // ... except Hole, Pocket, Pad, Shaft, Groove, the patterns and
            // Mirror after a Generative Texture result in a set, acting on it
            // (implicit-core.md §13).
            let on_texture = self.on_texture(f.id) && self.texture_target(f.id).is_some();
            if f.kind.is_solid_feature() && self.body_of(f.id).is_none() && !on_texture {
                return Err(Problem::SolidInSet(f.name.clone()));
            }
            // A sheet, wire or point feature lies in a geometrical set
            // (surfaces.md §3).
            if f.kind.is_geometry_feature() && self.body_of(f.id).is_some() {
                return Err(Problem::GeometryInBody(f.name.clone()));
            }
            let Some((_, body)) = f.kind.boolean() else {
                continue;
            };
            let broken = self.feature(body).is_none() && body.0 < self.state.next_id;
            if !broken && (!self.is_body(body) || Some(body) == main) {
                return Err(Problem::BadOperand {
                    feature: f.name.clone(),
                    body: body.0,
                });
            }
            let users = self
                .state
                .features
                .iter()
                .filter(|g| g.kind.boolean().is_some_and(|b| b.1 == body))
                .count();
            if users > 1 {
                return Err(Problem::OperatedTwice(body.0));
            }
        }
        // Each body has at most one target now: follow the targets up.
        for body in self.bodies() {
            let mut at = body;
            for _ in 0..=self.state.features.len() {
                let Some(target) = self.operated_by(at).and_then(|b| self.body_of(b)) else {
                    break;
                };
                if target == body {
                    return Err(Problem::BodyCycle(body.0));
                }
                at = target;
            }
        }
        // The In Work Object is a body or a feature of one; an id no feature
        // has falls back to the main body.
        if let Some(id) = self.state.in_work {
            if self.feature(id).is_some() && self.container_of(id).is_none() {
                return Err(Problem::InWork(id.0));
            }
        }
        self.check_patterns()
    }

    /// The highest instance number of a user pattern: one more than the
    /// points of its positions. Copy `2 + k` is at point `k`. For a sketch
    /// that is also the instance count, the original included; an Artisan
    /// feature's point where the original lies makes no copy, so its number
    /// is unused (the count of the instances made is
    /// [`crate::pattern::user_instance_count`]).
    pub fn user_pattern_count(&self, id: FeatureId) -> Option<u32> {
        let FeatureKind::UserPattern(p) = &self.feature(id)?.kind else {
            return None;
        };
        // How many places a filled face or a table gives, only the build knows.
        if p.places.is_some() {
            return None;
        }
        self.user_positions_numbers(p.positions?)
    }

    /// One more than the points feature `positions` gives a user pattern
    /// (a sketch's point elements, an Artisan feature's published points,
    /// a reference point); `None` for any other feature.
    pub fn user_positions_numbers(&self, positions: FeatureId) -> Option<u32> {
        match &self.feature(positions)?.kind {
            FeatureKind::Artisan(a) => return Some(1 + a.results.all_points().len() as u32),
            FeatureKind::RefPoint(_) => return Some(2),
            _ => {}
        }
        let sketch = self.sketch(positions)?;
        Some(1 + crate::pattern::user_points(sketch).len() as u32)
    }

    /// The pattern rules (docs/design/features.md §13): every object is a
    /// feature of the pattern's body, and every removed instance number is
    /// one of the pattern's copies.
    fn check_patterns(&self) -> Result<(), Problem> {
        for f in &self.state.features {
            let body = self.body_of(f.id);
            for &object in f.kind.pattern_objects() {
                // A deleted object is a broken reference.
                if self.feature(object).is_none() && object.0 < self.state.next_id {
                    continue;
                }
                if object == f.id || self.is_body(object) || self.body_of(object) != body {
                    return Err(Problem::PatternObject {
                        feature: f.name.clone(),
                        object: object.0,
                    });
                }
            }
            let count = f.kind.pattern_count();
            if let Some(&n) = f
                .kind
                .pattern_skipped()
                .iter()
                .find(|&&n| n < 2 || count.is_some_and(|c| n > c))
            {
                return Err(Problem::PatternInstance {
                    feature: f.name.clone(),
                    instance: n,
                });
            }
        }
        Ok(())
    }
}

/// The first thing that does not hold together in a loaded document. Kept
/// as data, written out in the language of the moment ([`Problem::text`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// Two features have this id.
    DuplicateId(u64),
    /// `next_id` is not above the largest id in use.
    NextId { next: u64, used: u64 },
    /// Feature `feature` (its name) refers to a feature id that no feature
    /// has.
    MissingFeature { feature: String, missing: u64 },
    /// Two elements of sketch `sketch` have this id.
    DuplicateElement { sketch: String, element: u32 },
    /// A sketch's `next_element` is not above an element id in use.
    NextElement {
        sketch: String,
        next: u32,
        used: u32,
    },
    /// A sketch's `next_constraint` is not above a constraint id in use.
    NextConstraint {
        sketch: String,
        next: u32,
        used: u32,
    },
    /// A constraint names an element its sketch does not have.
    MissingElement {
        sketch: String,
        constraint: u32,
        element: u32,
    },
    /// A sketch or solid feature (its name) comes before the first body.
    OutsideBody(String),
    /// A boolean (its name) operates a feature id that is not a body, or
    /// the main body.
    BadOperand { feature: String, body: u64 },
    /// Two booleans operate the body with this id.
    OperatedTwice(u64),
    /// The body with this id is operated, through booleans, into itself.
    BodyCycle(u64),
    /// The In Work Object (this id) is not a body.
    InWork(u64),
    /// A pattern (its name) copies a feature id that is not a feature of
    /// its own body.
    PatternObject { feature: String, object: u64 },
    /// A pattern (its name) removes an instance it does not have.
    PatternInstance { feature: String, instance: u32 },
    /// A solid feature (its name) lies in a geometrical set.
    SolidInSet(String),
    /// A geometrical set (its name) names a father that is not another set, or
    /// is in itself through its fathers.
    SetFather(String),
    /// A feature whose result is a sheet, wire or points (its name) lies in a
    /// body.
    GeometryInBody(String),
    /// A link of sketch `sketch` drives an element it does not have, or two
    /// links drive the same element.
    BadLink { sketch: String, element: u32 },
    /// A user parameter or relation id used twice, or not below the table's
    /// `next_id`.
    BadParameter(u64),
    /// A relation (its name) drives a parameter another one drives, cannot be
    /// read, or names an id never given out.
    BadRelation(String),
    /// A product file does not hold together (`key`, with what it is
    /// about): docs/format/kproduct.md.
    Product { key: &'static str, detail: String },
}

impl Problem {
    /// The i18n key and its arguments, in the order of the `{}` in the text.
    fn parts(&self) -> (&'static str, Vec<String>) {
        match self {
            Problem::DuplicateId(id) => ("chk_duplicate_id", vec![id.to_string()]),
            Problem::NextId { next, used } => {
                ("chk_next_id", vec![next.to_string(), used.to_string()])
            }
            Problem::MissingFeature { feature, missing } => (
                "chk_missing_feature",
                vec![feature.clone(), missing.to_string()],
            ),
            Problem::DuplicateElement { sketch, element } => (
                "chk_duplicate_element",
                vec![sketch.clone(), element.to_string()],
            ),
            Problem::NextElement { sketch, next, used } => (
                "chk_next_element",
                vec![sketch.clone(), next.to_string(), used.to_string()],
            ),
            Problem::NextConstraint { sketch, next, used } => (
                "chk_next_constraint",
                vec![sketch.clone(), next.to_string(), used.to_string()],
            ),
            Problem::MissingElement {
                sketch,
                constraint,
                element,
            } => (
                "chk_missing_element",
                vec![sketch.clone(), constraint.to_string(), element.to_string()],
            ),
            Problem::OutsideBody(feature) => ("chk_outside_body", vec![feature.clone()]),
            Problem::BadOperand { feature, body } => {
                ("chk_bad_operand", vec![feature.clone(), body.to_string()])
            }
            Problem::OperatedTwice(body) => ("chk_operated_twice", vec![body.to_string()]),
            Problem::BodyCycle(body) => ("chk_body_cycle", vec![body.to_string()]),
            Problem::InWork(id) => ("chk_in_work", vec![id.to_string()]),
            Problem::PatternObject { feature, object } => (
                "chk_pattern_object",
                vec![feature.clone(), object.to_string()],
            ),
            Problem::PatternInstance { feature, instance } => (
                "chk_pattern_instance",
                vec![feature.clone(), instance.to_string()],
            ),
            Problem::SolidInSet(feature) => ("chk_solid_in_set", vec![feature.clone()]),
            Problem::SetFather(feature) => ("chk_set_father", vec![feature.clone()]),
            Problem::GeometryInBody(feature) => ("chk_geometry_in_body", vec![feature.clone()]),
            Problem::BadLink { sketch, element } => {
                ("chk_bad_link", vec![sketch.clone(), element.to_string()])
            }
            Problem::BadParameter(id) => ("chk_bad_parameter", vec![id.to_string()]),
            Problem::BadRelation(name) => ("chk_bad_relation", vec![name.clone()]),
            Problem::Product { key, detail } => (key, vec![detail.clone()]),
        }
    }

    /// The i18n key of the problem.
    pub fn key(&self) -> &'static str {
        self.parts().0
    }

    /// The problem in words, in `lang`.
    pub fn text(&self, lang: Lang) -> String {
        let (key, args) = self.parts();
        let mut text = tr(lang, key).to_owned();
        for arg in args {
            text = text.replacen("{}", &arg, 1);
        }
        text
    }
}

/// The checks of one sketch (`Document::check`).
fn check_sketch(name: &str, sketch: &Sketch) -> Result<(), Problem> {
    let sketch_name = || name.to_owned();
    let mut ids: Vec<ElementId> = Vec::with_capacity(sketch.elements.len());
    for e in &sketch.elements {
        if ids.contains(&e.id) {
            return Err(Problem::DuplicateElement {
                sketch: sketch_name(),
                element: e.id.0,
            });
        }
        ids.push(e.id);
    }
    if let Some(used) = ids.iter().map(|id| id.0).max() {
        if sketch.next_element <= used {
            return Err(Problem::NextElement {
                sketch: sketch_name(),
                next: sketch.next_element,
                used,
            });
        }
    }
    if let Some(used) = sketch.constraints.iter().map(|c| c.id.0).max() {
        if sketch.next_constraint <= used {
            return Err(Problem::NextConstraint {
                sketch: sketch_name(),
                next: sketch.next_constraint,
                used,
            });
        }
    }
    for c in &sketch.constraints {
        if let Some(element) = c
            .kind
            .refs()
            .iter()
            .filter_map(|r| r.element())
            .find(|id| !ids.contains(id))
        {
            return Err(Problem::MissingElement {
                sketch: sketch_name(),
                constraint: c.id.0,
                element: element.0,
            });
        }
    }
    let mut linked: Vec<ElementId> = Vec::with_capacity(sketch.links.len());
    for l in &sketch.links {
        if !ids.contains(&l.element) || linked.contains(&l.element) {
            return Err(Problem::BadLink {
                sketch: sketch_name(),
                element: l.element.0,
            });
        }
        linked.push(l.element);
    }
    Ok(())
}
