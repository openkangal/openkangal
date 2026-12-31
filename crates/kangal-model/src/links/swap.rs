// SPDX-License-Identifier: AGPL-3.0-or-later
//! Other elements put in the place of those a feature's links name: what
//! Replace does in a part, and Insert Template with its inputs
//! (docs/design/feature-templates.md, section 3).

use super::places::{element_of, support_of};
use super::{LinkVisitor, Place};
use crate::doc::{FeatureId, Reference};
use crate::naming::{FaceName, Meet, SubName};
use crate::sketch::Support;

/// Replaces whole elements by others, and the ids of all features no
/// element was replaced for by `ids`.
pub struct Swap<'a> {
    pairs: &'a [(Reference, Reference)],
    ids: &'a mut dyn FnMut(FeatureId) -> FeatureId,
    /// The elements whose new one does not fit the form of a link.
    pub misfits: Vec<(Reference, Place)>,
}

impl<'a> Swap<'a> {
    pub fn new(
        pairs: &'a [(Reference, Reference)],
        ids: &'a mut dyn FnMut(FeatureId) -> FeatureId,
    ) -> Swap<'a> {
        Swap {
            pairs,
            ids,
            misfits: Vec::new(),
        }
    }

    /// What takes the place of `element`, when something does.
    fn new_for(&mut self, element: &Reference, place: Place) -> Option<&'a Reference> {
        let pairs = self.pairs;
        let (_, new) = pairs.iter().find(|(old, _)| old == element)?;
        if !place.takes(new) {
            self.misfits.push((element.clone(), place));
            return None;
        }
        Some(new)
    }
}

impl LinkVisitor for Swap<'_> {
    fn feature(&mut self, id: &mut FeatureId) {
        match self.new_for(&Reference::Plane(*id), Place::Feature) {
            Some(Reference::Plane(new)) => *id = *new,
            _ => *id = (self.ids)(*id),
        }
    }

    fn face(&mut self, face: &mut FaceName) {
        let old = Reference::Sub(SubName::Face(*face));
        if let Some(Reference::Sub(SubName::Face(new))) = self.new_for(&old, Place::Face) {
            *face = *new;
            return;
        }
        face.feature = (self.ids)(face.feature);
        if let Some(copy) = &mut face.instance {
            copy.of = (self.ids)(copy.of);
        }
    }

    fn support(&mut self, support: &mut Support) {
        let new = self.new_for(&element_of(support), Place::Support);
        match (support, new) {
            // A tangent plane stays one, on the new face.
            (Support::TangentAt { face, .. }, Some(Reference::Sub(SubName::Face(new)))) => {
                *face = *new
            }
            (support, Some(new)) => {
                if let Some(new) = support_of(new) {
                    *support = new;
                }
            }
            (Support::Plane(id) | Support::Frame { system: id, .. }, None) => {
                *id = (self.ids)(*id);
            }
            (Support::Face(face) | Support::TangentAt { face, .. }, None) => self.face(face),
        }
    }

    fn edge(&mut self, edge: &mut Meet) {
        let old = Reference::Sub(SubName::Edge(edge.clone()));
        match self.new_for(&old, Place::Edge) {
            Some(Reference::Sub(SubName::Edge(new))) => *edge = new.clone(),
            _ => edge.each_face(&mut |face| self.face(face)),
        }
    }

    fn vertex(&mut self, vertex: &mut Meet) {
        let old = Reference::Sub(SubName::Vertex(vertex.clone()));
        match self.new_for(&old, Place::Vertex) {
            Some(Reference::Sub(SubName::Vertex(new))) => *vertex = new.clone(),
            _ => vertex.each_face(&mut |face| self.face(face)),
        }
    }

    fn reference(&mut self, reference: &mut Reference) {
        if let Some(new) = self.new_for(reference, Place::Reference) {
            *reference = new.clone();
            return;
        }
        match reference {
            Reference::Plane(id) | Reference::Element { sketch: id, .. } => self.feature(id),
            Reference::Sub(sub) => self.sub(sub),
            Reference::Frame(frame) => {
                if let Some(system) = &mut frame.system {
                    self.feature(system);
                }
            }
        }
    }
}
