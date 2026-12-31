// SPDX-License-Identifier: AGPL-3.0-or-later
//! What can be selected, what a selection box takes, and the user's selection
//! filter.

use crate::build::Build;
use crate::doc::{Document, FeatureKind};
use crate::naming::SubName;
use kangal_kernel::brep::BodyKind;
pub use kangal_sketch::picking::SelItem;

/// What kind of object a command accepts as a selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelFilter {
    /// A plane feature or a planar face.
    Plane,
    /// What the Sketch command takes: `Plane`, or a sketch to open again.
    SketchSupport,
    /// What a hole starts on (a plane or a face, planar or curved), is
    /// concentric to (a circular edge or arc of the solid) or is placed by (a
    /// straight edge, a line or a point), or a sketch whose points or circles
    /// are the places: the boxes of Hole.
    PlaneOrCircle,
    Sketch,
    /// A curve or point of the sketch being edited.
    SketchGeometry,
    /// A line of a sketch shown in Part Design (the Axis of Shaft / Groove):
    /// `SelItem::Element` of a sketch that is not being edited; also a
    /// reference line, an axis of an axis system, and a straight
    /// edge or a cylindrical or conical face of a body.
    SketchLine,
    /// A body: a feature with a solid, or one of its faces, edges or vertices
    /// standing for it (Export).
    Body,
    /// A face, edge or vertex of a body, or a plane (a Hole's limit).
    Geometry,
    /// Anything `Geometry` takes, and the elements of the sketches shown in
    /// Part Design (`SelItem::Element` of a sketch that is not being
    /// edited): Measure Between.
    MeasureGeometry,
    /// Anything `MeasureGeometry` takes, and whole bodies (Measure Item).
    Measurable,
    /// An edge or a face of a solid body (the objects of a dress-up
    /// feature: Chamfer); not of a sheet or a wire.
    EdgeOrFace,
    /// A face of a body (the boxes of Shell).
    Face,
    /// A face of a body, or a whole body in the tree standing for all of its
    /// faces (the faces of a texture). Not an edge or a vertex.
    FaceOrBody,
    /// An edge of a solid body (the edges of Wall On Edge); not of a
    /// sheet or a wire.
    Edge,
    /// What gives a direction (Translation): a plane, a planar face, a
    /// straight edge, the axis of a cylindrical or conical face, or a line
    /// of a sketch shown in Part Design.
    Direction,
    /// What gives an axis (Rotation): a straight edge, the axis of a
    /// cylindrical or conical face, or a sketch line.
    Axis,
    /// What a body can be symmetric about (Symmetry): a plane or planar
    /// face, a vertex or sketch point, a straight edge or sketch line.
    SymmetryElement,
    /// An element of a rotation by two elements: a point, a vertex or sketch
    /// point, a straight edge or line, a plane or planar face.
    RotationElement,
    /// What a body is scaled about (Scaling): a point (a vertex, a sketch
    /// or reference point, an axis system's origin) or a plane (a planar
    /// face, an origin, reference or axis system plane).
    ScalingReference,
    /// An axis system (Axis To Axis): an axis system in the tree, or its
    /// origin, an axis or a plane standing for it; an arrow or the origin point
    /// of the part origin stands for the part's axes.
    AxisSystem,
    /// A body (the boxes of Add, Remove, Intersect, Assemble): a body node
    /// in the tree, a feature of a body standing for it, or a face, edge or
    /// vertex of a displayed solid standing for its body.
    BodyNode,
    /// The object of a pattern or mirror: a solid feature in the tree (or
    /// one of its faces standing for it), or a body for its current solid.
    PatternObject,
    /// A node of the specification tree in a body (the boxes of the tree
    /// operations, features.md §15): a body, a sketch or a solid feature,
    /// or a face, edge or vertex standing for the feature that made it.
    TreeNode,
    /// A point for a reference element (features.md §16): a reference
    /// point, a vertex, a sketch point.
    RefPoint,
    /// A curve a point is placed on: a reference line, a straight or
    /// circular edge, a sketch line, circle or arc.
    RefCurve,
    /// What has a centre: a circular edge, a cylindrical or spherical
    /// face, a sketch circle or arc.
    RefCenter,
    /// What a bi-tangent line touches: a circular edge, a sketch circle or
    /// arc, or a point.
    RefTouched,
    /// A straight line: a reference line, a straight edge, a sketch line,
    /// the axis of a cylindrical or conical face.
    RefLine,
    /// What the axis of a round part goes through (Standard Part): what
    /// `RefPoint` or `RefLine` takes.
    RefAxis,
    /// A surface that limits or guides a feature (Up to surface): a
    /// planar, cylindrical, conical, spherical or toroidal face of a solid,
    /// a reference plane or an origin plane.
    RefSurface,
    /// A surface with a tangent plane (Line, Normal to surface; Plane,
    /// Tangent to surface; Point, On surface): any face of a solid or a
    /// sheet, a reference plane or an origin plane.
    AnySurface,
    /// What Project 3D Elements takes in the Sketcher
    /// (sketch-projection.md): a face, edge or vertex of a solid, a
    /// reference point or line, another sketch or one of its elements.
    Project3d,
    /// What Intersect 3D Elements takes in the Sketcher: a face or edge of a
    /// solid, a reference line or plane, an origin plane, another sketch or
    /// one of its elements.
    Intersect3d,
    /// A curve or point of the sketch being edited, or an edge of a solid
    /// (Offset, which projects the edge and offsets the projection).
    SketchGeometryOrEdge,
    /// The center curve of a Rib or Slot: a sketch (in the tree), a curve
    /// of a sketch shown in Part Design (its chain), or an edge of a body
    /// (its tangent chain).
    CenterCurve,
    /// The course of a pattern: what gives a direction, or a curve.
    Course,
    /// A section of a Multi-sections Solid: a sketch or a closed planar curve
    /// feature (in the tree), or a planar face of a body.
    Section,
    /// A component of the product (docs/design/assembly.md): its row in
    /// the tree, or what the view shows of it (a face standing for it).
    Component,
    /// An element of a component an assembly constraint can take: a planar,
    /// cylindrical, conical or spherical face, a straight or circular edge,
    /// a vertex (asm_constraint.rs).
    AsmElement,
    /// An edge of a component of any curve: a joint stands on it.
    AsmEdge,
    /// An assembly constraint: its row under the product's Constraints node.
    AsmConstraint,
    /// A view of a drawing: its row in the tree (docs/design/drafting.md).
    DrawingView,
    /// A sheet of a drawing: its row in the tree.
    DrawingSheet,
    /// A dimension of a drawing view: clicked on the sheet.
    DrawingDimension,
    /// An annotation of a drawing view or sheet (a text, balloon,
    /// roughness symbol, area fill, 2D geometry) or a tolerance frame or
    /// datum: clicked on the sheet.
    DrawingNote,
    /// The plane or planar face of a Front View: picked in a 3D window and
    /// handed over by the workspace (`drawing::reference_item`).
    DrawingReference,
    /// An input of a wireframe tool (Circle, Polyline, Intersection,
    /// Projection, Boundary, Extract): a whole feature with geometry (a
    /// plane, a reference element, a sketch, a body, a surface, curve or
    /// points), a face, edge or vertex, an element of a sketch shown in
    /// Part Design, a point or plane of an axis system. Each box checks on
    /// the pick what it needs (a point, a plane, ...).
    Wireframe,
    /// What `Wireframe` takes, where the view picks the curve of a sketch
    /// under the cursor instead of the sketch.
    WireframeElement,
    /// What gives points (the Positions of User Pattern): a sketch, a
    /// reference point, an Artisan graph with a point output, or one of
    /// their points in the view standing for it
    /// (`pattern::gives_positions`).
    Positions,
    /// The profile of a pad, pocket, shaft or groove (part-options.md §2):
    /// a sketch, a planar face, or a planar curve or face of a surface
    /// workbench (an edge of a curve stands for the whole of it).
    Profile,
    /// An outline of a sketch shown in Part Design, by one of its curves.
    ProfileOutline,
    /// Any feature of the part, component of the product, face, edge or
    /// vertex: what a selection set keeps (organisation.rs).
    Selectable,
}

impl SelFilter {
    /// Does a command with this filter pick the solids and reference
    /// elements while a sketch is edited (Project / Intersect 3D Elements)?
    /// Front ends then pick in the model as in Part Design.
    pub fn picks_model(self) -> bool {
        matches!(
            self,
            SelFilter::Project3d | SelFilter::Intersect3d | SelFilter::SketchGeometryOrEdge
        )
    }

    /// Does a command with this filter pick the curves and points of the
    /// sketch being edited? Front ends try them first, before the model.
    pub fn picks_sketch(self) -> bool {
        matches!(
            self,
            SelFilter::SketchGeometry | SelFilter::SketchGeometryOrEdge
        )
    }

    /// Does the filter take elements of sketches shown in Part Design
    /// (`SelItem::Element` of a sketch that is not being edited)? Front ends
    /// then pick the element under the cursor instead of its sketch.
    pub fn takes_sketch_elements(self) -> bool {
        matches!(
            self,
            SelFilter::SketchLine
                | SelFilter::WireframeElement
                | SelFilter::MeasureGeometry
                | SelFilter::Measurable
                | SelFilter::Direction
                | SelFilter::Axis
                | SelFilter::SymmetryElement
                | SelFilter::RotationElement
                | SelFilter::ScalingReference
                | SelFilter::RefPoint
                | SelFilter::RefCurve
                | SelFilter::RefCenter
                | SelFilter::RefLine
                | SelFilter::RefAxis
                | SelFilter::RefTouched
                | SelFilter::CenterCurve
                | SelFilter::Course
                | SelFilter::ProfileOutline
                | SelFilter::Project3d
                | SelFilter::Intersect3d
        )
    }

    /// Is it a filter of a reference element's box (features.md §16)?
    pub fn is_element_box(self) -> bool {
        matches!(
            self,
            SelFilter::RefPoint
                | SelFilter::RefCurve
                | SelFilter::RefCenter
                | SelFilter::RefLine
                | SelFilter::RefAxis
                | SelFilter::RefSurface
                | SelFilter::AnySurface
                | SelFilter::RefTouched
        )
    }

    /// Is it a filter of a transformation's reference box?
    pub fn is_reference(self) -> bool {
        matches!(
            self,
            SelFilter::Direction
                | SelFilter::Axis
                | SelFilter::SymmetryElement
                | SelFilter::RotationElement
                | SelFilter::ScalingReference
        )
    }
}

/// The User Selection Filter: which kinds of geometry a click in the 3D view
/// may pick. It never limits the specification tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SelectionFilter {
    /// Vertices.
    pub point: bool,
    /// Edges and sketches.
    pub curve: bool,
    /// Faces and planes.
    pub surface: bool,
    /// Whole solids.
    pub volume: bool,
    /// Whole features (Feature Element Filter): a solid, a sketch, a plane,
    /// an open body's feature.
    pub feature: bool,
    /// Geometrical elements (Geometrical Element Filter): faces, edges and
    /// vertices of solids and of open bodies.
    pub geometry: bool,
}

impl Default for SelectionFilter {
    fn default() -> Self {
        SelectionFilter {
            point: true,
            curve: true,
            surface: true,
            volume: true,
            feature: true,
            geometry: true,
        }
    }
}

impl SelectionFilter {
    /// The filter switched by a `filter_*` command.
    pub fn flag_mut(&mut self, command: &str) -> Option<&mut bool> {
        match command {
            "filter_point" => Some(&mut self.point),
            "filter_curve" => Some(&mut self.curve),
            "filter_surface" => Some(&mut self.surface),
            "filter_volume" => Some(&mut self.volume),
            "filter_feature" => Some(&mut self.feature),
            "filter_geometry" => Some(&mut self.geometry),
            _ => None,
        }
    }

    pub fn flag(&self, command: &str) -> Option<bool> {
        let mut copy = *self;
        copy.flag_mut(command).map(|f| *f)
    }

    /// Does the filter let `item` be picked in the 3D view? A feature whose
    /// result is an open body (an Extract's sheet, wire or points) counts as
    /// the kind of its result, so the Surface, Curve and Point filters
    /// apply to it as to reference planes, lines and points.
    pub fn allows(&self, doc: &Document, build: &Build, item: &SelItem) -> bool {
        match item {
            SelItem::Feature(id) => {
                self.feature
                    && match doc.feature(*id).map(|f| &f.kind) {
                        Some(FeatureKind::Plane(_) | FeatureKind::RefPlane(_)) => self.surface,
                        Some(FeatureKind::RefPoint(_)) => self.point,
                        Some(FeatureKind::Sketch(_) | FeatureKind::RefLine(_)) => self.curve,
                        Some(FeatureKind::Body) => self.volume,
                        Some(kind) if kind.is_solid_feature() => self.volume,
                        _ => match build
                            .shape(*id)
                            .filter(|shape| shape.feature == *id)
                            .and_then(|shape| shape.solid.kind())
                        {
                            Some(BodyKind::Solid) => self.volume,
                            Some(BodyKind::Sheet) => self.surface,
                            Some(BodyKind::Wire) => self.curve,
                            Some(BodyKind::Point) => self.point,
                            None => true,
                        },
                    }
            }
            SelItem::Sub { name, .. } => {
                self.geometry
                    && match name {
                        SubName::Vertex(_) => self.point,
                        SubName::Edge(_) => self.curve,
                        SubName::Face(_) => self.surface,
                    }
            }
            SelItem::Point { .. } => self.geometry && self.point,
            SelItem::Frame(f) => match f.part {
                crate::reference::FramePart::Origin => self.point,
                p if p.is_axis() => self.curve,
                _ => self.surface,
            },
            SelItem::Element { .. } | SelItem::Constraint { .. } => true,
        }
    }
}

/// What a selection trap (a rectangle dragged in the 3D view) selects.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TrapMode {
    /// Objects lying entirely inside the rectangle.
    #[default]
    Inside,
    /// Objects inside or crossing the rectangle.
    Intersecting,
    /// Objects lying entirely outside the rectangle.
    Outside,
    /// Objects outside or crossing the rectangle.
    OutsideIntersecting,
}

impl TrapMode {
    /// Is the trap command `id` the current choice? `None` if it is not one.
    pub fn checked(&self, id: &str) -> Option<bool> {
        match id {
            "trap_rectangle" => Some(*self == TrapMode::Inside),
            "trap_intersecting" => Some(*self == TrapMode::Intersecting),
            "trap_outside" => Some(*self == TrapMode::Outside),
            "trap_outside_intersecting" => Some(*self == TrapMode::OutsideIntersecting),
            _ => None,
        }
    }

    /// Carries out the trap command `id`; returns false if it is not one.
    pub fn apply(&mut self, id: &str) -> bool {
        match id {
            "trap_rectangle" => *self = TrapMode::Inside,
            "trap_intersecting" => *self = TrapMode::Intersecting,
            "trap_outside" => *self = TrapMode::Outside,
            "trap_outside_intersecting" => *self = TrapMode::OutsideIntersecting,
            _ => return false,
        }
        true
    }
}
