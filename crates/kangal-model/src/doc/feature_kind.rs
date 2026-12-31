// SPDX-License-Identifier: AGPL-3.0-or-later
//! The kinds of features, and the tag and base name of each.

use super::{
    Affinity, AxisToAxis, BodyOperation, Chamfer, CircPattern, DraftAngle, EdgeFillet, Extrusion,
    FaceFillet, Hole, Mirror, MoveFace, MultiSections, Pad, RectPattern, RemoveFace, RemoveLump,
    RemovedMultiSections, ReplaceFace, Revolution, Rib, Rotation, Scaling, SheetMetalParameters,
    Shell, Slot, SmBendFromFlat, SmClose, SmCorners, SmCutout, SmFlange, SmFromSolid, SmMark,
    SmOutline, SmRolled, SmStamp, SmTransition, SmWall, SmWallOnEdge, SolidCombine,
    SolidConversion, Stiffener, Symmetry, Thickness, ThreadTap, Translation, TritangentFillet,
    UnionTrim, UserPattern,
};
use crate::sketch::Sketch;
use kangal_kernel::geom::Plane;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum FeatureKind {
    Plane(Plane),
    Body,
    Sketch(Sketch),
    Pad(Pad),
    /// Removes the extruded profile from the body (same data as a pad).
    Pocket(Extrusion),
    /// Adds the revolved profile to the body.
    Shaft(Revolution),
    /// Removes the revolved profile from the body (same data as a shaft).
    Groove(Revolution),
    /// Chamfers edges of the body (a dress-up feature, no sketch).
    Chamfer(Chamfer),
    /// Removes a hole from the body; owns its positioning sketch.
    Hole(Hole),
    /// Moves the body.
    Translation(Translation),
    /// Turns the body about an axis.
    Rotation(Rotation),
    /// Mirrors the body, or turns it about a point or a line.
    Symmetry(Symmetry),
    /// Rounds edges of the body (a dress-up feature, no sketch).
    EdgeFillet(EdgeFillet),
    /// Unites another body with this one.
    Add(BodyOperation),
    /// Removes another body from this one.
    Remove(BodyOperation),
    /// Keeps what this body and another have in common.
    Intersect(BodyOperation),
    /// Assembles another body into this one (as Add for now).
    Assemble(BodyOperation),
    /// Copies the body's solid, or features of it, along one or two
    /// directions.
    RectPattern(RectPattern),
    /// Copies the body's solid, or features of it, about an axis.
    CircPattern(CircPattern),
    /// Copies the body's solid, or features of it, at the points of a sketch.
    UserPattern(UserPattern),
    /// Adds the image of the body's solid, or of features of it, in a plane.
    Mirror(Mirror),
    /// A container of non-solid features beside the bodies (features.md §16):
    /// its members are the features after it up to the next body or set.
    GeometricalSet(crate::reference::GeometricalSet),
    /// A reference point (Point).
    RefPoint(crate::reference::PointDef),
    /// A reference line, finite (Line).
    RefLine(crate::reference::LineDef),
    /// A reference plane (Plane).
    RefPlane(crate::reference::PlaneDef),
    /// An axis system (Axis System, features.md §18).
    AxisSystem(crate::reference::AxisSystemDef),
    /// The part's Axis Systems node (open-bodies.md): made with the first axis
    /// system, before the bodies; the axis systems after it up to the first
    /// container show below it. It makes no geometry.
    AxisSystems,
    /// Scales the body.
    Scaling(Scaling),
    /// A kept measure (Keep measure, measure.md): its references and
    /// mode; the values are computed at every update.
    Measure(crate::measure::MeasureDef),
    /// Hollows the body into walls, removed faces open.
    Shell(Shell),
    /// Moves chosen faces of the body along their normal.
    Thickness(Thickness),
    /// Draft Angle.
    DraftAngle(DraftAngle),
    /// Stiffener.
    Stiffener(Stiffener),
    /// Thread/Tap.
    ThreadTap(ThreadTap),
    /// Rib.
    Rib(Rib),
    /// Slot.
    Slot(Slot),
    /// Multi-sections Solid.
    MultiSections(MultiSections),
    /// Removed Multi-sections Solid.
    RemovedMultiSections(RemovedMultiSections),
    /// Extract: faces, edges or vertices of a result copied into a sheet, wire
    /// or point body of its own (extract.rs). Lives in a geometrical set.
    Extract(crate::extract::Extract),
    /// Surface Extrude (surface_sweep.rs): a sketch's open or closed profile
    /// swept along a direction into a sheet. Lives in a geometrical set.
    SurfaceExtrude(crate::surface_sweep::SurfaceExtrude),
    /// Surface Revolve: a sketch's open or closed profile turned about an axis
    /// into a sheet (the data of a shaft, never thick). Lives in a geometrical
    /// set.
    SurfaceRevolve(crate::surface_sweep::SurfaceRevolve),
    /// Circle (wireframe.rs): a circle or arc by centre and radius, centre and
    /// point, or three points. A wire in a geometrical set, as are the next
    /// four.
    Circle(crate::wireframe::WireCircle),
    /// Polyline: through points, with corner radii.
    Polyline(crate::wireframe::Polyline),
    /// Sphere (gsd_primitive.rs): a sphere or a patch of one, a sheet in a
    /// geometrical set, as is Cylinder.
    Sphere(crate::gsd_primitive::GsdSphere),
    /// Cylinder: a tube about an axis through a point.
    Cylinder(crate::gsd_primitive::GsdCylinder),
    /// Helix (gsd_curve.rs): a coil about an axis, a wire in a geometrical set,
    /// as is Spline.
    Helix(crate::gsd_curve::GsdHelix),
    /// Spline: a 3D curve through points.
    Spline(crate::gsd_curve::GsdSpline),
    /// Parallel Curve: a curve offset on its support.
    Parallel(crate::gsd_curve::GsdParallel),
    /// Sweep (gsd_surface.rs): a profile swept along guide curves, a sheet in a
    /// geometrical set, as are the next two.
    Sweep(crate::gsd_surface::GsdSweep),
    /// Multi-sections Surface: the skin through sections.
    MultiSectionsSurface(crate::gsd_surface::GsdMultiSections),
    /// Fill: the surface inside a closed boundary.
    Fill(crate::gsd_surface::GsdFill),
    /// Intersection: of two surfaces or a curve and a surface.
    Intersection(crate::wireframe::Intersection),
    /// Projection: points or curves onto a surface.
    Projection(crate::wireframe::Projection),
    /// Boundary: free edges of a sheet.
    Boundary(crate::wireframe::Boundary),
    /// Join (operations.rs): surfaces sewn or curves joined into one sheet or
    /// wire. A geometry feature, as are the next three.
    Join(crate::operations::Join),
    /// Healing (operations.rs): surfaces moved onto each other across gaps up
    /// to the merging distance and sewn into one sheet.
    Healing(crate::operations::Healing),
    /// Invert Orientation: a surface turned over.
    Invert(crate::operations::Invert),
    /// Disassemble: one domain or cell of a surface or curve.
    Disassemble(crate::operations::Disassemble),
    /// Translate, Rotate, Symmetry or Scaling of a surface or curve.
    Moved(crate::operations::Moved),
    /// Split of Part Design (cutting.rs): the body's solid cut by a plane, a
    /// planar face or a surface, one side kept.
    Split(crate::cutting::Split),
    /// Thick Surface: a surface thickened into a solid added to the body.
    ThickSurface(crate::cutting::ThickSurface),
    /// Plies laid on a surface (docs/design/composites.md).
    Layup(Box<crate::layup::Layup>),
    /// Close Surface: the solid a surface bounds, added to the body.
    CloseSurface(crate::cutting::CloseSurface),
    /// Split of Surface Design: a surface or curve cut by a cutting
    /// element. A geometry feature, as is Trim.
    SurfaceSplit(crate::cutting::SurfaceSplit),
    /// Trim: two surfaces cut by each other and joined.
    Trim(crate::cutting::Trim),
    /// An imported STEP solid ( import/stored.rs): a dead solid, no history,
    /// added to the body (a datum solid, `Solid.n`).
    DatumSolid(crate::import::DatumSolid),
    /// One of the results of a feature that makes several bodies (pieces.rs): what
    /// the body of that result begins with.
    Piece(crate::pieces::Piece),
    /// Mould Halves (mould_halves/): the cavity of a mould around a body; the
    /// core is a Piece of it.
    MouldHalves(crate::mould_halves::MouldHalves),
    /// An imported sheet, curves or points (import/stored.rs). A geometry
    /// feature: it lives in a geometrical set.
    DatumShape(crate::import::DatumShape),
    /// An imported STL mesh (import/mesh.rs): shown, measured and clashed,
    /// never modelled on. A geometry feature: it lives in a geometrical set.
    Mesh(crate::import::MeshBody),
    /// A node graph (artisan.rs): its published numbers are the feature's
    /// parameters, its published points a point body. A geometry feature: it
    /// lives in a geometrical set.
    Artisan(crate::artisan::Artisan),
    /// Wall On Edge: a wall on an edge of a wall, with a bend.
    SmWallOnEdge(SmWallOnEdge),
    /// Wall: a sheet metal plate from a sketch profile.
    SmWall(SmWall),
    SmCutout(SmCutout),
    SmFlange(SmFlange),
    SmBendFromFlat(SmBendFromFlat),
    /// Sheet Corners: free corners of the sheet rounded or cut.
    SmCorners(SmCorners),
    /// Close Corner: walls beside each other meet at their corner.
    SmClose(SmClose),
    SmRolled(SmRolled),
    SmTransition(SmTransition),
    SmFromSolid(SmFromSolid),
    SmStamp(SmStamp),
    SmMark(SmMark),
    /// Wall Outline: a wall of the sheet takes the outline of a sketch.
    SmOutline(SmOutline),
    /// Sheet Metal Parameters: one per part, a part-level item above the
    /// bodies.
    SheetMetalParameters(SheetMetalParameters),
    /// Rebuild (freeform.rs): a curve, surface or face refit to a count and
    /// degree per direction. A geometry feature, as are the next three: it
    /// lives in a geometrical set.
    Rebuild(crate::freeform::Rebuild),
    /// Control Points: index-keyed edits of a control net.
    ControlPoints(crate::freeform::ControlPoints),
    /// Match Curve: a curve end made to meet a curve.
    MatchCurve(crate::freeform::MatchCurve),
    /// Match Surface: a surface boundary made to meet another.
    MatchSurface(crate::freeform::MatchSurface),
    /// A Generative Texture implicit body (implicit.rs): an expression over
    /// part bodies, shown by its mesh. A geometry feature: it lives in a
    /// geometrical set, as does the next.
    Implicit(crate::implicit::ImplicitBody),
    /// Convert to Mesh: an implicit body meshed for export to a tolerance.
    MeshConversion(crate::implicit::MeshConversion),
    /// Convert to Solid.
    SolidConversion(SolidConversion),
    /// Offset (surface_ops.rs): a surface moved along its normal; a sheet in a
    /// geometrical set, as are the next two.
    SurfaceOffset(crate::surface_ops::GsdOffset),
    /// Extrapolate: a surface or curve grown past its boundary.
    Extrapolate(crate::surface_ops::GsdExtrapolate),
    /// Blend: the surface between two curves.
    Blend(crate::surface_ops::GsdBlend),
    /// Fillet between two surfaces (surface_fillet.rs): a sheet in a
    /// geometrical set.
    SurfaceFillet(crate::surface_fillet::GsdFillet),
    /// Edges of a surface rounded (skin_fillet.rs): a sheet in a geometrical
    /// set.
    SkinFillet(crate::skin_fillet::SkinFillet),
    /// Develop (develop.rs): curves wrapped onto a surface or unrolled from it;
    /// a wire in a geometrical set.
    Develop(crate::develop::GsdDevelop),
    /// Curve Smooth (curve_smooth.rs): a wire in a geometrical set.
    CurveSmooth(crate::curve_smooth::GsdSmooth),
    /// Curve from a Table (table_curve/): a wire in a geometrical set.
    TableCurve(Box<crate::table_curve::TableCurve>),
    /// Form Finding (form_finding/): the surface that forces give between
    /// curves; a sheet in a geometrical set.
    FormFinding(crate::form_finding::FormFinding),
    /// Remove Face.
    RemoveFace(RemoveFace),
    /// Replace Face.
    ReplaceFace(ReplaceFace),
    /// Move Face.
    MoveFace(MoveFace),
    /// Remove Lump.
    RemoveLump(RemoveLump),
    /// Solid Combine.
    SolidCombine(SolidCombine),
    /// 3D Curve Offset (gsd_wire.rs): a curve moved square to a direction; a
    /// wire in a geometrical set, as are the next four.
    CurveOffset3D(crate::gsd_wire::CurveOffset3D),
    /// Combine.
    Combine(crate::gsd_wire::Combine),
    /// Reflect Line.
    ReflectLine(crate::gsd_wire::ReflectLine),
    /// Spine.
    Spine(crate::gsd_wire::Spine),
    /// Isoparametric Curve.
    IsoCurve(crate::gsd_wire::IsoCurve),
    /// Spiral.
    Spiral(crate::gsd_wire::Spiral),
    /// Knowledge Law.
    Law(crate::law::Law),
    /// A kept Draft Analysis, Curvature Analysis or Connect Checker; no
    /// geometry.
    SurfaceCheck(crate::surface_check::SurfaceCheck),
    /// Points Repetition.
    PointRepetition(crate::law::PointRepetition),
    /// Connect Curve.
    ConnectCurve(crate::law::ConnectCurve),
    /// The surface through two crossing families of curves.
    Network(crate::shaping::Network),
    /// Corner: an arc between two curves of a plane.
    Corner(crate::shaping::Corner),
    /// An element bent, twisted, tapered, stretched, sheared or pulled.
    Deform(crate::shaping::Deform),
    /// Near: the piece of a result nearest an element.
    Near(crate::shaping::Near),
    /// Untrim: a face without its borders.
    Untrim(crate::shaping::Untrim),
    /// A surface or curve repeated in rows or round an axis.
    SurfacePattern(crate::shaping::SurfacePattern),
    /// Extremum: a point in a geometrical set, as is the next.
    Extremum(crate::gsd_wire::Extremum),
    /// Extremum Polar.
    ExtremumPolar(crate::gsd_wire::ExtremumPolar),
    /// Sew Surface (sew_surface.rs): a surface sewn into the body.
    SewSurface(crate::sew_surface::SewSurface),
    /// Axis To Axis: moves the body from one axis system to another.
    AxisToAxis(AxisToAxis),
    /// Affinity: stretches the body along the axes of an axis system.
    Affinity(Affinity),
    /// Tritangent Fillet.
    TritangentFillet(TritangentFillet),
    /// Face-Face Fillet.
    FaceFillet(FaceFillet),
    /// Bladed Wheel: a hub with a crown of blades. Boxed: many values.
    BladedWheel(Box<crate::bladed_wheel::BladedWheel>),
    /// Volute: the room or the housing around a radial wheel.
    Volute(Box<crate::volute::Volute>),
    /// Mould Holes: drilled lines for water, holes for ejector pins, the pins.
    MouldHoles(Box<crate::mould_holes::MouldHoles>),
    /// Lens Row: one piece of glass of a row of lenses.
    Lens(Box<crate::lens::Lens>),
    /// Standard Part: a screw, a bearing, a length of beam from the library.
    StandardPart(Box<crate::standard_part::StandardPart>),
    /// Frame: bars of one profile along lines, each in a body of its own.
    Frame(Box<crate::frame::Frame>),
    /// Union Trim: a body united with this one, pieces of both left out.
    UnionTrim(UnionTrim),
    /// Cable Bundle: runs of wires between points.
    CableBundle(Box<crate::cable_bundle::CableBundle>),
    /// Pipe Run: pipes, elbows and flanges of a class through corner points.
    PipeRun(Box<crate::pipe_run::PipeRun>),
    /// Hose: a tube of a fixed length between two couplings.
    Hose(Box<crate::hose::Hose>),
    /// Cage Skin (cage_skin.rs): a surface shaped by a coarse cage, a sheet in
    /// a geometrical set.
    CageSkin(Box<crate::cage_skin::CageSkin>),
    // new-tool: kind
}

impl FeatureKind {
    pub fn bladed_wheel(&self) -> Option<&crate::bladed_wheel::BladedWheel> {
        match self {
            FeatureKind::BladedWheel(w) => Some(w),
            _ => None,
        }
    }

    /// The kind's name in the file format (the external tag, `Pad`): the key
    /// of its hooks in the registry (`registry::FeatureHooks`).
    pub fn tag(&self) -> &'static str {
        match self {
            FeatureKind::Plane(_) => "Plane",
            FeatureKind::Body => "Body",
            FeatureKind::Sketch(_) => "Sketch",
            FeatureKind::Pad(_) => "Pad",
            FeatureKind::Pocket(_) => "Pocket",
            FeatureKind::Shaft(_) => "Shaft",
            FeatureKind::Groove(_) => "Groove",
            FeatureKind::Chamfer(_) => "Chamfer",
            FeatureKind::Hole(_) => "Hole",
            FeatureKind::Translation(_) => "Translation",
            FeatureKind::Rotation(_) => "Rotation",
            FeatureKind::Symmetry(_) => "Symmetry",
            FeatureKind::EdgeFillet(_) => "EdgeFillet",
            FeatureKind::Add(_) => "Add",
            FeatureKind::Remove(_) => "Remove",
            FeatureKind::Intersect(_) => "Intersect",
            FeatureKind::Assemble(_) => "Assemble",
            FeatureKind::RectPattern(_) => "RectPattern",
            FeatureKind::CircPattern(_) => "CircPattern",
            FeatureKind::Mirror(_) => "Mirror",
            FeatureKind::GeometricalSet(_) => "GeometricalSet",
            FeatureKind::RefPoint(_) => "RefPoint",
            FeatureKind::RefLine(_) => "RefLine",
            FeatureKind::RefPlane(_) => "RefPlane",
            FeatureKind::AxisSystem(_) => "AxisSystem",
            FeatureKind::AxisSystems => "AxisSystems",
            FeatureKind::Scaling(_) => "Scaling",
            FeatureKind::UserPattern(_) => "UserPattern",
            FeatureKind::Measure(_) => "Measure",
            FeatureKind::Shell(_) => "Shell",
            FeatureKind::Thickness(_) => "Thickness",
            FeatureKind::DraftAngle(_) => "DraftAngle",
            FeatureKind::Stiffener(_) => "Stiffener",
            FeatureKind::ThreadTap(_) => "ThreadTap",
            FeatureKind::Rib(_) => "Rib",
            FeatureKind::Slot(_) => "Slot",
            FeatureKind::MultiSections(_) => "MultiSections",
            FeatureKind::RemovedMultiSections(_) => "RemovedMultiSections",
            FeatureKind::Extract(_) => "Extract",
            FeatureKind::SurfaceExtrude(_) => "SurfaceExtrude",
            FeatureKind::SurfaceRevolve(_) => "SurfaceRevolve",
            FeatureKind::Circle(_) => "Circle",
            FeatureKind::Polyline(_) => "Polyline",
            FeatureKind::Sphere(_) => "Sphere",
            FeatureKind::Helix(_) => "Helix",
            FeatureKind::Spline(_) => "Spline",
            FeatureKind::Parallel(_) => "Parallel",
            FeatureKind::Sweep(_) => "Sweep",
            FeatureKind::MultiSectionsSurface(_) => "MultiSectionsSurface",
            FeatureKind::Fill(_) => "Fill",
            FeatureKind::Cylinder(_) => "Cylinder",
            FeatureKind::Intersection(_) => "Intersection",
            FeatureKind::Projection(_) => "Projection",
            FeatureKind::Boundary(_) => "Boundary",
            FeatureKind::Join(_) => "Join",
            FeatureKind::Healing(_) => "Healing",
            FeatureKind::Invert(_) => "Invert",
            FeatureKind::Disassemble(_) => "Disassemble",
            FeatureKind::Moved(_) => "Moved",
            FeatureKind::Split(_) => "Split",
            FeatureKind::ThickSurface(_) => "ThickSurface",
            FeatureKind::Layup(_) => "Layup",
            FeatureKind::CloseSurface(_) => "CloseSurface",
            FeatureKind::SurfaceSplit(_) => "SurfaceSplit",
            FeatureKind::Trim(_) => "Trim",
            FeatureKind::DatumSolid(_) => "DatumSolid",
            FeatureKind::Piece(_) => "Piece",
            FeatureKind::MouldHalves(_) => "MouldHalves",
            FeatureKind::DatumShape(_) => "DatumShape",
            FeatureKind::Mesh(_) => "Mesh",
            FeatureKind::Artisan(_) => "Artisan",
            FeatureKind::SmWallOnEdge(_) => "SmWallOnEdge",
            FeatureKind::SmWall(_) => "SmWall",
            FeatureKind::SmCutout(_) => "SmCutout",
            FeatureKind::SmFlange(_) => "SmFlange",
            FeatureKind::SmBendFromFlat(_) => "SmBendFromFlat",
            FeatureKind::SmCorners(_) => "SmCorners",
            FeatureKind::SmClose(_) => "SmClose",
            FeatureKind::SmRolled(_) => "SmRolled",
            FeatureKind::SmTransition(_) => "SmTransition",
            FeatureKind::SmFromSolid(_) => "SmFromSolid",
            FeatureKind::SmStamp(_) => "SmStamp",
            FeatureKind::SmMark(_) => "SmMark",
            FeatureKind::SmOutline(_) => "SmOutline",
            FeatureKind::SheetMetalParameters(_) => "SheetMetalParameters",
            FeatureKind::Rebuild(_) => "Rebuild",
            FeatureKind::ControlPoints(_) => "ControlPoints",
            FeatureKind::MatchCurve(_) => "MatchCurve",
            FeatureKind::MatchSurface(_) => "MatchSurface",
            FeatureKind::Implicit(_) => "Implicit",
            FeatureKind::MeshConversion(_) => "MeshConversion",
            FeatureKind::SolidConversion(_) => "SolidConversion",
            FeatureKind::SurfaceOffset(_) => "SurfaceOffset",
            FeatureKind::Extrapolate(_) => "Extrapolate",
            FeatureKind::Blend(_) => "Blend",
            FeatureKind::SurfaceFillet(_) => "SurfaceFillet",
            FeatureKind::SkinFillet(_) => "SkinFillet",
            FeatureKind::Develop(_) => "Develop",
            FeatureKind::CurveSmooth(_) => "CurveSmooth",
            FeatureKind::TableCurve(_) => "TableCurve",
            FeatureKind::FormFinding(_) => "FormFinding",
            FeatureKind::RemoveFace(_) => "RemoveFace",
            FeatureKind::ReplaceFace(_) => "ReplaceFace",
            FeatureKind::MoveFace(_) => "MoveFace",
            FeatureKind::RemoveLump(_) => "RemoveLump",
            FeatureKind::SolidCombine(_) => "SolidCombine",
            FeatureKind::CurveOffset3D(_) => "CurveOffset3D",
            FeatureKind::Combine(_) => "Combine",
            FeatureKind::ReflectLine(_) => "ReflectLine",
            FeatureKind::Spine(_) => "Spine",
            FeatureKind::IsoCurve(_) => "IsoCurve",
            FeatureKind::Spiral(_) => "Spiral",
            FeatureKind::Law(_) => "Law",
            FeatureKind::SurfaceCheck(_) => "SurfaceCheck",
            FeatureKind::PointRepetition(_) => "PointRepetition",
            FeatureKind::ConnectCurve(_) => "ConnectCurve",
            FeatureKind::Network(_) => "Network",
            FeatureKind::Corner(_) => "Corner",
            FeatureKind::Deform(_) => "Deform",
            FeatureKind::Near(_) => "Near",
            FeatureKind::Untrim(_) => "Untrim",
            FeatureKind::SurfacePattern(_) => "SurfacePattern",
            FeatureKind::Extremum(_) => "Extremum",
            FeatureKind::ExtremumPolar(_) => "ExtremumPolar",
            FeatureKind::SewSurface(_) => "SewSurface",
            FeatureKind::AxisToAxis(_) => "AxisToAxis",
            FeatureKind::Affinity(_) => "Affinity",
            FeatureKind::TritangentFillet(_) => "TritangentFillet",
            FeatureKind::FaceFillet(_) => "FaceFillet",
            FeatureKind::BladedWheel(_) => "BladedWheel",
            FeatureKind::Volute(_) => "Volute",
            FeatureKind::MouldHoles(_) => "MouldHoles",
            FeatureKind::Lens(_) => "Lens",
            FeatureKind::StandardPart(_) => "StandardPart",
            FeatureKind::Frame(_) => "Frame",
            FeatureKind::UnionTrim(_) => "UnionTrim",
            FeatureKind::CableBundle(_) => "CableBundle",
            FeatureKind::PipeRun(_) => "PipeRun",
            FeatureKind::Hose(_) => "Hose",
            FeatureKind::CageSkin(_) => "CageSkin",
            // new-tool: tag
        }
    }
}
