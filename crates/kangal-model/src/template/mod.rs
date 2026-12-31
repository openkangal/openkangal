// SPDX-License-Identifier: AGPL-3.0-or-later
//! Templates: features kept with names for what they stand on and for their
//! values, to be made again elsewhere (docs/design/feature-templates.md).
//! What the features stand on is read from their links whenever it is asked
//! for; a template only keeps the names the user gave.

mod insert;
mod mark;
mod origin;
mod renew;
pub mod shelf;

pub use mark::Head;
pub use origin::{BlockValue, Origin, OriginFeature, OriginInput, OriginValue, Standing};
pub use renew::{About, Question};

use crate::doc::{Document, FeatureId, FeatureKind, Reference};
use crate::links::{links_to, Place};
use crate::naming::SubName;
use crate::params::fields;
use crate::params::{ParamKind, ParamRef};
use serde::{Deserialize, Serialize};
use std::sync::{Arc, OnceLock};

/// A set of features kept to be made again.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Template {
    /// Unique in the document (matched without regard to case).
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub comment: String,
    /// Made once, at the first saving; the same for every later version.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    /// Words it is found by.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub words: String,
    /// Counted up at every saving with another mark.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub version: u32,
    /// Its mark when it was saved last ([`Document::template_mark`]).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub mark: String,
    pub features: Vec<FeatureId>,
    /// The names of the elements the features stand on.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inputs: Vec<TemplateInput>,
    /// The values asked for when it is inserted.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<TemplateValue>,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// The name of an element outside the features. Elements of one name are
/// one input: picked once.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TemplateInput {
    pub name: String,
    pub element: Reference,
}

/// A number of one of the features that may be changed while inserting.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TemplateValue {
    pub name: String,
    pub param: ParamRef,
}

/// An input as Insert Template asks for it.
#[derive(Clone, Debug, PartialEq)]
pub struct Input {
    pub name: String,
    pub elements: Vec<Reference>,
    /// The forms the features store it in: what is picked must fit all.
    pub places: Vec<Place>,
}

/// A value with what it is now in the features of the template.
#[derive(Clone, Debug, PartialEq)]
pub struct Value {
    pub name: String,
    pub param: ParamRef,
    pub kind: ParamKind,
    pub now: f64,
}

/// A template with the document its features are in.
#[derive(Clone, Debug)]
pub struct TemplateSource {
    pub document: Arc<Document>,
    pub template: Template,
    /// Computed when it is first asked for ([`TemplateSource::head`]).
    head: Arc<OnceLock<Head>>,
}

/// The same template of the same document, as it was then or later.
impl PartialEq for TemplateSource {
    fn eq(&self, other: &TemplateSource) -> bool {
        self.document.meta.id == other.document.meta.id && self.template.name == other.template.name
    }
}

impl TemplateSource {
    pub fn new(document: Arc<Document>, template: Template) -> TemplateSource {
        TemplateSource {
            document,
            template,
            head: Arc::default(),
        }
    }

    /// Every template of `document`.
    pub fn all_of(document: &Document) -> Vec<TemplateSource> {
        let templates = &document.state.organisation.templates;
        if templates.is_empty() {
            return Vec::new();
        }
        let document = Arc::new(document.without_history());
        let source = |t: &Template| TemplateSource::new(document.clone(), t.clone());
        templates.iter().map(source).collect()
    }

    pub fn inputs(&self) -> Vec<Input> {
        self.document.template_inputs(&self.template)
    }

    pub fn values(&self) -> Vec<Value> {
        self.document.template_values(&self.template)
    }
}

impl Document {
    /// A template of `features` (with the sketches they were made from),
    /// its inputs named by the document and every value offered.
    pub fn new_template(&self, name: &str, features: &[FeatureId]) -> Template {
        let mut template = Template {
            name: name.trim().to_owned(),
            features: self.copy_set(features),
            ..Template::default()
        };
        template.inputs = self.named_elements(&template);
        template.values = self
            .numbers_of(&template)
            .into_iter()
            .map(|v| TemplateValue {
                name: v.name,
                param: v.param,
            })
            .collect();
        template
    }

    /// What `template` stands on, one entry per name.
    pub fn template_inputs(&self, template: &Template) -> Vec<Input> {
        let kinds = self.kinds_of(template);
        let links = links_to(kinds, &|id| !template.features.contains(&id));
        let names = self.named_elements(template);
        let mut out: Vec<Input> = Vec::new();
        for (link, named) in links.into_iter().zip(names) {
            match out.iter_mut().find(|i| i.name == named.name) {
                Some(input) => {
                    input.elements.push(link.element);
                    for place in link.places {
                        if !input.places.contains(&place) {
                            input.places.push(place);
                        }
                    }
                }
                None => out.push(Input {
                    name: named.name,
                    elements: vec![link.element],
                    places: link.places,
                }),
            }
        }
        out
    }

    /// The values `template` asks for, as they are now.
    pub fn template_values(&self, template: &Template) -> Vec<Value> {
        let numbers = self.numbers_of(template);
        let asked = template.values.iter().filter_map(|v| {
            let now = numbers.iter().find(|n| n.param == v.param)?;
            Some(Value {
                name: v.name.clone(),
                ..now.clone()
            })
        });
        asked.collect()
    }

    /// Every number of the features of `template` that no formula among
    /// them drives.
    pub fn numbers_of(&self, template: &Template) -> Vec<Value> {
        let driven = self.formulas_within(&template.features);
        let mut out = Vec::new();
        for f in template.features.iter().filter_map(|&id| self.feature(id)) {
            if fields::read_only(&f.kind) {
                continue;
            }
            for p in fields::params(&f.kind) {
                let param = ParamRef::feature(f.id, p.path);
                if driven.iter().any(|r| r.target == param) {
                    continue;
                }
                out.push(Value {
                    name: format!("{} {}", f.name, p.shown.replace('\\', " ")),
                    param,
                    kind: p.kind,
                    now: p.value,
                });
            }
        }
        out
    }

    fn kinds_of<'a>(&'a self, template: &'a Template) -> impl Iterator<Item = &'a FeatureKind> {
        let features = template.features.iter();
        features.filter_map(|&id| self.feature(id)).map(|f| &f.kind)
    }

    /// Each element the features of `template` stand on, with its name: the
    /// one the template keeps, else one made for it.
    fn named_elements(&self, template: &Template) -> Vec<TemplateInput> {
        let kinds = self.kinds_of(template);
        let links = links_to(kinds, &|id| !template.features.contains(&id));
        let mut out: Vec<TemplateInput> = Vec::new();
        for link in links {
            let kept = template.inputs.iter().find(|i| i.element == link.element);
            let name = kept.map_or_else(
                || self.element_name(&link.element, &out),
                |i| i.name.clone(),
            );
            out.push(TemplateInput {
                name,
                element: link.element,
            });
        }
        out
    }

    /// A name for `element` none of `taken` has: a feature's own, or
    /// `Face.1`, `Edge.2`.
    fn element_name(&self, element: &Reference, taken: &[TemplateInput]) -> String {
        let base = match element {
            Reference::Plane(id) => {
                return self
                    .feature(*id)
                    .map_or_else(String::new, |f| f.name.clone())
            }
            Reference::Sub(SubName::Face(_)) => "Face",
            Reference::Sub(SubName::Edge(_)) => "Edge",
            Reference::Sub(SubName::Vertex(_)) => "Vertex",
            Reference::Element { .. } => "Element",
            Reference::Frame(_) => "Axis",
        };
        (1..)
            .map(|n| format!("{base}.{n}"))
            .find(|name| !taken.iter().any(|i| i.name == *name))
            .unwrap_or_default()
    }
}

#[cfg(test)]
#[path = "../template_tests.rs"]
mod tests;
