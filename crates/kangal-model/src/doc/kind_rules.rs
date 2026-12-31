// SPDX-License-Identifier: AGPL-3.0-or-later
//! What each kind of feature is (solid, dress-up, container, ...) and what it
//! refers to.

use super::{BooleanOp, ChamferObject, Extrusion, FeatureId, FeatureKind, Reference, Revolution};
use crate::naming::FaceName;

impl FeatureKind {
    /// The extrusion of a pad or pocket.
    pub fn extrusion(&self) -> Option<&Extrusion> {
        match self {
            FeatureKind::Pad(e) | FeatureKind::Pocket(e) => Some(e),
            _ => None,
        }
    }

    /// The revolution of a shaft or groove.
    pub fn revolution(&self) -> Option<&Revolution> {
        match self {
            FeatureKind::Shaft(r) | FeatureKind::Groove(r) => Some(r),
            _ => None,
        }
    }

    /// The sketch a sketch-based feature consumes: its profile, or a hole's
    /// positioning sketch (shown under it in the tree).
    pub fn profile_sketch(&self) -> Option<FeatureId> {
        match self {
            FeatureKind::Hole(h) => Some(h.sketch),
            FeatureKind::Stiffener(x) => Some(x.sketch),
            FeatureKind::Rib(x) | FeatureKind::Slot(x) => {
                Some(x.sketch).filter(|_| x.profile_in_sketch())
            }
            _ => self
                .extrusion()
                .filter(|e| e.profile_in_sketch())
                .map(|e| e.sketch)
                .or_else(|| {
                    self.revolution()
                        .filter(|r| r.profile_in_sketch())
                        .map(|r| r.sketch)
                }),
        }
    }

    /// Features that change a body's solid: add to it, remove from it,
    /// dress it up, move it, or combine another body with it.
    pub fn is_solid_feature(&self) -> bool {
        self.profile_sketch().is_some()
            || self.extrusion().is_some()
            || self.revolution().is_some()
            || self.is_dress_up()
            || self.is_face_dress_up()
            || self.is_transformation()
            || matches!(self, FeatureKind::Rib(_) | FeatureKind::Slot(_))
            || self.is_pattern()
            || self.boolean().is_some()
            || self.is_tool_feature()
    }

    /// Solid features of a kind that none of the groups above holds: the
    /// kinds `cargo xtask new-tool` adds start here, and move to a group
    /// (dress-up, pattern, ...) when the tool's behaviour joins one.
    #[allow(clippy::match_single_binding, clippy::match_like_matches_macro)]
    pub fn is_tool_feature(&self) -> bool {
        match self {
            FeatureKind::ThreadTap(_) => true,
            FeatureKind::MultiSections(_) => true,
            FeatureKind::RemovedMultiSections(_) => true,
            FeatureKind::Split(_) => true,
            FeatureKind::ThickSurface(_) => true,
            FeatureKind::Layup(_) => true,
            FeatureKind::CloseSurface(_) => true,
            FeatureKind::DatumSolid(_) => true,
            FeatureKind::Piece(_) => true,
            FeatureKind::MouldHalves(_) => true,
            FeatureKind::SmWallOnEdge(_) => true,
            FeatureKind::SmWall(_) => true,
            FeatureKind::SmCutout(_) => true,
            FeatureKind::SmFlange(_) => true,
            FeatureKind::SmBendFromFlat(_) => true,
            FeatureKind::SmCorners(_) => true,
            FeatureKind::SmClose(_) => true,
            FeatureKind::SmRolled(_) => true,
            FeatureKind::SmTransition(_) => true,
            FeatureKind::SmFromSolid(_) => true,
            FeatureKind::SmStamp(_) => true,
            FeatureKind::SmMark(_) => true,
            FeatureKind::SmOutline(_) => true,
            FeatureKind::SolidConversion(_) => true,
            FeatureKind::RemoveFace(_) => true,
            FeatureKind::ReplaceFace(_) => true,
            FeatureKind::MoveFace(_) => true,
            FeatureKind::RemoveLump(_) => true,
            FeatureKind::SolidCombine(_) => true,
            FeatureKind::SewSurface(_) => true,
            FeatureKind::TritangentFillet(_) => true,
            FeatureKind::FaceFillet(_) => true,
            FeatureKind::BladedWheel(_) => true,
            FeatureKind::Volute(_) => true,
            FeatureKind::MouldHoles(_) => true,
            FeatureKind::Lens(_) => true,
            FeatureKind::StandardPart(_) => true,
            FeatureKind::Frame(_) => true,
            FeatureKind::CableBundle(_) => true,
            FeatureKind::PipeRun(_) | FeatureKind::Hose(_) => true,
            // new-tool: tool feature
            _ => false,
        }
    }

    /// Can it act on a Generative Texture result in a geometrical set
    /// (implicit-core.md §13): a Pad, Pocket, Shaft, Groove, Hole, or a pattern
    /// or mirror of those?
    pub fn acts_on_texture(&self) -> bool {
        matches!(
            self,
            FeatureKind::Pad(_)
                | FeatureKind::Pocket(_)
                | FeatureKind::Shaft(_)
                | FeatureKind::Groove(_)
                | FeatureKind::Hole(_)
        ) || self.is_pattern()
    }

    /// Is it a Generative Texture result of its own: an implicit body, a
    /// mesh conversion or a mesh (imported or baked)?
    pub fn is_texture_result(&self) -> bool {
        matches!(
            self,
            FeatureKind::Implicit(_) | FeatureKind::MeshConversion(_) | FeatureKind::Mesh(_)
        ) || matches!(self, FeatureKind::Artisan(a) if a.gives_texture())
    }

    /// Is it a pattern or a mirror (docs/design/features.md §13)?
    pub fn is_pattern(&self) -> bool {
        matches!(
            self,
            FeatureKind::RectPattern(_)
                | FeatureKind::CircPattern(_)
                | FeatureKind::UserPattern(_)
                | FeatureKind::Mirror(_)
        )
    }

    /// The features a pattern or mirror copies (empty: the current solid).
    pub fn pattern_objects(&self) -> &[FeatureId] {
        match self {
            FeatureKind::RectPattern(p) => &p.objects,
            FeatureKind::CircPattern(p) => &p.objects,
            FeatureKind::UserPattern(p) => &p.objects,
            FeatureKind::Mirror(m) => &m.objects,
            _ => &[],
        }
    }

    /// The instance numbers a pattern does not make.
    pub fn pattern_skipped(&self) -> &[u32] {
        match self {
            FeatureKind::RectPattern(p) => &p.skipped,
            FeatureKind::CircPattern(p) => &p.skipped,
            FeatureKind::UserPattern(p) => &p.skipped,
            _ => &[],
        }
    }

    /// How many instances a pattern has, the original included, as its
    /// values give them (`None` when they give none, or for other kinds).
    pub fn pattern_count(&self) -> Option<u32> {
        match self {
            FeatureKind::RectPattern(p) => {
                let (a, _) = p.first.layout().ok()?;
                let (b, _) = p.second.layout().ok()?;
                a.checked_mul(b)
            }
            FeatureKind::CircPattern(p) => p.count().ok(),
            FeatureKind::Mirror(_) => Some(2),
            // A user pattern's count is its sketch's points (`Document::
            // user_pattern_count`).
            _ => None,
        }
    }

    /// A boolean feature's operation and operated body.
    pub fn boolean(&self) -> Option<(BooleanOp, FeatureId)> {
        match self {
            FeatureKind::Add(o) => Some((BooleanOp::Add, o.body)),
            FeatureKind::Remove(o) => Some((BooleanOp::Remove, o.body)),
            FeatureKind::Intersect(o) => Some((BooleanOp::Intersect, o.body)),
            FeatureKind::Assemble(o) => Some((BooleanOp::Assemble, o.body)),
            // The union of the two, with pieces left out.
            FeatureKind::UnionTrim(o) => Some((BooleanOp::Add, o.body)),
            _ => None,
        }
    }

    /// Is it a Translation, Rotation or Symmetry of the body?
    pub fn is_transformation(&self) -> bool {
        matches!(
            self,
            FeatureKind::Translation(_)
                | FeatureKind::Rotation(_)
                | FeatureKind::Symmetry(_)
                | FeatureKind::Scaling(_)
                | FeatureKind::AxisToAxis(_)
                | FeatureKind::Affinity(_)
        )
    }

    /// The rules of the copies of a pattern (a mirror has none).
    pub fn copy_rules(&self) -> Option<&super::CopyRules> {
        match self {
            FeatureKind::RectPattern(p) => Some(&p.rules),
            FeatureKind::CircPattern(p) => Some(&p.rules),
            FeatureKind::UserPattern(p) => Some(&p.rules),
            _ => None,
        }
    }

    /// The geometry a transformation refers to.
    pub fn references(&self) -> Vec<&Reference> {
        match self {
            FeatureKind::Translation(t) => t.used(),
            FeatureKind::Rotation(r) => r.used(),
            FeatureKind::Symmetry(s) => vec![&s.reference],
            FeatureKind::Scaling(s) => vec![&s.reference],
            FeatureKind::AxisToAxis(a) => vec![&a.reference, &a.target],
            FeatureKind::Affinity(a) => a.used(),
            FeatureKind::RectPattern(p) => {
                let mut refs: Vec<&Reference> = p.first.reference.iter().collect();
                if p.second.is_used() {
                    refs.extend(p.second.reference.iter());
                }
                refs
            }
            FeatureKind::CircPattern(p) => p.axis.iter().collect(),
            FeatureKind::UserPattern(p) => {
                let places = p.places.as_ref().and_then(|x| x.reference());
                p.anchor.iter().chain(places).collect()
            }
            FeatureKind::Mirror(m) => vec![&m.element],
            FeatureKind::Hole(h) => h.direction.iter().collect(),
            FeatureKind::Pad(p) | FeatureKind::Pocket(p) => {
                p.direction.iter().chain(p.ends.references()).collect()
            }
            _ => Vec::new(),
        }
    }

    /// Features the user can redefine (double-click, Definition...).
    pub fn is_editable(&self) -> bool {
        matches!(
            self,
            FeatureKind::Sketch(_)
                | FeatureKind::Measure(_)
                | FeatureKind::Law(_)
                | FeatureKind::SurfaceCheck(_)
                | FeatureKind::SheetMetalParameters(_)
                | FeatureKind::SurfaceExtrude(_)
                | FeatureKind::SurfaceRevolve(_)
        ) || self.is_geometry_feature()
            || self.is_solid_feature()
            || self.is_reference_element()
    }

    /// Is it a feature whose result is a sheet, a wire or points (a
    /// surface or curve feature, surfaces.md §3)? Its result is a body of
    /// its own in the update, shown and named like a body's; it lives in a
    /// geometrical set, never in a body.
    pub fn is_geometry_feature(&self) -> bool {
        matches!(
            self,
            FeatureKind::Extract(_)
                | FeatureKind::SurfaceExtrude(_)
                | FeatureKind::SurfaceRevolve(_)
                | FeatureKind::Circle(_)
                | FeatureKind::Polyline(_)
                | FeatureKind::Sphere(_)
                | FeatureKind::Helix(_)
                | FeatureKind::Spline(_)
                | FeatureKind::Parallel(_)
                | FeatureKind::Sweep(_)
                | FeatureKind::MultiSectionsSurface(_)
                | FeatureKind::Fill(_)
                | FeatureKind::Cylinder(_)
                | FeatureKind::Intersection(_)
                | FeatureKind::Projection(_)
                | FeatureKind::Boundary(_)
                | FeatureKind::Join(_)
                | FeatureKind::Healing(_)
                | FeatureKind::Invert(_)
                | FeatureKind::Disassemble(_)
                | FeatureKind::Moved(_)
                | FeatureKind::SurfaceSplit(_)
                | FeatureKind::Trim(_)
                | FeatureKind::Mesh(_)
                | FeatureKind::DatumShape(_)
                | FeatureKind::Artisan(_)
                | FeatureKind::Rebuild(_)
                | FeatureKind::ControlPoints(_)
                | FeatureKind::MatchCurve(_)
                | FeatureKind::MatchSurface(_)
                | FeatureKind::Implicit(_)
                | FeatureKind::MeshConversion(_)
                | FeatureKind::SurfaceOffset(_)
                | FeatureKind::Extrapolate(_)
                | FeatureKind::Blend(_)
                | FeatureKind::SurfaceFillet(_)
                | FeatureKind::SkinFillet(_)
                | FeatureKind::Develop(_)
                | FeatureKind::CurveSmooth(_)
                | FeatureKind::TableCurve(_)
                | FeatureKind::FormFinding(_)
                | FeatureKind::CurveOffset3D(_)
                | FeatureKind::Combine(_)
                | FeatureKind::ReflectLine(_)
                | FeatureKind::Spine(_)
                | FeatureKind::IsoCurve(_)
                | FeatureKind::Spiral(_)
                | FeatureKind::Extremum(_)
                | FeatureKind::ExtremumPolar(_)
                | FeatureKind::PointRepetition(_)
                | FeatureKind::ConnectCurve(_)
                | FeatureKind::Network(_)
                | FeatureKind::Corner(_)
                | FeatureKind::Deform(_)
                | FeatureKind::Near(_)
                | FeatureKind::Untrim(_)
                | FeatureKind::SurfacePattern(_)
                | FeatureKind::CageSkin(_)
        )
    }

    /// The bodies it reads whole, as they are at their end: a layup the solid
    /// it fills, a Generative Texture feature a part body's final solid, so it updates after
    /// the body's last feature (as a boolean does after its operated body).
    pub fn whole_bodies(&self) -> Vec<FeatureId> {
        match self {
            FeatureKind::Implicit(x) => x.whole_bodies(),
            FeatureKind::MeshConversion(x) => x.references().collect(),
            FeatureKind::MouldHalves(x) => x.body.into_iter().collect(),
            FeatureKind::Layup(x) => x.solid_of().into_iter().collect(),
            _ => Vec::new(),
        }
    }

    /// Is it a container of features: a body or a geometrical set
    /// (features.md §16)?
    pub fn is_container(&self) -> bool {
        matches!(self, FeatureKind::Body | FeatureKind::GeometricalSet(_))
    }

    /// Is it a reference element: a Point, Line, Plane or Axis System
    /// feature?
    pub fn is_reference_element(&self) -> bool {
        matches!(
            self,
            FeatureKind::RefPoint(_)
                | FeatureKind::RefLine(_)
                | FeatureKind::RefPlane(_)
                | FeatureKind::AxisSystem(_)
        )
    }

    /// The geometry a reference element's definition names.
    pub fn element_references(&self) -> Vec<&Reference> {
        match self {
            FeatureKind::RefPoint(d) => d.references(),
            FeatureKind::RefLine(d) => d.references(),
            FeatureKind::RefPlane(d) => d.references(),
            FeatureKind::AxisSystem(d) => d.references(),
            _ => Vec::new(),
        }
    }

    /// Dress-up features: they change the body's solid without a sketch.
    pub fn is_dress_up(&self) -> bool {
        matches!(self, FeatureKind::Chamfer(_) | FeatureKind::EdgeFillet(_))
    }

    /// Dress-ups that work on faces of the whole body (Shell, Thickness):
    /// like edge dress-ups they stay when a Delete takes some of their
    /// faces ([`Document::delete_kept`](super::Document::delete_kept)), and a pattern copies
    /// what they changed (docs/design/pattern-copies.md).
    pub fn is_face_dress_up(&self) -> bool {
        matches!(
            self,
            FeatureKind::Shell(_) | FeatureKind::Thickness(_) | FeatureKind::DraftAngle(_)
        )
    }

    /// The faces a Shell or Thickness names (none for other kinds).
    pub fn dress_up_faces(&self) -> Vec<FaceName> {
        match self {
            FeatureKind::Shell(s) => s
                .removed
                .iter()
                .chain(s.others.iter().map(|o| &o.face))
                .chain(&s.ignored)
                .copied()
                .collect(),
            FeatureKind::Thickness(t) => t
                .faces
                .iter()
                .chain(t.others.iter().map(|o| &o.face))
                .chain(&t.ignored)
                .copied()
                .collect(),
            FeatureKind::DraftAngle(d) => d.faces.clone(),
            _ => Vec::new(),
        }
    }

    /// The features this one refers to and needs (a sketch's support, a
    /// pad's profile and limits, the faces a dress-up names, a hole's
    /// sketch, a transformation's references, a boolean's operated body):
    /// `Document::users_of`,
    /// deleting, and the check of a loaded file read it. An unused stored
    /// reference (a Translation's direction in Coordinates mode) is not one.
    pub fn depends_on(&self) -> Vec<FeatureId> {
        let mut ids: Vec<FeatureId> = match self {
            // A sketch depends on its support and on what its projected
            // and intersected elements follow (sketch-projection.md).
            FeatureKind::Sketch(s) => std::iter::once(s.support.feature())
                .chain(s.links.iter().flat_map(|l| l.source.features()))
                .chain(s.positioning.iter().flat_map(|p| p.features()))
                .collect(),
            FeatureKind::Pad(p) | FeatureKind::Pocket(p) => std::iter::once(p.sketch)
                .chain(p.targets())
                .chain(p.direction.iter().flat_map(|r| r.features()))
                .chain(p.ends.references().flat_map(|r| r.features()))
                .chain(p.profile.iter().flat_map(|s| s.features()))
                .collect(),
            FeatureKind::Shaft(r) | FeatureKind::Groove(r) => std::iter::once(r.sketch)
                .chain(r.axis_features())
                .chain(r.stop_features())
                .chain(r.profile.iter().flat_map(|s| s.features()))
                .collect(),
            kind if kind.is_reference_element() => kind
                .element_references()
                .iter()
                .flat_map(|r| r.features())
                .collect(),
            FeatureKind::Measure(m) => m.all_references().flat_map(|r| r.features()).collect(),
            FeatureKind::Hole(h) => std::iter::once(h.sketch)
                .chain(h.target())
                .chain(h.direction.iter().flat_map(|r| r.features()))
                .collect(),
            FeatureKind::Shell(s) => s.references().collect(),
            FeatureKind::Thickness(t) => t.references().collect(),
            FeatureKind::DraftAngle(x) => x.references().collect(),
            FeatureKind::Stiffener(x) => x.references().collect(),
            FeatureKind::ThreadTap(x) => x.references().collect(),
            FeatureKind::Rib(x) => x.references().collect(),
            FeatureKind::Slot(x) => x.references().collect(),
            FeatureKind::MultiSections(x) => x.references().collect(),
            FeatureKind::RemovedMultiSections(x) => x.references().collect(),
            FeatureKind::Extract(x) => x.references().collect(),
            FeatureKind::SurfaceExtrude(x) => x.references().collect(),
            FeatureKind::SurfaceRevolve(x) => x.references().collect(),
            FeatureKind::Circle(x) => x.references().collect(),
            FeatureKind::Polyline(x) => x.references().collect(),
            FeatureKind::Sphere(x) => x.references().collect(),
            FeatureKind::Helix(x) => x.references().collect(),
            FeatureKind::Spline(x) => x.references().collect(),
            FeatureKind::Parallel(x) => x.references().collect(),
            FeatureKind::Sweep(x) => x.references().collect(),
            FeatureKind::MultiSectionsSurface(x) => x.references().collect(),
            FeatureKind::Fill(x) => x.references().collect(),
            FeatureKind::Cylinder(x) => x.references().collect(),
            FeatureKind::Intersection(x) => x.references().collect(),
            FeatureKind::Projection(x) => x.references().collect(),
            FeatureKind::Boundary(x) => x.references().collect(),
            FeatureKind::Join(x) => x.references().collect(),
            FeatureKind::Healing(x) => x.references().collect(),
            FeatureKind::Invert(x) => x.element.features(),
            FeatureKind::Disassemble(x) => x.element.features(),
            FeatureKind::Moved(x) => x.references().collect(),
            FeatureKind::Split(x) => x.references().collect(),
            FeatureKind::ThickSurface(x) => x.references().collect(),
            FeatureKind::Layup(x) => x.references().collect(),
            FeatureKind::CloseSurface(x) => x.references().collect(),
            FeatureKind::SurfaceSplit(x) => x.references().collect(),
            FeatureKind::Trim(x) => x.references().collect(),
            FeatureKind::DatumSolid(_) | FeatureKind::DatumShape(_) | FeatureKind::Mesh(_) => {
                Vec::new()
            }
            FeatureKind::Piece(x) => vec![x.of],
            FeatureKind::MouldHalves(x) => x.references().collect(),
            // The features whose numbers its part parameter nodes read.
            FeatureKind::Artisan(a) => crate::artisan::reads(a),
            FeatureKind::SmWallOnEdge(x) => x.references().collect(),
            FeatureKind::SmWall(x) => x.references().collect(),
            FeatureKind::SmCutout(x) => x.references().collect(),
            FeatureKind::SmFlange(x) => x.references().collect(),
            FeatureKind::SmBendFromFlat(x) => x.references().collect(),
            FeatureKind::SmCorners(x) => x.references().collect(),
            FeatureKind::SmClose(x) => x.references().collect(),
            FeatureKind::SmRolled(x) => x.references().collect(),
            FeatureKind::SmTransition(x) => x.references().collect(),
            FeatureKind::SmFromSolid(x) => x.references().collect(),
            FeatureKind::SmStamp(x) => x.references().collect(),
            FeatureKind::SmMark(x) => x.references().collect(),
            FeatureKind::SmOutline(x) => x.references().collect(),
            FeatureKind::Rebuild(x) => x.references().collect(),
            FeatureKind::ControlPoints(x) => x.references().collect(),
            FeatureKind::MatchCurve(x) => x.references().collect(),
            FeatureKind::MatchSurface(x) => x.references().collect(),
            FeatureKind::Implicit(x) => x.dependencies(),
            FeatureKind::MeshConversion(x) => x.references().collect(),
            FeatureKind::SolidConversion(x) => x.references().collect(),
            FeatureKind::SurfaceOffset(x) => x.references().collect(),
            FeatureKind::Extrapolate(x) => x.references().collect(),
            FeatureKind::Blend(x) => x.references().collect(),
            FeatureKind::SurfaceFillet(x) => x.references().collect(),
            FeatureKind::SkinFillet(x) => x.references().collect(),
            FeatureKind::Develop(x) => x.references().collect(),
            FeatureKind::CurveSmooth(x) => x.references().collect(),
            FeatureKind::TableCurve(x) => x.references().collect(),
            FeatureKind::FormFinding(x) => x.references().collect(),
            FeatureKind::RemoveFace(x) => x.references().collect(),
            FeatureKind::ReplaceFace(x) => x.references().collect(),
            FeatureKind::MoveFace(x) => x.references().collect(),
            FeatureKind::RemoveLump(x) => x.references().collect(),
            FeatureKind::SolidCombine(x) => x.references().collect(),
            FeatureKind::CurveOffset3D(x) => x.references().collect(),
            FeatureKind::Combine(x) => x.references().collect(),
            FeatureKind::ReflectLine(x) => x.references().collect(),
            FeatureKind::Spine(x) => x.references().collect(),
            FeatureKind::IsoCurve(x) => x.references().collect(),
            FeatureKind::Spiral(x) => x.references().collect(),
            FeatureKind::PointRepetition(x) => x.references().collect(),
            FeatureKind::ConnectCurve(x) => x.references().collect(),
            FeatureKind::Law(x) => x.references().collect(),
            FeatureKind::SurfaceCheck(x) => x.references().collect(),
            kind @ (FeatureKind::Network(_)
            | FeatureKind::Corner(_)
            | FeatureKind::Deform(_)
            | FeatureKind::Near(_)
            | FeatureKind::Untrim(_)
            | FeatureKind::SurfacePattern(_)) => crate::shaping::inputs(kind),
            FeatureKind::Extremum(x) => x.references().collect(),
            FeatureKind::ExtremumPolar(x) => x.references().collect(),
            FeatureKind::SewSurface(x) => x.references().collect(),
            FeatureKind::TritangentFillet(x) => x.references().collect(),
            FeatureKind::FaceFillet(x) => x.references().collect(),
            FeatureKind::BladedWheel(x) => x.references().collect(),
            FeatureKind::Volute(x) => x.references().collect(),
            FeatureKind::MouldHoles(x) => x.references().collect(),
            FeatureKind::Lens(x) => x.references().collect(),
            FeatureKind::StandardPart(x) => x.references().collect(),
            FeatureKind::Frame(x) => x.references().collect(),
            FeatureKind::UnionTrim(x) => x.references().collect(),
            FeatureKind::CableBundle(x) => x.references().collect(),
            FeatureKind::PipeRun(x) => x.references().collect(),
            FeatureKind::Hose(x) => x.references().collect(),
            FeatureKind::CageSkin(x) => x.references().flat_map(|r| r.features()).collect(),
            // new-tool: depends_on
            kind if kind.boolean().is_some() => kind.boolean().map(|b| b.1).into_iter().collect(),
            // A chamfer's flipped edges and a variable fillet's points name
            // faces too.
            FeatureKind::Chamfer(c) => c.references().collect(),
            FeatureKind::EdgeFillet(f) => f
                .objects
                .iter()
                .flat_map(|o| o.features())
                .chain(
                    f.variable
                        .iter()
                        .flat_map(|v| v.points.iter())
                        .flat_map(|p| p.vertex.faces.iter().map(|x| x.feature)),
                )
                .chain(f.options.references())
                .collect(),
            kind if kind.is_dress_up() => kind
                .dress_up_objects()
                .iter()
                .flat_map(|o| o.features())
                .collect(),
            kind if kind.is_pattern() => kind
                .pattern_objects()
                .iter()
                .copied()
                .chain(kind.references().iter().flat_map(|r| r.features()))
                .chain(match kind {
                    FeatureKind::UserPattern(p) => p.positions.filter(|_| p.places.is_none()),
                    _ => None,
                })
                .chain(
                    kind.copy_rules()
                        .iter()
                        .flat_map(|r| r.sizes.iter().map(|g| g.feature)),
                )
                .collect(),
            kind => kind
                .references()
                .iter()
                .flat_map(|r| r.features())
                .collect(),
        };
        ids.sort();
        ids.dedup();
        ids
    }

    /// The edges and faces a dress-up feature is applied to (none for other
    /// kinds).
    pub fn dress_up_objects(&self) -> &[ChamferObject] {
        match self {
            FeatureKind::Chamfer(c) => &c.objects,
            FeatureKind::EdgeFillet(f) => &f.objects,
            _ => &[],
        }
    }
}
