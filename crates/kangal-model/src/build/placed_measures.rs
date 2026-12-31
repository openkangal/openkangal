// SPDX-License-Identifier: AGPL-3.0-or-later
//! Kept measures that a formula, a rule or a check reads (docs/design/
//! values.md): each measures the bodies as they are just after the last
//! feature above it, and what reads it follows before the next one is
//! measured. So a measure of a body can set a later feature of that body,
//! and everything is worked out once: what a measure needs is taken from the
//! cache by the update that follows.

use super::{build_cached, Build};
use crate::doc::{Document, FeatureId, FeatureKind};
use crate::material::density_of;
use crate::measure::readings::{values_of, Readings};
use crate::measure::{kept_elements, Element, MeasureDef};
use crate::params::expr::FormulaError;
use crate::update::UpdateCache;
use std::collections::BTreeMap;

/// What the measures that are read found in their places.
#[derive(Default)]
pub struct Placed {
    elements: Vec<(FeatureId, Vec<Element>)>,
}

/// Is `now` another number than `then`, not only rounded otherwise?
fn differs(now: &BTreeMap<String, f64>, then: &BTreeMap<String, f64>) -> bool {
    let same = |a: f64, b: f64| (a - b).abs() <= 1e-12 * a.abs().max(b.abs()).max(1.0);
    now.len() != then.len()
        || !now
            .iter()
            .all(|(path, v)| then.get(path).is_some_and(|t| same(*v, *t)))
}

/// The density of the body `def` measures, when it measures one and that has
/// a material.
fn density(doc: &Document, def: &MeasureDef) -> Option<f64> {
    let body = def.references.first()?.features().last().copied()?;
    let (density, of_material) = density_of(doc, body);
    of_material.then_some(density)
}

/// All that `def` reads of `elements`, by path.
pub fn readings_of(
    doc: &Document,
    def: &MeasureDef,
    elements: &[Element],
) -> Vec<(&'static str, f64)> {
    let report = def.report(elements, crate::units::NumberFormat::metric(6));
    values_of(&report, density(doc, def))
}

/// `doc` with the shapes a measure `needs`, the others switched off.
fn as_of(doc: &Document, needs: &[FeatureId]) -> Document {
    let mut out = doc.without_history();
    for f in &mut out.state.features {
        let shape = f.kind.is_solid_feature() || f.kind.is_geometry_feature();
        if shape && !needs.contains(&f.id) {
            f.deactivated = true;
        }
    }
    out
}

/// Measures what is read, each in its place, and lets the values that follow
/// follow. Nothing happens in a document whose measures nobody reads.
pub fn settle(doc: &mut Document, cache: &mut UpdateCache) -> Placed {
    let read = doc.read_measures();
    // A measure nobody reads any more keeps no values.
    for f in &mut doc.state.features {
        if let FeatureKind::Measure(def) = &mut f.kind {
            if !def.values.is_empty() && !read.contains(&f.id) {
                def.values.clear();
            }
        }
    }
    let mut placed = Placed::default();
    doc.readings.set_faults(Vec::new());
    if read.is_empty() {
        return placed;
    }
    let graph = doc.value_graph(&doc.state.parameters.relations);
    let order = graph.in_order(&read);
    // Those in a circle keep what they read last.
    let mut faults: Vec<(FeatureId, FormulaError)> = Vec::new();
    for &id in read.iter().filter(|id| !order.contains(id)) {
        faults.extend(graph.circle_at(doc, id).map(|why| (id, why)));
    }
    doc.readings.set_faults(faults.clone());
    for id in order {
        let Some(FeatureKind::Measure(def)) = doc.feature(id).map(|f| f.kind.clone()) else {
            continue;
        };
        let part = as_of(doc, &graph.features_before(id));
        let built = cache.keeping_saved(|cache| build_cached(&part, cache));
        if built.interrupted {
            break;
        }
        match kept_elements(&part, &built, &def) {
            Ok(elements) => {
                let values = readings_of(doc, &def, &elements);
                let values: BTreeMap<String, f64> =
                    values.into_iter().map(|v| (v.0.to_owned(), v.1)).collect();
                placed.elements.push((id, elements));
                if !differs(&values, &def.values) {
                    continue;
                }
                if let Some(FeatureKind::Measure(own)) = doc.feature_mut(id).map(|f| &mut f.kind) {
                    own.values = values;
                }
            }
            Err(_) => {
                let name = doc.feature(id).map_or_else(String::new, |f| f.name.clone());
                faults.push((id, FormulaError::Upstream(name)));
                doc.readings.set_faults(faults.clone());
            }
        }
        doc.apply_relations();
    }
    placed
}

impl Placed {
    /// The measures that are read show in `built` what the formulas read.
    pub fn show_in(self, doc: &Document, built: &mut Build) {
        for (id, elements) in self.elements {
            match built.measures.iter_mut().find(|m| m.0 == id) {
                Some(own) => own.1 = elements,
                None => {
                    built.errors.retain(|e| e.0 != id);
                    built.details.retain(|d| d.0 != id);
                    built.measures.push((id, elements));
                }
            }
        }
        for f in &doc.state.features {
            let lost = doc.readings.fault(f.id).is_some() && built.error(f.id).is_none();
            if lost {
                built.measures.retain(|m| m.0 != f.id);
                built.fail(f.id, "err_measure_lost".into());
            }
        }
    }
}

/// What every kept measure read in this update, for the values that nobody
/// reads yet.
pub fn all_readings(doc: &Document, built: &Build) -> Readings {
    let mut out = doc.readings.clone();
    let of = |(id, elements): &(FeatureId, Vec<Element>)| match &doc.feature(*id)?.kind {
        FeatureKind::Measure(def) => Some((*id, readings_of(doc, def, elements))),
        _ => None,
    };
    out.set_values(built.measures.iter().filter_map(of).collect());
    out
}
