// SPDX-License-Identifier: AGPL-3.0-or-later
//! The links of a feature: every place where its definition names another
//! feature, by its id, by a face or an edge of its solid, or by an element
//! of a sketch or a set (docs/design/feature-templates.md, step 1).
//!
//! One walk serves everything that has to see or change them all: copies
//! under new ids ([`FeatureKind::remap_ids`]) and the inputs of a template.
//! A new tool implements [`Links`] for its data in the file of its area and
//! adds its line to [`FeatureKind::visit_links`].

pub mod graphs;
mod part;
mod patterns;
mod places;
mod references;
mod same_curves;
mod sheet_metal;
mod surface;
mod swap;

pub use places::{links_to, Link, Place};
pub use same_curves::first_unlike;
pub use swap::Swap;

use crate::doc::{FeatureId, FeatureKind, Reference};
use crate::naming::{FaceName, Meet, SubName};
use crate::sketch::Support;

/// What is done with each link of a feature. A form without a method of its
/// own is taken apart into the forms it holds, down to the features' ids.
pub trait LinkVisitor {
    fn feature(&mut self, id: &mut FeatureId);

    /// A face: the feature that made it, and the pattern of a copied one.
    fn face(&mut self, face: &mut FaceName) {
        self.feature(&mut face.feature);
        if let Some(copy) = &mut face.instance {
            self.feature(&mut copy.of);
        }
    }

    /// What a sketch lies on, or what a limit stops at.
    fn support(&mut self, support: &mut Support) {
        match support {
            Support::Plane(id) => self.feature(id),
            Support::Face(face) | Support::TangentAt { face, .. } => self.face(face),
            Support::Frame { system, .. } => self.feature(system),
        }
    }

    /// An edge, by the faces that meet in it.
    fn edge(&mut self, edge: &mut Meet) {
        edge.each_face(&mut |face| self.face(face));
    }

    /// A vertex, by the faces that meet in it.
    fn vertex(&mut self, vertex: &mut Meet) {
        vertex.each_face(&mut |face| self.face(face));
    }

    /// A face, an edge or a vertex.
    fn sub(&mut self, sub: &mut SubName) {
        match sub {
            SubName::Face(face) => self.face(face),
            SubName::Edge(edge) => self.edge(edge),
            SubName::Vertex(vertex) => self.vertex(vertex),
        }
    }

    fn reference(&mut self, reference: &mut Reference) {
        match reference {
            Reference::Plane(id) => self.feature(id),
            Reference::Sub(sub) => self.sub(sub),
            Reference::Element { sketch, .. } => self.feature(sketch),
            Reference::Frame(frame) => {
                if let Some(system) = &mut frame.system {
                    self.feature(system);
                }
            }
        }
    }
}

/// The data of a feature that names other features.
pub(crate) trait Links {
    /// Shows every link to `v`, which may change it.
    fn visit(&mut self, v: &mut dyn LinkVisitor);
}

/// Links that are references only, all given by `references_mut`.
macro_rules! links_by_references {
    ($($data:ty),* $(,)?) => {
        $(impl crate::links::Links for $data {
            fn visit(&mut self, v: &mut dyn crate::links::LinkVisitor) {
                for r in self.references_mut() {
                    v.reference(r);
                }
            }
        })*
    };
}
pub(crate) use links_by_references;

/// Gives every id it meets a new one.
struct Remap<'a>(&'a mut dyn FnMut(FeatureId) -> FeatureId);

impl LinkVisitor for Remap<'_> {
    fn feature(&mut self, id: &mut FeatureId) {
        *id = (self.0)(*id);
    }
}

impl FeatureKind {
    /// Replaces every feature id the kind stores (references, objects,
    /// face names) by `map(id)`. Element and constraint ids are not
    /// feature ids and stay.
    pub fn remap_ids(&mut self, map: &mut dyn FnMut(FeatureId) -> FeatureId) {
        self.visit_links(&mut Remap(map));
    }

    /// Shows every link the kind stores to `v`, which may change it.
    pub fn visit_links(&mut self, v: &mut dyn LinkVisitor) {
        match self {
            FeatureKind::Plane(_)
            | FeatureKind::Body
            | FeatureKind::AxisSystems
            | FeatureKind::DatumSolid(_)
            | FeatureKind::DatumShape(_)
            | FeatureKind::Mesh(_)
            | FeatureKind::SheetMetalParameters(_) => {}
            FeatureKind::Artisan(x) => x.visit(v),
            FeatureKind::Implicit(x) => x.visit(v),
            kind @ (FeatureKind::Network(_)
            | FeatureKind::Corner(_)
            | FeatureKind::Deform(_)
            | FeatureKind::Near(_)
            | FeatureKind::Untrim(_)
            | FeatureKind::SurfacePattern(_)) => crate::shaping::references_mut(kind)
                .into_iter()
                .for_each(|r| v.reference(r)),
            FeatureKind::Pad(x) | FeatureKind::Pocket(x) => x.visit(v),
            FeatureKind::Shaft(x) | FeatureKind::Groove(x) => x.visit(v),
            FeatureKind::Rib(x) | FeatureKind::Slot(x) => x.visit(v),
            FeatureKind::MultiSections(x) | FeatureKind::RemovedMultiSections(x) => x.visit(v),
            FeatureKind::Add(x)
            | FeatureKind::Remove(x)
            | FeatureKind::Intersect(x)
            | FeatureKind::Assemble(x) => x.visit(v),
            FeatureKind::GeometricalSet(x) => x.visit(v),
            FeatureKind::RefPoint(x) => x.visit(v),
            FeatureKind::RefLine(x) => x.visit(v),
            FeatureKind::RefPlane(x) => x.visit(v),
            FeatureKind::AxisSystem(x) => x.visit(v),
            FeatureKind::Measure(x) => x.visit(v),
            FeatureKind::Sketch(x) => x.visit(v),
            FeatureKind::Scaling(x) => x.visit(v),
            FeatureKind::AxisToAxis(x) => x.visit(v),
            FeatureKind::Affinity(x) => x.visit(v),
            FeatureKind::Translation(x) => x.visit(v),
            FeatureKind::Rotation(x) => x.visit(v),
            FeatureKind::Symmetry(x) => x.visit(v),
            FeatureKind::RectPattern(x) => x.visit(v),
            FeatureKind::CircPattern(x) => x.visit(v),
            FeatureKind::UserPattern(x) => x.visit(v),
            FeatureKind::Mirror(x) => x.visit(v),
            FeatureKind::Hole(x) => x.visit(v),
            FeatureKind::Chamfer(x) => x.visit(v),
            FeatureKind::EdgeFillet(x) => x.visit(v),
            FeatureKind::TritangentFillet(x) => x.visit(v),
            FeatureKind::FaceFillet(x) => x.visit(v),
            FeatureKind::Shell(x) => x.visit(v),
            FeatureKind::Thickness(x) => x.visit(v),
            FeatureKind::DraftAngle(x) => x.visit(v),
            FeatureKind::Stiffener(x) => x.visit(v),
            FeatureKind::ThreadTap(x) => x.visit(v),
            FeatureKind::Split(x) => x.visit(v),
            FeatureKind::Piece(x) => v.feature(&mut x.of),
            FeatureKind::MouldHalves(x) => x.visit(v),
            FeatureKind::ThickSurface(x) => x.visit(v),
            FeatureKind::Layup(x) => x.visit(v),
            FeatureKind::CloseSurface(x) => x.visit(v),
            FeatureKind::SewSurface(x) => x.visit(v),
            FeatureKind::RemoveFace(x) => x.visit(v),
            FeatureKind::ReplaceFace(x) => x.visit(v),
            FeatureKind::MoveFace(x) => x.visit(v),
            FeatureKind::RemoveLump(x) => x.visit(v),
            FeatureKind::SolidCombine(x) => x.visit(v),
            FeatureKind::SolidConversion(x) => x.visit(v),
            FeatureKind::MeshConversion(x) => x.visit(v),
            FeatureKind::BladedWheel(x) => x.visit(v),
            FeatureKind::Lens(x) => x.visit(v),
            FeatureKind::SurfaceExtrude(x) => x.visit(v),
            FeatureKind::SurfaceRevolve(x) => x.visit(v),
            FeatureKind::Extract(x) => x.visit(v),
            FeatureKind::Circle(x) => x.visit(v),
            FeatureKind::Polyline(x) => x.visit(v),
            FeatureKind::Sphere(x) => x.visit(v),
            FeatureKind::Cylinder(x) => x.visit(v),
            FeatureKind::Helix(x) => x.visit(v),
            FeatureKind::Spline(x) => x.visit(v),
            FeatureKind::Parallel(x) => x.visit(v),
            FeatureKind::Sweep(x) => x.visit(v),
            FeatureKind::MultiSectionsSurface(x) => x.visit(v),
            FeatureKind::Fill(x) => x.visit(v),
            FeatureKind::Intersection(x) => x.visit(v),
            FeatureKind::Projection(x) => x.visit(v),
            FeatureKind::Boundary(x) => x.visit(v),
            FeatureKind::Join(x) => x.visit(v),
            FeatureKind::Healing(x) => x.visit(v),
            FeatureKind::Invert(x) => x.visit(v),
            FeatureKind::Disassemble(x) => x.visit(v),
            FeatureKind::Moved(x) => x.visit(v),
            FeatureKind::SurfaceSplit(x) => x.visit(v),
            FeatureKind::Trim(x) => x.visit(v),
            FeatureKind::Rebuild(x) => x.visit(v),
            FeatureKind::ControlPoints(x) => x.visit(v),
            FeatureKind::MatchCurve(x) => x.visit(v),
            FeatureKind::MatchSurface(x) => x.visit(v),
            FeatureKind::SurfaceOffset(x) => x.visit(v),
            FeatureKind::Extrapolate(x) => x.visit(v),
            FeatureKind::Blend(x) => x.visit(v),
            FeatureKind::SurfaceFillet(x) => x.visit(v),
            FeatureKind::SkinFillet(x) => x.visit(v),
            FeatureKind::Develop(x) => x.visit(v),
            FeatureKind::CurveSmooth(x) => x.visit(v),
            FeatureKind::TableCurve(x) => x.visit(v),
            FeatureKind::FormFinding(x) => x.visit(v),
            FeatureKind::CurveOffset3D(x) => x.visit(v),
            FeatureKind::Combine(x) => x.visit(v),
            FeatureKind::ReflectLine(x) => x.visit(v),
            FeatureKind::Spine(x) => x.visit(v),
            FeatureKind::IsoCurve(x) => x.visit(v),
            FeatureKind::Spiral(x) => x.visit(v),
            FeatureKind::PointRepetition(x) => x.visit(v),
            FeatureKind::ConnectCurve(x) => x.visit(v),
            FeatureKind::Law(x) => x.visit(v),
            FeatureKind::SurfaceCheck(x) => {
                x.elements.iter_mut().for_each(|f| v.feature(f));
                x.direction.iter_mut().for_each(|r| v.reference(r));
                x.skin.against.iter_mut().for_each(|f| v.feature(f));
                x.skin.references_mut().for_each(|r| v.reference(r));
            }
            FeatureKind::Extremum(x) => x.visit(v),
            FeatureKind::ExtremumPolar(x) => x.visit(v),
            FeatureKind::SmWallOnEdge(x) => x.visit(v),
            FeatureKind::SmWall(x) => x.visit(v),
            FeatureKind::SmCutout(x) => x.visit(v),
            FeatureKind::SmFlange(x) => x.visit(v),
            FeatureKind::SmBendFromFlat(x) => x.visit(v),
            FeatureKind::SmCorners(x) => x.visit(v),
            FeatureKind::SmClose(x) => x.visit(v),
            FeatureKind::SmRolled(x) => x.visit(v),
            FeatureKind::SmTransition(x) => x.visit(v),
            FeatureKind::SmFromSolid(x) => x.visit(v),
            FeatureKind::SmStamp(x) => x.visit(v),
            FeatureKind::SmMark(x) => x.visit(v),
            FeatureKind::SmOutline(x) => x.visit(v),
            FeatureKind::UnionTrim(x) => x.visit(v),
            FeatureKind::Volute(x) => x.visit(v),
            FeatureKind::MouldHoles(x) => x.visit(v),
            FeatureKind::StandardPart(x) => x.visit(v),
            FeatureKind::Frame(x) => x.visit(v),
            FeatureKind::CableBundle(x) => x.visit(v),
            FeatureKind::PipeRun(x) => x.visit(v),
            FeatureKind::Hose(x) => x.visit(v),
            FeatureKind::CageSkin(x) => x.references_mut().for_each(|r| v.reference(r)),
            // new-tool: visit_links
        }
    }
}
