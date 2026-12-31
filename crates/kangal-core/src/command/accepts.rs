// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which items a selection box takes in the document at hand.

use super::{Cx, SelFilter, SelItem};
use crate::doc::{FeatureId, FeatureKind};
use crate::naming::SubName;
use crate::sketch::SketchEntity;
use kangal_kernel::brep::BodyKind;

impl Cx {
    pub fn accepts(&self, filter: SelFilter, item: &SelItem) -> bool {
        if filter.is_element_box() {
            return crate::reference::accepts(self, filter, item);
        }
        if filter == SelFilter::Selectable {
            return match item {
                SelItem::Feature(id) => {
                    self.doc.feature(*id).is_some()
                        || self
                            .doc
                            .product()
                            .is_some_and(|p| crate::product::component_at(p, *id).is_some())
                }
                SelItem::Sub { .. } => true,
                _ => false,
            };
        }
        if matches!(filter, SelFilter::Wireframe | SelFilter::WireframeElement) {
            return crate::wireframe::accepts(self, item);
        }
        if filter == SelFilter::AxisSystem {
            return match item {
                SelItem::Feature(id) => matches!(
                    self.doc.feature(*id).map(|f| &f.kind),
                    Some(crate::doc::FeatureKind::AxisSystem(_))
                ),
                SelItem::Frame(_) => true,
                _ => false,
            };
        }
        if filter == SelFilter::Positions {
            return match item {
                SelItem::Feature(id) => {
                    self.active_sketch != Some(*id)
                        && crate::pattern::gives_positions(&self.doc, *id)
                }
                _ => false,
            };
        }
        if filter == SelFilter::SketchGeometryOrEdge {
            return match item {
                SelItem::Element { sketch, .. } | SelItem::Point { sketch, .. } => {
                    self.active_sketch == Some(*sketch)
                }
                SelItem::Sub {
                    name: SubName::Edge(_),
                    ..
                } => self.active_sketch.is_some(),
                _ => false,
            };
        }
        if filter.picks_model() {
            return crate::projection::accepts(self, filter, item);
        }
        if filter.is_reference() {
            return crate::transformation::item_geometry(self, item)
                .is_some_and(|g| g.suits(filter));
        }
        if filter == SelFilter::PlaneOrCircle {
            let edge = matches!(
                item,
                SelItem::Sub {
                    name: SubName::Edge(_),
                    ..
                }
            );
            let face = matches!(
                item,
                SelItem::Sub {
                    name: SubName::Face(_),
                    ..
                }
            );
            // A straight edge, a line or a point places the hole by
            // constraints.
            let placing = matches!(
                crate::transformation::item_geometry(self, item),
                Some(
                    crate::transformation::Geometry::Line { .. }
                        | crate::transformation::Geometry::Point(_)
                )
            );
            // A finished sketch of points or circles places holes at each.
            let places = match item {
                SelItem::Feature(id) if self.active_sketch != Some(*id) => {
                    (self.doc.sketch(*id)).is_some_and(|s| crate::hole::place_of(s).is_some())
                }
                _ => false,
            };
            return if placing || places {
                true
            } else if edge {
                crate::reference::accepts(self, SelFilter::RefCenter, item)
            } else if face {
                // A curved face too: the hole's sketch lies on the plane
                // tangent to it at the click.
                self.accepts(SelFilter::Face, item)
            } else {
                self.accepts(SelFilter::Plane, item)
            };
        }
        if filter == SelFilter::SketchSupport {
            return self.accepts(SelFilter::Plane, item) || self.accepts(SelFilter::Sketch, item);
        }
        if filter == SelFilter::FaceOrBody {
            return self.accepts(SelFilter::Face, item) || self.accepts(SelFilter::Body, item);
        }
        if filter == SelFilter::BodyNode {
            return self.body_of_item(item).is_some();
        }
        if filter == SelFilter::AsmElement {
            return self.doc.product().is_some_and(|p| {
                crate::asm_constraint::element_of_item(
                    p,
                    &self.build.shapes,
                    &self.constraints.paths,
                    item,
                )
                .is_some()
            });
        }
        if filter == SelFilter::AsmEdge {
            let (shapes, paths) = (&self.build.shapes, &self.constraints.paths);
            return self.doc.product().is_some_and(|p| {
                crate::kinematics::on_curve::edge_of_item(p, shapes, paths, item).is_some()
            });
        }
        if filter == SelFilter::AsmConstraint {
            return match item {
                SelItem::Feature(id) => crate::product::constraint_of(*id).is_some_and(|c| {
                    self.doc
                        .product()
                        .is_some_and(|p| p.constraint(c).is_some())
                }),
                _ => false,
            };
        }
        if matches!(
            filter,
            SelFilter::DrawingView
                | SelFilter::DrawingSheet
                | SelFilter::DrawingDimension
                | SelFilter::DrawingNote
                | SelFilter::DrawingReference
        ) {
            return crate::drawing_session::accepts(self, filter, item);
        }
        if filter == SelFilter::Component {
            return match item {
                SelItem::Feature(id) | SelItem::Sub { feature: id, .. } => {
                    self.doc.product().is_some_and(|p| {
                        crate::product::is_root_item(*id)
                            || crate::product::component_at(p, *id).is_some()
                    })
                }
                _ => false,
            };
        }
        // The Axis of Shaft / Groove also takes a straight edge of a body or a
        // cylindrical or conical face standing for its axis.
        if let (SelFilter::SketchLine, SelItem::Sub { name, .. }) = (filter, item) {
            return !matches!(name, SubName::Vertex(_))
                && crate::transformation::item_geometry(self, item)
                    .is_some_and(|g| g.suits(SelFilter::Axis));
        }
        if filter == SelFilter::Section {
            return match item {
                // A sketch or a curve of Surface Design. An open one
                // is taken too: the dialog says that it is not closed.
                SelItem::Feature(id) => {
                    self.doc.sketch(*id).is_some()
                        || crate::rib::is_wire(&self.doc, &self.build, *id)
                }
                SelItem::Sub {
                    name: SubName::Face(face),
                    ..
                } => self.face_plane(face).is_some(),
                _ => false,
            };
        }
        if filter == SelFilter::Profile {
            let curve = |id: FeatureId| {
                self.doc
                    .feature(id)
                    .is_some_and(|f| f.kind.is_geometry_feature())
                    && self.build.shape(id).is_some_and(|s| {
                        s.solid.kind() == Some(BodyKind::Wire) || s.solid.faces.len() == 1
                    })
            };
            return match item {
                SelItem::Feature(id) => self.doc.sketch(*id).is_some() || curve(*id),
                SelItem::Sub { name, feature } => match name {
                    SubName::Face(face) => self.face_plane(face).is_some(),
                    SubName::Edge(_) => {
                        curve(*feature)
                            && self
                                .build
                                .shape(*feature)
                                .is_some_and(|s| s.solid.kind() == Some(BodyKind::Wire))
                    }
                    SubName::Vertex(_) => false,
                },
                _ => false,
            };
        }
        if filter == SelFilter::ProfileOutline {
            return match item {
                SelItem::Element { sketch, id } => {
                    self.active_sketch.is_none()
                        && self
                            .doc
                            .sketch(*sketch)
                            .is_some_and(|s| s.profile_elements().iter().any(|e| e.id == *id))
                }
                _ => false,
            };
        }
        if filter == SelFilter::Course {
            return self.accepts(SelFilter::Direction, item)
                || self.accepts(SelFilter::CenterCurve, item);
        }
        if filter == SelFilter::CenterCurve {
            return match item {
                // A sketch, a curve of Surface Design or a reference
                // line.
                SelItem::Feature(id) => {
                    self.doc.sketch(*id).is_some()
                        || crate::rib::is_wire(&self.doc, &self.build, *id)
                        || crate::rib::reference_line(&self.doc, &self.build, *id).is_some()
                }
                SelItem::Element { sketch, id } => {
                    self.active_sketch.is_none()
                        && self
                            .doc
                            .sketch(*sketch)
                            .and_then(|s| s.element(*id))
                            .is_some_and(|e| {
                                e.role != crate::sketch::ElementRole::Construction
                                    && !matches!(e.curve, SketchEntity::Point { .. })
                            })
                }
                SelItem::Sub {
                    name: SubName::Edge(_),
                    ..
                } => true,
                _ => false,
            };
        }
        if filter == SelFilter::TreeNode {
            return match item {
                SelItem::Feature(id) => self.doc.feature(*id).is_some_and(|f| {
                    !matches!(f.kind, FeatureKind::Plane(_)) && self.doc.container_of(*id).is_some()
                }),
                _ => false,
            };
        }
        if filter == SelFilter::PatternObject {
            return match item {
                SelItem::Feature(id) => self
                    .doc
                    .feature(*id)
                    .is_some_and(|f| f.kind == FeatureKind::Body || f.kind.is_solid_feature()),
                _ => false,
            };
        }
        if let SelItem::Frame(frame) = item {
            // A part of an axis system stands for a plane, a line or a
            // point, once it resolves.
            let Ok(geometry) = crate::reference::frame_geometry(&self.doc, &self.build, *frame)
            else {
                return false;
            };
            use crate::reference::PartGeometry;
            return match geometry {
                PartGeometry::Plane(_) => matches!(
                    filter,
                    SelFilter::Plane
                        | SelFilter::Geometry
                        | SelFilter::MeasureGeometry
                        | SelFilter::Measurable
                ),
                PartGeometry::Axis(..) => matches!(
                    filter,
                    SelFilter::SketchLine
                        | SelFilter::Geometry
                        | SelFilter::MeasureGeometry
                        | SelFilter::Measurable
                ),
                PartGeometry::Point(_) => {
                    matches!(
                        filter,
                        SelFilter::Geometry | SelFilter::MeasureGeometry | SelFilter::Measurable
                    )
                }
            };
        }
        match item {
            SelItem::Feature(id) => match self.doc.feature(*id).map(|f| &f.kind) {
                Some(FeatureKind::Plane(_)) => matches!(
                    filter,
                    SelFilter::Plane
                        | SelFilter::Geometry
                        | SelFilter::MeasureGeometry
                        | SelFilter::Measurable
                ),
                // Reference elements (features.md §16), once resolved.
                Some(FeatureKind::RefPlane(_)) => {
                    matches!(
                        filter,
                        SelFilter::Plane
                            | SelFilter::Geometry
                            | SelFilter::MeasureGeometry
                            | SelFilter::Measurable
                    ) && self.build.resolved(*id).is_some()
                }
                Some(FeatureKind::RefLine(_)) => {
                    matches!(
                        filter,
                        SelFilter::SketchLine
                            | SelFilter::Geometry
                            | SelFilter::MeasureGeometry
                            | SelFilter::Measurable
                    ) && self.build.resolved(*id).is_some()
                }
                Some(FeatureKind::RefPoint(_)) => {
                    matches!(
                        filter,
                        SelFilter::Geometry | SelFilter::MeasureGeometry | SelFilter::Measurable
                    ) && self.build.resolved(*id).is_some()
                }
                Some(FeatureKind::Sketch(_)) => filter == SelFilter::Sketch,
                _ if self.build.shape(*id).is_some() => {
                    matches!(filter, SelFilter::Body | SelFilter::Measurable)
                }
                _ => false,
            },
            SelItem::Sub {
                name: SubName::Face(face),
                ..
            } if filter == SelFilter::Plane => self.face_plane(face).is_some(),
            // Of a solid only: the edge of a sheet lying on the solid's edge
            // (the surface a Close Surface closed) is not what a fillet takes,
            // so the click goes to the solid's edge.
            SelItem::Sub { name, feature } if filter == SelFilter::EdgeOrFace => {
                !matches!(name, SubName::Vertex(_))
                    && self
                        .build
                        .shape(*feature)
                        .is_none_or(|s| s.solid.kind() == Some(BodyKind::Solid))
            }
            SelItem::Sub { name, .. } if filter == SelFilter::Face => {
                matches!(name, SubName::Face(_))
            }
            SelItem::Sub { name, feature } if filter == SelFilter::Edge => {
                matches!(name, SubName::Edge(_))
                    && self
                        .build
                        .shape(*feature)
                        .is_none_or(|s| s.solid.kind() == Some(BodyKind::Solid))
            }
            SelItem::Sub { .. } => matches!(
                filter,
                SelFilter::Geometry | SelFilter::MeasureGeometry | SelFilter::Measurable
            ),
            SelItem::Element { sketch, id } if filter == SelFilter::SketchLine => self
                .doc
                .sketch(*sketch)
                .and_then(|s| s.element(*id))
                .is_some_and(|e| matches!(e.curve, SketchEntity::Line { .. })),
            // An element of a sketch shown in Part Design: measured
            // (construction elements are not shown there).
            SelItem::Element { sketch, id }
                if matches!(filter, SelFilter::MeasureGeometry | SelFilter::Measurable) =>
            {
                self.active_sketch.is_none()
                    && self
                        .doc
                        .sketch(*sketch)
                        .and_then(|s| s.element(*id))
                        .is_some_and(|e| e.role != crate::sketch::ElementRole::Construction)
            }
            SelItem::Element { sketch, .. } | SelItem::Point { sketch, .. } => {
                filter == SelFilter::SketchGeometry && self.active_sketch == Some(*sketch)
            }
            _ => false,
        }
    }

    /// The body a selected object stands for (`SelFilter::BodyNode`): a
    /// body itself; a feature of the tree, its body; a face, edge or vertex
    /// in the view, the standalone body whose solid shows it.
    pub fn body_of_item(&self, item: &SelItem) -> Option<FeatureId> {
        match item {
            SelItem::Feature(id) if self.doc.is_body(*id) => Some(*id),
            SelItem::Feature(id) => {
                let f = self.doc.feature(*id)?;
                let in_body = matches!(f.kind, FeatureKind::Sketch(_)) || f.kind.is_solid_feature();
                in_body.then(|| self.doc.body_of(*id)).flatten()
            }
            SelItem::Sub { feature, .. } => {
                let home = self.build.home(*feature);
                self.doc.is_body(home).then_some(home)
            }
            _ => None,
        }
    }

    /// The container (body or geometrical set) a selected object stands
    /// for: a container itself, the container of a feature in the tree, or
    /// the body whose solid shows a face, edge or vertex (Paste).
    pub fn container_of_item(&self, item: &SelItem) -> Option<FeatureId> {
        match item {
            SelItem::Feature(id) => {
                let f = self.doc.feature(*id)?;
                if matches!(f.kind, FeatureKind::Plane(_)) && self.doc.container_of(*id).is_none() {
                    return None;
                }
                self.doc.container_of(*id)
            }
            _ => self.body_of_item(item),
        }
    }

    /// Is `id` the In Work Object (the tree underlines it)?
    /// In the Sketcher that is the sketch being edited; in Part Design the
    /// in-work body or geometrical set, underlined once the part has more
    /// than one container (with one there is nothing to tell apart).
    pub fn underlined(&self, id: FeatureId) -> bool {
        match self.active_sketch {
            Some(sketch) => sketch == id,
            // A feature in the middle of a body is underlined even with
            // one body (features.md §15).
            None => match self.doc.in_work_feature() {
                Some(f) => f == id,
                None => {
                    let containers = self.doc.bodies().len() + self.doc.sets().len();
                    containers > 1 && self.doc.in_work_container() == Some(id)
                }
            },
        }
    }
}
