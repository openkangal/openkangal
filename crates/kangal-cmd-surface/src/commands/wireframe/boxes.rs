// SPDX-License-Identifier: AGPL-3.0-or-later
//! The selection boxes of each tool and the picks they hold.

use super::tool::{BoxDef, Need};
use super::{Tool, WireCommand};
use crate::doc::{Reference, RotationMode, TranslationMode};
use crate::gsd_curve::{HelixType, PointTangent};
use crate::spline_shape::PointShape;
use crate::wireframe::CircleMode;

impl WireCommand {
    /// The selection boxes the dialog shows now.
    pub(super) fn defs(&self) -> Vec<BoxDef> {
        let b = |key, need| BoxDef { key, need };
        // A new transformation takes several elements, one result feature
        // each (from the element list); a redefinition moves its one element.
        let moved = if self.editing.is_none() {
            Need::Shapes
        } else {
            Need::Shape
        };
        match self.tool {
            Tool::Circle => match self.mode {
                CircleMode::CenterRadius => vec![
                    b("f_gsd_center", Need::Point),
                    b("f_gsd_support", Need::Plane),
                ],
                CircleMode::CenterPoint => vec![
                    b("f_gsd_center", Need::Point),
                    b("f_gsd_support", Need::Plane),
                    b("f_gsd_point", Need::Point),
                ],
                CircleMode::ThreePoints => vec![
                    b("f_gsd_point1", Need::Point),
                    b("f_gsd_point2", Need::Point),
                    b("f_gsd_point3", Need::Point),
                ],
                CircleMode::TwoElements => vec![
                    b("f_circle_element1", Need::Touched),
                    b("f_circle_element2", Need::Touched),
                    b("f_circle_support", Need::Plane),
                ],
                CircleMode::ThreeElements => vec![
                    b("f_circle_element1", Need::Touched),
                    b("f_circle_element2", Need::Touched),
                    b("f_circle_element3", Need::Touched),
                    b("f_circle_support", Need::Plane),
                ],
                CircleMode::CenterElement => vec![
                    b("f_gsd_center", Need::Point),
                    b("f_circle_element", Need::Touched),
                    b("f_circle_support", Need::Plane),
                ],
            },
            Tool::Polyline => vec![b("f_gsd_points", Need::Points)],
            Tool::Sphere => vec![
                b("f_gsd_center", Need::Point),
                b("f_gsd_axis_system", Need::AxisSystem),
            ],
            Tool::Helix => {
                let mut v = vec![
                    b("f_gsd_starting_point", Need::Point),
                    b("f_gsd_axis", Need::Direction),
                ];
                if self.helix.kind == HelixType::Parts {
                    v.push(b("f_helix_profile", Need::Curve));
                }
                v
            }
            Tool::Spline => self.spline_boxes(),
            Tool::Parallel => vec![
                b("f_gsd_curve", Need::Element),
                b("f_gsd_support", Need::Support),
                b("f_gsd_law", Need::Law),
                b("f_parallel_through", Need::Point),
            ],
            Tool::Cylinder => vec![
                b("f_gsd_point", Need::Point),
                b("f_gsd_direction", Need::Direction),
            ],
            // A new Intersection takes two lists, one feature per pair (by
            // multi-selection); a redefinition one element each.
            Tool::Intersection => {
                let need = if self.editing.is_none() {
                    Need::Many
                } else {
                    Need::Element
                };
                vec![b("f_gsd_first", need), b("f_gsd_second", need)]
            }
            Tool::Projection => {
                let mut v = vec![
                    b("f_gsd_projected", Need::Elements),
                    b("f_gsd_support", Need::Element),
                ];
                if self.along {
                    v.push(b("f_gsd_direction", Need::Direction));
                }
                v
            }
            Tool::Boundary => vec![
                b("f_gsd_from", Need::Element),
                b("f_boundary_limit1", Need::Point),
                b("f_boundary_limit2", Need::Point),
            ],
            Tool::Extract => vec![b("f_gsd_elements", Need::Subs)],
            Tool::Join => vec![
                b("f_gsd_join_elements", Need::Shapes),
                b("f_join_left_out", Need::Subs),
            ],
            Tool::Invert => vec![b("f_gsd_element", Need::Shape)],
            // A new one takes several, each apart; a redefinition one.
            Tool::Disassemble => vec![b("f_gsd_element", moved)],
            Tool::Translate => {
                let mut v = vec![b("f_gsd_element", moved)];
                match self.tr_mode {
                    TranslationMode::Direction => v.push(b("f_tr_direction", Need::Direction)),
                    TranslationMode::PointToPoint => {
                        v.push(b("f_tr_start", Need::RefPoint));
                        v.push(b("f_tr_end", Need::RefPoint));
                    }
                    TranslationMode::Coordinates => {}
                }
                v
            }
            Tool::Rotate => match self.rot_mode {
                RotationMode::AxisAngle => {
                    vec![b("f_gsd_element", moved), b("f_rot_axis", Need::Axis)]
                }
                RotationMode::AxisTwoElements => vec![
                    b("f_gsd_element", moved),
                    b("f_rot_axis", Need::Axis),
                    b("f_rot_first", Need::RotationElement),
                    b("f_rot_second", Need::RotationElement),
                ],
                RotationMode::ThreePoints => vec![
                    b("f_gsd_element", moved),
                    b("f_rot_point1", Need::RefPoint),
                    b("f_rot_point2", Need::RefPoint),
                    b("f_rot_point3", Need::RefPoint),
                ],
            },
            Tool::Symmetry => vec![
                b("f_gsd_element", moved),
                b("f_sym_reference", Need::SymmetryElement),
            ],
            Tool::Scaling => vec![
                b("f_gsd_element", moved),
                b("f_scale_reference", Need::ScalingReference),
            ],
        }
    }

    pub(super) fn one(&self, k: usize) -> Option<Reference> {
        self.boxes[k].first().cloned()
    }

    /// Spline: how many inner points (between the first and the last) can
    /// take a tangent; none on a closed spline.
    pub(super) fn inner_points(&self) -> usize {
        if self.closed {
            0
        } else {
            self.boxes[0].len().saturating_sub(2)
        }
    }

    /// Spline: every inner tangent, the one in the last box included.
    pub(super) fn all_tangents(&self) -> Vec<PointTangent> {
        let last = self.boxes[0].len().saturating_sub(1);
        let mut v: Vec<PointTangent> = self
            .tangents
            .iter()
            .filter(|t| t.point != self.tangent_point && t.point > 0 && t.point < last)
            .cloned()
            .collect();
        if self.tangent_point > 0 && self.tangent_point < last {
            if let Some(direction) = self.one(4) {
                v.push(PointTangent {
                    point: self.tangent_point,
                    direction,
                });
            }
        }
        v.sort_by_key(|t| t.point);
        v
    }

    /// Spline: the element `at` was put in (`by` 1) or taken out (-1): what
    /// belongs to the points after it moves along. Called while the box
    /// still, or already, holds that element.
    pub(super) fn points_moved(&mut self, at: usize, by: isize) {
        self.tangents = self.all_tangents();
        self.boxes[4].clear();
        let moved = |point: usize| {
            if by < 0 && point == at {
                return None;
            }
            let after = if by < 0 { point > at } else { point >= at };
            Some(if after {
                point.wrapping_add_signed(by)
            } else {
                point
            })
        };
        self.tangents = (self.tangents.drain(..))
            .filter_map(|t| {
                Some(PointTangent {
                    point: moved(t.point)?,
                    ..t
                })
            })
            .collect();
        self.shapes = (self.shapes.drain(..))
            .filter_map(|s| {
                Some(PointShape {
                    point: moved(s.point)?,
                    ..s
                })
            })
            .collect();
        let shown = self.tangent_point;
        self.tangent_point = usize::MAX;
        self.show_tangent(shown);
    }

    /// Spline: the point whose tension and curvature are shown.
    pub(super) fn shape(&self) -> PointShape {
        let point = self.shape_at();
        let held = self.shapes.iter().find(|s| s.point == point);
        held.cloned().unwrap_or(PointShape::plain(point))
    }

    pub(super) fn shape_at(&self) -> usize {
        self.shape_point.min(self.boxes[0].len().saturating_sub(1))
    }

    pub(super) fn set_shape(&mut self, change: impl Fn(&mut PointShape)) {
        let mut shape = self.shape();
        change(&mut shape);
        self.shapes.retain(|s| s.point != shape.point);
        if !shape.is_plain() {
            self.shapes.push(shape);
            self.shapes.sort_by_key(|s| s.point);
        }
    }

    /// Spline: shows inner point `i`'s tangent in the last box (keeping
    /// the one shown before).
    pub(super) fn show_tangent(&mut self, i: usize) {
        self.tangents = self.all_tangents();
        self.tangent_point = i;
        self.boxes[4] = self
            .tangents
            .iter()
            .find(|t| t.point == i)
            .map(|t| vec![t.direction.clone()])
            .unwrap_or_default();
        self.picks[4].clear();
    }
}
