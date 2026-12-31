// SPDX-License-Identifier: AGPL-3.0-or-later
//! Insert Template: the features of a template made again on the elements the
//! user picked (docs/design/feature-templates.md, section 3).

use super::{Input, Origin, OriginFeature, OriginInput, OriginValue, Template, TemplateSource};
use crate::body::{Detail, Failure, Word};
use crate::doc::{Document, FeatureId, FeatureKind, Reference};
use crate::links::{first_unlike, Place};
use crate::params::{ParamRef, Relation};
use crate::tree_ops::named;

impl Input {
    /// Can `element` of `target` be picked for this input, which stands for
    /// elements of `source`?
    pub fn takes(&self, source: &Document, target: &Document, element: &Reference) -> bool {
        let fits = |p: &Place| p.takes(element) && stands_for(target, element, *p);
        self.places.iter().all(fits) && {
            let whole = self.places.contains(&Place::Feature);
            !whole
                || self
                    .elements
                    .iter()
                    .all(|e| same_kind(source, e, target, element))
        }
    }

    /// What stands for this input without being picked: an origin plane,
    /// which every part has.
    pub fn standing(&self, source: &Document, target: &Document) -> Option<Reference> {
        let [Reference::Plane(id)] = self.elements.as_slice() else {
            return None;
        };
        let origin = |doc: &Document| match doc.feature(*id).map(|f| &f.kind) {
            Some(FeatureKind::Plane(plane)) => Some(*plane),
            _ => None,
        };
        let same = origin(source).is_some() && origin(source) == origin(target);
        same.then_some(Reference::Plane(*id))
    }
}

/// Can `element`, when it is a whole feature, be used at `place`? A pad is
/// neither a plane to draw on nor a direction, but a pattern's object.
fn stands_for(target: &Document, element: &Reference, place: Place) -> bool {
    let Reference::Plane(id) = element else {
        return true;
    };
    let Some(kind) = target.feature(*id).map(|f| &f.kind) else {
        return false;
    };
    let geometry = matches!(kind, FeatureKind::Plane(_))
        || kind.is_reference_element()
        || kind.is_geometry_feature();
    match place {
        Place::Support => geometry,
        Place::Reference => geometry || matches!(kind, FeatureKind::Sketch(_)),
        _ => true,
    }
}

/// Are both whole features that can be used alike: two sketches, two curves
/// or surfaces, two of one kind?
fn same_kind(source: &Document, a: &Reference, target: &Document, b: &Reference) -> bool {
    let (Reference::Plane(a), Reference::Plane(b)) = (a, b) else {
        return false;
    };
    let (Some(a), Some(b)) = (source.feature(*a), target.feature(*b)) else {
        return false;
    };
    let drawn = |k: &FeatureKind| matches!(k, FeatureKind::Sketch(_)) || k.is_geometry_feature();
    (drawn(&a.kind) && drawn(&b.kind))
        || std::mem::discriminant(&a.kind) == std::mem::discriminant(&b.kind)
}

impl Document {
    /// The formulas that drive numbers of `features` and read nothing else.
    pub(super) fn formulas_within(&self, features: &[FeatureId]) -> Vec<Relation> {
        let within = |r: &ParamRef| r.feature_id().is_some_and(|f| features.contains(&f));
        let formulas = self.state.parameters.relations.iter();
        formulas
            .filter(|r| within(&r.target) && r.reads().iter().all(within))
            .cloned()
            .collect()
    }

    /// Makes the features of `source` in container `into`, each input
    /// standing on the element picked for it and each value as given (in the
    /// order of [`TemplateSource::inputs`] and [`TemplateSource::values`]).
    /// They come as one group with the template's name. Nothing changes when
    /// it is refused.
    pub fn insert_template(
        &mut self,
        source: &TemplateSource,
        picked: &[Reference],
        values: &[f64],
        into: FeatureId,
    ) -> Result<Vec<FeatureId>, Failure> {
        let made = self.insert_template_at(source, &[picked.to_vec()], values, into)?;
        Ok(made.concat())
    }

    /// [`Document::insert_template`] once for each of `places`, what is picked
    /// there: the features of each, all in one group.
    pub fn insert_template_at(
        &mut self,
        source: &TemplateSource,
        places: &[Vec<Reference>],
        values: &[f64],
        into: FeatureId,
    ) -> Result<Vec<Vec<FeatureId>>, Failure> {
        let mut trial = self.without_history();
        let mut origins = Vec::new();
        for picked in places {
            origins.push(trial.insert_copy(source, picked, values, into)?);
        }
        let ids = |o: &Origin| o.features.iter().map(|f| f.id).collect();
        let made: Vec<Vec<FeatureId>> = origins.iter().map(ids).collect();
        let members = trial.groupable(&made.concat());
        if trial.can_group(&members).is_ok() {
            let organisation = &mut trial.state.organisation;
            let group = organisation.add_group(&source.template.name, members);
            organisation.set_origins(group, origins);
        }
        self.state = trial.state;
        Ok(made)
    }

    /// One insertion, without a group: what was made from what.
    pub(super) fn insert_copy(
        &mut self,
        source: &TemplateSource,
        picked: &[Reference],
        values: &[f64],
        into: FeatureId,
    ) -> Result<Origin, Failure> {
        let from = &*source.document;
        let mut pairs = Vec::new();
        for (at, input) in source.inputs().into_iter().enumerate() {
            let new = picked.get(at).ok_or("err_template_input")?;
            if !input.takes(from, self, new) {
                return Err(told("err_template_misfit", &input.name));
            }
            for old in &input.elements {
                source.keeps_curves(old, self, new)?;
            }
            pairs.extend(input.elements.into_iter().map(|old| (old, new.clone())));
        }
        let clip = from.copy(&source.template.features);
        let made = self.paste_replacing(&clip, into, false, &pairs);
        if made.is_empty() {
            return Err("err_template_empty".into());
        }
        let copy_of = |old: FeatureId| {
            let at = clip.features.iter().position(|f| f.id == old)?;
            made.get(at).copied()
        };
        for (value, &v) in source.values().iter().zip(values) {
            let ParamRef::Feature { feature, path } = &value.param else {
                continue;
            };
            if v == value.now {
                continue;
            }
            let target = copy_of(*feature).map(|f| ParamRef::feature(f, path.clone()));
            let target = target.ok_or("err_template_empty")?;
            self.set_param_value(&target, v)
                .map_err(|_| told("err_template_value", &value.name))?;
        }
        self.paste_relations(&from.formulas_within(&source.template.features), &copy_of);
        let head = source.head();
        let input = |(at, input): (usize, Input)| OriginInput {
            name: input.name,
            element: picked[at].clone(),
        };
        let value = |v: &super::TemplateValue| {
            let ParamRef::Feature { feature, path } = &v.param else {
                return None;
            };
            Some(OriginValue {
                name: v.name.clone(),
                param: ParamRef::feature(copy_of(*feature)?, path.clone()),
            })
        };
        let feature = |(old, &id): (&crate::doc::Feature, &FeatureId)| {
            Some(OriginFeature {
                id,
                was: old.id,
                as_inserted: self.feature(id)?.kind.clone(),
            })
        };
        Ok(Origin {
            template: source.template.id.clone(),
            name: source.template.name.clone(),
            version: head.version,
            mark: head.mark.clone(),
            frame: head.frame.clone(),
            inputs: source.inputs().into_iter().enumerate().map(input).collect(),
            values: source.template.values.iter().filter_map(value).collect(),
            features: clip
                .features
                .iter()
                .zip(&made)
                .filter_map(feature)
                .collect(),
        })
    }

    /// A document of its own for `template`: its features with what they
    /// stand on, and nothing else that can be left out.
    pub fn template_document(&self, template: &Template) -> Document {
        let mut needed: Vec<FeatureId> = template.features.clone();
        let mut at = 0;
        while at < needed.len() {
            if let Some(f) = self.feature(needed[at]) {
                let more = f
                    .kind
                    .depends_on()
                    .into_iter()
                    .chain(self.container_of(f.id));
                for id in more {
                    if !needed.contains(&id) {
                        needed.push(id);
                    }
                }
            }
            at += 1;
        }
        let mut doc = self.without_history();
        for f in &self.state.features {
            if !needed.contains(&f.id) && doc.deletable(f.id) {
                doc.delete_targets(&[f.id], false);
            }
        }
        doc.state.organisation.templates = vec![template.clone()];
        doc.meta = crate::identity::FileMeta::default();
        doc
    }
}

impl TemplateSource {
    /// Refuses `new` of `target` for the sketch `old` when a feature of the
    /// template names a curve of it that may be another one in `new`.
    fn keeps_curves(
        &self,
        old: &Reference,
        target: &Document,
        new: &Reference,
    ) -> Result<(), Failure> {
        let (Reference::Plane(old), Reference::Plane(new)) = (old, new) else {
            return Ok(());
        };
        let Some(sketch) = self.document.sketch(*old) else {
            return Ok(());
        };
        let changed = &self.template.features;
        let features = changed.iter().filter_map(|&id| self.document.feature(id));
        let features: Vec<_> = features.map(|f| (f.id, &f.kind)).collect();
        match first_unlike(&features, changed, (*old, sketch), target.sketch(*new)) {
            Some(id) => Err(named(&self.document, "err_replace_curves", id)),
            None => Ok(()),
        }
    }
}

pub(super) fn told(key: &'static str, name: &str) -> Failure {
    Failure {
        key,
        detail: Some(Detail(vec![Word::Raw(name.to_owned())])),
    }
}
