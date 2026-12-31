// SPDX-License-Identifier: AGPL-3.0-or-later
//! The mark of a template: equal for two that mean the same, whatever ids
//! their features have (docs/design/feature-templates.md, section 7).

use super::{Template, TemplateSource};
use crate::doc::{Document, FeatureId, FeatureKind, Reference};
use crate::links::Swap;
use crate::naming::{Meet, SubName};
use crate::params::{expr, fields, ParamRef};
use kangal_base::sha256::sha256;
use serde_json::Value;
use std::fmt::Write;

/// Ids from here on stand for the inputs: this and the place among them.
const INPUT: u64 = 1 << 40;
/// What a link leads to that is no whole input.
const OUTSIDE: u64 = 1 << 41;

/// What tells a newer template from an older one without reading all of it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Head {
    /// Of features, inputs and values.
    pub mark: String,
    /// The same with the usual values left out.
    pub frame: String,
    pub version: u32,
}

impl TemplateSource {
    /// Its mark as its features are now. A template whose example was changed
    /// since it was saved counts as one version more.
    pub fn head(&self) -> &Head {
        self.head.get_or_init(|| {
            let (mark, frame) = self.document.template_mark(&self.template);
            let kept = &self.template;
            Head {
                version: kept.version.max(1) + u32::from(kept.version > 0 && kept.mark != mark),
                mark,
                frame,
            }
        })
    }
}

impl Document {
    /// Gives `template` its id, its mark and, with another mark than it had,
    /// the next version. For the moment it is saved.
    pub fn settle_template(&self, template: &mut Template) {
        if template.id.is_empty() {
            template.id = crate::platform::new_uuid();
        }
        let (mark, _) = self.template_mark(template);
        if template.mark != mark {
            template.version += 1;
            template.mark = mark;
        }
    }

    /// The mark of `template`, and the one with its usual values left out.
    pub fn template_mark(&self, template: &Template) -> (String, String) {
        (self.mark_of(template, false), self.mark_of(template, true))
    }

    fn mark_of(&self, template: &Template, bare: bool) -> String {
        let inputs = self.template_inputs(template);
        let pairs: Vec<(Reference, Reference)> = (inputs.iter().enumerate())
            .flat_map(|(n, input)| {
                let as_input =
                    move |e: &Reference| (e.clone(), moved(e, FeatureId(INPUT + n as u64)));
                input.elements.iter().map(as_input)
            })
            .collect();
        let place = |id: FeatureId| template.features.iter().position(|&f| f == id);
        let mut text = String::new();
        for &id in &template.features {
            let Some(feature) = self.feature(id) else {
                continue;
            };
            let mut kind = feature.kind.clone();
            for value in template.values.iter().filter(|_| bare) {
                if let ParamRef::Feature { feature, path } = &value.param {
                    if *feature == id {
                        fields::set(&mut kind, path, 1.0);
                    }
                }
            }
            let mut to_place = |id| FeatureId(place(id).map_or(OUTSIDE, |at| at as u64));
            kind.visit_links(&mut Swap::new(&pairs, &mut to_place));
            write_kind(&mut text, &kind, bare);
        }
        for input in &inputs {
            let _ = writeln!(text, "input {} {:?}", input.name, input.places);
        }
        for value in &template.values {
            if let ParamRef::Feature { feature, path } = &value.param {
                let _ = writeln!(text, "value {} {:?} {path}", value.name, place(*feature));
            }
        }
        for formula in self.formulas_within(&template.features) {
            // Its numbers by the places of their features.
            let by_place = |r: &ParamRef| match r {
                ParamRef::Feature { feature, path } => {
                    let at = place(*feature).map_or(OUTSIDE, |at| at as u64);
                    ParamRef::feature(FeatureId(at), path.clone())
                }
                user => user.clone(),
            };
            let Ok(e) = expr::parse(&formula.formula, &|_| None) else {
                continue;
            };
            let target = expr::stored_ref(&by_place(&formula.target));
            let e = e.map_refs(&|r| by_place(r)).print(&expr::stored_ref);
            let _ = writeln!(text, "formula {target} = {e}");
        }
        let hex = sha256(text.as_bytes());
        hex.iter().fold(String::new(), |mut out, b| {
            let _ = write!(out, "{b:02x}");
            out
        })
    }
}

/// `element` as if feature `id` had it.
fn moved(element: &Reference, id: FeatureId) -> Reference {
    let meet = |m: &Meet| {
        let mut m = m.clone();
        m.each_face(&mut |face| face.feature = id);
        m
    };
    let mut new = element.clone();
    match &mut new {
        Reference::Plane(f) | Reference::Element { sketch: f, .. } => *f = id,
        Reference::Frame(frame) => frame.system = frame.system.map(|_| id),
        Reference::Sub(sub) => match sub {
            SubName::Face(face) => face.feature = id,
            SubName::Edge(m) => *m = meet(m),
            SubName::Vertex(m) => *m = meet(m),
        },
    }
    new
}

/// `kind` as one text on every computer: the keys sorted, the numbers in
/// their shortest form, a face of an input by its input alone. `bare`: the
/// coordinates a solver moves with the values are left out as well.
fn write_kind(out: &mut String, kind: &FeatureKind, bare: bool) {
    let value = serde_json::to_value(kind).unwrap_or(Value::Null);
    let moves = bare && matches!(kind, FeatureKind::Sketch(_));
    write_value(out, &value, moves);
    out.push('\n');
}

pub(super) fn write_value(out: &mut String, value: &Value, no_floats: bool) {
    match value {
        Value::Object(map) => {
            let id = map.get("feature").and_then(Value::as_u64);
            if let (Some(id @ INPUT..OUTSIDE), true) = (id, map.contains_key("role")) {
                let _ = write!(out, "<{}>", id - INPUT);
                return;
            }
            let mut keys: Vec<&String> = map.keys().filter(|k| *k != "seen").collect();
            keys.sort();
            out.push('{');
            for key in keys {
                let _ = write!(out, "{key}:");
                write_value(out, &map[key], no_floats);
                out.push(',');
            }
            out.push('}');
        }
        Value::Array(items) => {
            out.push('[');
            for item in items {
                write_value(out, item, no_floats);
                out.push(',');
            }
            out.push(']');
        }
        Value::Number(n) if no_floats && n.is_f64() => out.push('~'),
        other => {
            let _ = write!(out, "{other}");
        }
    }
}
