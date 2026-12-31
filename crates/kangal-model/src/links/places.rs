// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which elements a feature's links name, and what another element must be
//! to take the place of one (docs/design/feature-templates.md, section 3).

use super::LinkVisitor;
use crate::doc::{FeatureId, FeatureKind, Reference};
use crate::naming::{FaceName, Meet, SubName};
use crate::reference::{FramePart, FrameRef};
use crate::sketch::Support;

/// The form a link is stored in: it decides what can take its place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// What a sketch lies on or a limit stops at: a plane or a face.
    Support,
    /// Any element: the feature checks what it needs of it.
    Reference,
    /// A face of a solid by name (a shell's, a draft's).
    Face,
    /// An edge of a solid by name (a fillet's).
    Edge,
    /// A vertex of a solid by name.
    Vertex,
    /// A whole feature (a profile's sketch, the object of a pattern).
    Feature,
}

impl Place {
    /// Can `element` be stored here?
    pub fn takes(self, element: &Reference) -> bool {
        match self {
            Place::Support => support_of(element).is_some(),
            Place::Reference => true,
            Place::Face => matches!(element, Reference::Sub(SubName::Face(_))),
            Place::Edge => matches!(element, Reference::Sub(SubName::Edge(_))),
            Place::Vertex => matches!(element, Reference::Sub(SubName::Vertex(_))),
            Place::Feature => matches!(element, Reference::Plane(_)),
        }
    }
}

/// `support` as a general reference.
pub(super) fn element_of(support: &Support) -> Reference {
    match support {
        Support::Plane(id) => Reference::Plane(*id),
        Support::Face(face) | Support::TangentAt { face, .. } => {
            Reference::Sub(SubName::Face(*face))
        }
        Support::Frame { system, part } => Reference::Frame(FrameRef::of(*system, *part)),
    }
}

/// `element` as what a sketch lies on, when it can be: a plane, a face, a
/// plane of an axis system of the part.
pub(super) fn support_of(element: &Reference) -> Option<Support> {
    match element {
        Reference::Plane(id) => Some(Support::Plane(*id)),
        Reference::Sub(SubName::Face(face)) => Some(Support::Face(*face)),
        Reference::Frame(FrameRef {
            system: Some(system),
            part: part @ (FramePart::Xy | FramePart::Yz | FramePart::Zx),
        }) => Some(Support::Frame {
            system: *system,
            part: *part,
        }),
        _ => None,
    }
}

/// One element that links name, and the forms they are stored in.
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub element: Reference,
    pub places: Vec<Place>,
}

/// The elements of features `wanted` holds for that `kinds` name, each once,
/// in the order they are met. An edge between a wanted face and another one
/// is no element of its own: the wanted face is.
pub fn links_to<'a>(
    kinds: impl Iterator<Item = &'a FeatureKind>,
    wanted: &dyn Fn(FeatureId) -> bool,
) -> Vec<Link> {
    let mut finder = Finder {
        wanted,
        found: Vec::new(),
    };
    for kind in kinds {
        // The walk may change what it sees; this one changes nothing.
        kind.clone().visit_links(&mut finder);
    }
    finder.found
}

struct Finder<'a> {
    wanted: &'a dyn Fn(FeatureId) -> bool,
    found: Vec<Link>,
}

impl Finder<'_> {
    fn add(&mut self, element: Reference, place: Place) {
        let at = self.found.iter().position(|l| l.element == element);
        let at = at.unwrap_or_else(|| {
            self.found.push(Link {
                element,
                places: Vec::new(),
            });
            self.found.len() - 1
        });
        let places = &mut self.found[at].places;
        if !places.contains(&place) {
            places.push(place);
        }
    }

    /// An edge or vertex: itself when all its faces are wanted, else the
    /// wanted ones of them.
    fn meet(&mut self, meet: &mut Meet, name: fn(Meet) -> SubName, place: Place) {
        if meet.faces.iter().all(|f| (self.wanted)(f.feature)) {
            self.add(Reference::Sub(name(meet.clone())), place);
        } else {
            for face in &mut meet.faces {
                self.face(face);
            }
        }
    }
}

impl LinkVisitor for Finder<'_> {
    fn feature(&mut self, id: &mut FeatureId) {
        if (self.wanted)(*id) {
            self.add(Reference::Plane(*id), Place::Feature);
        }
    }

    fn face(&mut self, face: &mut FaceName) {
        if (self.wanted)(face.feature) {
            self.add(Reference::Sub(SubName::Face(*face)), Place::Face);
        } else if let Some(copy) = &mut face.instance {
            self.feature(&mut copy.of);
        }
    }

    fn support(&mut self, support: &mut Support) {
        if (self.wanted)(support.feature()) {
            self.add(element_of(support), Place::Support);
        }
    }

    fn edge(&mut self, edge: &mut Meet) {
        self.meet(edge, SubName::Edge, Place::Edge);
    }

    fn vertex(&mut self, vertex: &mut Meet) {
        self.meet(vertex, SubName::Vertex, Place::Vertex);
    }

    fn reference(&mut self, reference: &mut Reference) {
        let features = reference.features();
        let whole = !features.is_empty() && features.iter().all(|&f| (self.wanted)(f));
        match reference {
            _ if whole => self.add(reference.clone(), Place::Reference),
            Reference::Sub(sub) => self.sub(sub),
            _ => {}
        }
    }
}
