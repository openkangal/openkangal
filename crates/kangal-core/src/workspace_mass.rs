// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a document weighs, for lists, title blocks and linked texts
//! (docs/design/component-state.md, "Mass"): of a part its bodies by their
//! material, of a product its components that weigh, each as typed or as its
//! document says. What is not known is counted as such.

use super::Workspace;
use crate::component_state::State;
use crate::price::Sum;
use crate::product::{Component, Source};

/// How deep sub-products are followed: one that holds itself ends here.
const DEEPEST: usize = 16;

impl Workspace {
    /// The mass of document `j`, kg.
    pub(super) fn weigh(&self, j: usize, depth: usize) -> Sum {
        let s = &self.docs[j].session;
        if let Some(p) = s.cx.doc.product() {
            let mut sum = self.weigh_components(&p.components, depth);
            // The holes drilled in this product.
            sum.known -= s.assembly.lighter;
            // Its welds, as one more thing that weighs.
            let welds = s.cx.constraints.seams.iter().filter(|w| w.weighs);
            sum.known += welds.map(|w| w.mass).sum::<f64>();
            return sum;
        }
        let mut out = Sum::default();
        for shape in &s.cx.build.shapes {
            let (density, known) = crate::material::density_of(&s.cx.doc, shape.feature);
            let volume = || Some(crate::measure::solid_mass_properties(&shape.solid)?.volume);
            let mass = known.then(volume).flatten().map(|v| v * density);
            out.add(mass, 1.0);
        }
        out
    }

    pub(super) fn weigh_components(&self, list: &[Component], depth: usize) -> Sum {
        let mut out = Sum::default();
        for c in list {
            let one = self.weigh_component(c, depth);
            out.known += one.known;
            out.unknown += one.unknown;
        }
        out
    }

    /// The mass of component `c`, whatever holds it.
    pub(super) fn weigh_component(&self, c: &Component, depth: usize) -> Sum {
        let mut out = Sum::default();
        if !State::TOP.below(c).weighs {
            return out;
        }
        if let Some(typed) = c.typed_mass() {
            out.add(Some(typed), 1.0);
            return out;
        }
        if depth <= DEEPEST {
            match &c.source {
                Source::Component { components, .. } => {
                    return self.weigh_components(components, depth + 1);
                }
                Source::Document(_) => {
                    if let Some(j) = self.index_shown(c) {
                        return self.weigh(j, depth + 1);
                    }
                    // Not loaded: as it was when the product was saved.
                    out.add(self.card_shown(c).and_then(|k| k.mass), 1.0);
                    return out;
                }
            }
        }
        out.add(None, 1.0);
        out
    }

    /// What the bodies of part `j` are made of, each material once in the
    /// order of the bodies: its own, else the part's. `None` when one of
    /// them has none; then the property of the part says what it says.
    pub(super) fn material_of(&self, j: usize) -> Option<String> {
        let cx = &self.docs[j].session.cx;
        if !cx.doc.is_part() {
            return None;
        }
        let mut names: Vec<&str> = Vec::new();
        for shape in &cx.build.shapes {
            let material = cx.doc.state.materials.of_body(shape.feature)?;
            if !names.contains(&material.name.as_str()) {
                names.push(&material.name);
            }
        }
        (!names.is_empty()).then(|| names.join(", "))
    }
}
