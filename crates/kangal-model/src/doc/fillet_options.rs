// SPDX-License-Identifier: AGPL-3.0-or-later
//! What an Edge Fillet offers beyond a radius: the shape of its section and
//! what its size measures (docs/design/fillet-options.md §2), the edges it
//! keeps (§4) and the elements it stops at (§5). All optional.

use super::fillet_corners::{features, FilletCorners, OwnSize};
use super::{FeatureId, Reference, Variation};
use crate::naming::{FaceName, Meet, SubName};
use serde::{Deserialize, Serialize};

/// The shape of a fillet's section.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FilletSection {
    /// The arc of the ball.
    #[default]
    Circular,
    /// A conic tangent to both faces where the ball touches them.
    Conic,
    /// A curve that leaves each face with the face's own curvature.
    Curvature,
}

impl FilletSection {
    /// In the order of the dialog's list.
    pub const ALL: [FilletSection; 3] = [
        FilletSection::Circular,
        FilletSection::Conic,
        FilletSection::Curvature,
    ];
}

/// What a fillet's size measures.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FilletSize {
    /// The ball's radius.
    #[default]
    Radius,
    /// The straight distance between the two contacts.
    Width,
    /// None: the fillet reaches as far as the edges to keep.
    KeptEdges,
}

impl FilletSize {
    pub const ALL: [FilletSize; 3] = [FilletSize::Radius, FilletSize::Width, FilletSize::KeptEdges];
}

/// The options of an Edge Fillet. The values of a choice that is not made
/// are kept, but unused.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct FilletOptions {
    pub section: FilletSection,
    /// `Conic`: 0.05 (flat) to 0.95 (nearly the sharp edge); 0.5 is a
    /// parabola.
    #[serde(skip_serializing_if = "is_half")]
    pub conic: f64,
    /// `Curvature`: 0.05 to 0.95, how long the curve stays by the faces.
    #[serde(skip_serializing_if = "is_half")]
    pub tension: f64,
    pub size: FilletSize,
    /// `Width`: the straight distance between the contacts (mm).
    #[serde(skip_serializing_if = "is_default_width")]
    pub width: f64,
    /// Edges the fillet stops at instead of taking them up, by name in the
    /// body before the fillet.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub keep: Vec<Meet>,
    /// Elements the fillet ends on, in the order they were picked.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub limits: Vec<FilletLimit>,
    /// Edges with a size of their own, in the order they were picked.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub own: Vec<OwnSize>,
    /// The radius of the hollow edges (mm); 0: that of the raised ones.
    #[serde(skip_serializing_if = "crate::doc::is_default")]
    pub hollow: f64,
    /// Fillets that overlap on the face between them may meet in an edge.
    #[serde(skip_serializing_if = "crate::doc::is_default")]
    pub ridge: bool,
    /// The corners where the filleted edges meet.
    #[serde(skip_serializing_if = "FilletCorners::is_default")]
    pub corners: FilletCorners,
}

/// An element a fillet ends on.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FilletLimit {
    /// A plane, a face of the body, a vertex or point on a filleted edge, or
    /// with `at` that edge itself.
    pub element: Reference,
    /// A point on the edge `element` names: where it was picked, projected
    /// onto the edge at every rebuild.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<glam::DVec3>,
    /// The fillet stays on the other side: the one the plane's or the
    /// face's normal points away from.
    #[serde(default, skip_serializing_if = "crate::doc::is_default")]
    pub other_side: bool,
}

impl FilletLimit {
    /// Its face names and its other reference, to rename the features in
    /// them.
    pub fn each_name(
        &mut self,
        face: &mut dyn FnMut(&mut FaceName),
        other: &mut dyn FnMut(&mut Reference),
    ) {
        match &mut self.element {
            Reference::Sub(SubName::Face(f)) => face(f),
            Reference::Sub(SubName::Edge(e) | SubName::Vertex(e)) => e.each_face(face),
            r => other(r),
        }
    }

    /// Whether every feature it names `is_there`.
    pub fn stays(&self, is_there: impl Fn(FeatureId) -> bool) -> bool {
        self.element.features().into_iter().all(is_there)
    }
}

/// The width a new fillet starts with (mm), its radius' too.
const WIDTH: f64 = 5.0;

fn is_half(v: &f64) -> bool {
    *v == 0.5
}

fn default_width() -> f64 {
    WIDTH
}

fn is_default_width(v: &f64) -> bool {
    *v == WIDTH
}

impl Default for FilletOptions {
    fn default() -> Self {
        FilletOptions {
            section: FilletSection::Circular,
            conic: 0.5,
            tension: 0.5,
            size: FilletSize::Radius,
            width: WIDTH,
            keep: Vec::new(),
            limits: Vec::new(),
            own: Vec::new(),
            hollow: 0.0,
            ridge: false,
            corners: FilletCorners::default(),
        }
    }
}

impl FilletOptions {
    /// Is only a radius asked for, the same for all edges, in a circular
    /// section? Such fillets may overlap ([`FilletOptions::ridge`]).
    pub fn may_overlap(&self) -> bool {
        self.size == FilletSize::Radius
            && self.section == FilletSection::Circular
            && self.keep.is_empty()
            && self.limits.is_empty()
            && self.own.is_empty()
            && self.hollow == 0.0
            && self.corners.is_default()
    }

    /// Nothing asked for beyond a radius (left out of the file).
    pub fn is_default(&self) -> bool {
        *self == FilletOptions::default()
    }

    /// Features the edges and the limits are named by.
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        let own = self.own.iter().map(|o| &o.edge);
        let edges = self.keep.iter().chain(own).flat_map(features);
        let limits = self.limits.iter().flat_map(|l| l.element.features());
        edges.chain(limits).chain(self.corners.references())
    }

    /// Drops the kept edges and limits named by a feature that `is_there`
    /// says is gone.
    pub fn drop_lost(&mut self, is_there: impl Fn(FeatureId) -> bool) {
        self.keep
            .retain(|e| e.faces.iter().all(|f| is_there(f.feature)));
        self.limits.retain(|l| l.stays(&is_there));
        self.own.retain(|o| features(&o.edge).all(&is_there));
        self.corners.drop_lost(&is_there);
    }

    /// Every face name and every other reference, to rename the features in
    /// them.
    pub fn each_name(
        &mut self,
        face: &mut dyn FnMut(&mut FaceName),
        other: &mut dyn FnMut(&mut Reference),
    ) {
        self.keep.iter_mut().for_each(|e| e.each_face(&mut *face));
        self.own
            .iter_mut()
            .for_each(|o| o.edge.each_face(&mut *face));
        self.corners.each_name(&mut *face);
        for l in &mut self.limits {
            l.each_name(face, other);
        }
    }

    /// The kernel's section shape.
    pub fn shape(&self) -> kangal_kernel::fillet::SectionShape {
        section_shape(self.section, self.conic, self.tension)
    }
}

/// The kernel's shape of a section with its two values.
pub fn section_shape(
    section: FilletSection,
    conic: f64,
    tension: f64,
) -> kangal_kernel::fillet::SectionShape {
    use kangal_kernel::fillet::SectionShape;
    match section {
        FilletSection::Circular => SectionShape::Circular,
        FilletSection::Conic => SectionShape::Conic(conic),
        FilletSection::Curvature => SectionShape::Curvature(tension),
    }
}

/// What gives the size of a Face-Face Fillet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FaceFilletSize {
    /// One radius.
    #[default]
    Radius,
    /// A radius at each end.
    TwoRadii,
    /// The edges of one of the faces the round reaches up to.
    HoldCurve,
}

impl FaceFilletSize {
    /// In the order of the dialog's list.
    pub const ALL: [FaceFilletSize; 3] = [
        FaceFilletSize::Radius,
        FaceFilletSize::TwoRadii,
        FaceFilletSize::HoldCurve,
    ];
}

/// Face-Face Fillet: a round of a given radius between two faces of the body
/// that need not touch; whatever lies between the lines it touches them along
/// is gone (docs/design/fillet-options.md §6).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FaceFillet {
    /// The two faces, by name in the body before the feature.
    pub faces: Vec<FaceName>,
    /// The ball's radius (mm); with `TwoRadii` at the end from which the
    /// first face lies on the left, seen from outside.
    pub radius: f64,
    #[serde(default, skip_serializing_if = "crate::doc::is_default")]
    pub size: FaceFilletSize,
    /// `TwoRadii`: the radius at the other end (mm).
    #[serde(default = "default_width", skip_serializing_if = "is_default_width")]
    pub end_radius: f64,
    /// `TwoRadii`: how the one goes over into the other.
    #[serde(default, skip_serializing_if = "Variation::is_cubic")]
    pub variation: Variation,
    /// `HoldCurve`: edges of one of the two faces, by name in the body
    /// before the feature; the round touches that face along them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hold: Vec<Meet>,
    #[serde(default, skip_serializing_if = "crate::doc::is_default")]
    pub section: FilletSection,
    /// `Conic`: as in [`FilletOptions`].
    #[serde(default = "half", skip_serializing_if = "is_half")]
    pub conic: f64,
    /// `Curvature`: as in [`FilletOptions`].
    #[serde(default = "half", skip_serializing_if = "is_half")]
    pub tension: f64,
}

fn half() -> f64 {
    0.5
}

impl Default for FaceFillet {
    fn default() -> Self {
        FaceFillet {
            faces: Vec::new(),
            radius: 5.0,
            size: FaceFilletSize::Radius,
            end_radius: WIDTH,
            variation: Variation::Cubic,
            hold: Vec::new(),
            section: FilletSection::Circular,
            conic: 0.5,
            tension: 0.5,
        }
    }
}

impl FaceFillet {
    /// Features whose faces it names.
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        let hold = self.hold.iter().flat_map(features);
        self.faces.iter().map(|n| n.feature).chain(hold)
    }

    /// The kernel's section shape.
    pub fn shape(&self) -> kangal_kernel::fillet::SectionShape {
        section_shape(self.section, self.conic, self.tension)
    }
}
